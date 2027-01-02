//! What a Scheduled Task does beside writing a Message (ADR 0104): it merges the sync conflicts in which no line is lost,
//! and its model asks for changes, which wait for the user.

use std::sync::Arc;
use std::time::Duration;

use pa_domain::connector::{ApprovalChoice, PendingApproval, ToolCall, ToolExchange};
use pa_domain::context::Context;
use pa_domain::model::{ApprovalId, MessageId, ScheduledTaskId, SessionId};
use pa_domain::round::Merged;
use pa_domain::vault_merge::merge_copy;
use serde_json::{Value, json};

use super::outbound::{Assessment, ButtonAct, NOT_ON_OFFER, OutboundPort, TurnInProgress, ignored_note};
use super::{ReplyService, TaskService, VaultService};
use crate::port::outbound::{ApprovalStore, ModelError, ModelGateway, ModelTurn, StoreError};

/// How many notes one run merges. The next run takes the rest.
const MAX_MERGED_NOTES: usize = 20;
/// After this many calls in one run, the model is told [`CALL_LIMIT`] instead.
const MAX_CALLS: usize = 12;
/// How many calls past the limit a run takes before it fails.
const MAX_CALLS_PAST_LIMIT: usize = 3;
const VAULT: &str = "vault";
const VAULT_TOOLS: &str = "vault_";
const CALL_LIMIT: &str = "That is more calls than one run allows. Nothing was run. Write your message now with what you have, without calling a tool.";
const WAITS: &str = "Not made yet: this change now waits for the user's approval, on a card under your message. Go on with the rest of the task, or write your message.";
const WAITS_ALREADY: &str =
    "Not asked again: an earlier run asked for this change, and it still waits for the user's approval.";

/// Merges each sync conflict copy whose merge loses no line (see [`merge_copy`]) into its note and moves the copy to
/// `.trash`. The task's scope is the standing Approval, so each Disclosure names the task. A copy that is no safe merge,
/// or that changed meanwhile, is left as it is.
pub(super) async fn merge_conflicts(
    vault: &VaultService,
    outbound: &OutboundPort,
    task: ScheduledTaskId,
) -> Result<Vec<Merged>, StoreError> {
    let mut merged = Vec::new();
    for (note, copies) in vault.conflicts() {
        if merged.len() == MAX_MERGED_NOTES {
            break;
        }
        let mut count = 0;
        for copy in copies {
            let (Some(whole), Some(other)) = (vault.whole(&note), vault.whole(&copy)) else { continue };
            // An edit replaces text, so the Vault refuses one of an empty note.
            if whole.text.is_empty() && !other.text.is_empty() {
                continue;
            }
            let Some(text) = merge_copy(&whole.text, &other.text) else { continue };
            let trash = json!({ "path": copy, "version": other.version });
            let (tool, arguments) = if text == whole.text {
                ("trash", trash)
            } else {
                let changes = json!([{ "old": whole.text, "new": text }]);
                let edit =
                    json!({ "path": note, "version": whole.version, "changes": changes, "trash": trash });
                ("edit", edit)
            };
            let arguments = arguments.to_string();
            let sent = outbound
                .send_button_act(
                    VAULT,
                    tool,
                    &arguments,
                    &arguments,
                    ApprovalId(task.0),
                    ApprovalChoice::Always,
                )
                .await?;
            // A merge whose copy could not be moved is not told as done: the next run finds the copy, adds nothing and
            // moves it.
            if sent == ButtonAct::Sent && vault.whole(&copy).is_none() {
                count += 1;
            }
        }
        if count > 0 {
            merged.push((note, count));
        }
    }
    Ok(merged)
}

/// What the model of a run wrote, the changes it asked for, and a result of a Connector it read, if any.
pub(super) struct Worked {
    pub text: String,
    pub asked: Vec<PendingApproval>,
    pub read: Option<ToolExchange>,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum WorkError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// The model of a run with the tools of the Vault and the task list on offer. It reads without asking, and no change it
/// asks for is made here: each is a request that waits in the Session of the run.
pub(super) struct TaskWorker {
    pub model: Arc<dyn ModelGateway>,
    pub outbound: Arc<OutboundPort>,
    pub tasks: Arc<TaskService>,
    pub replies: Arc<ReplyService>,
    pub approvals: Arc<dyn ApprovalStore>,
}

impl TaskWorker {
    /// Asks the model until it writes its Message. `limit` is the time each call to it may take.
    pub async fn work(
        &self,
        context: &Context,
        session_id: &SessionId,
        limit: Duration,
    ) -> Result<Option<Worked>, WorkError> {
        let mut tools = self.outbound.tools();
        tools.retain(|tool| tool.name.starts_with(VAULT_TOOLS));
        tools.extend(TaskService::tools());
        let waiting = self.approvals.pending()?;
        let mut exchanges: Vec<ToolExchange> = Vec::new();
        let mut asked: Vec<PendingApproval> = Vec::new();
        loop {
            let asking = self.model.stream_turn(context, &tools, &exchanges, &|_| {});
            let Ok(turn) = tokio::time::timeout(limit, asking).await else { return Ok(None) };
            let (call, ignored) = match turn? {
                ModelTurn::Reply(reply) => {
                    let read =
                        exchanges.into_iter().find(|e| e.connector_content).map(|e| self.replies.capped(e));
                    return Ok(Some(Worked { text: reply.text, asked, read }));
                }
                ModelTurn::ToolRequest { call, ignored_calls } => (call, ignored_calls),
            };
            if exchanges.len() >= MAX_CALLS + MAX_CALLS_PAST_LIMIT {
                return Err(
                    ModelError::Failed("the model kept asking for calls past the limit".into()).into()
                );
            }
            let exchange = if exchanges.len() >= MAX_CALLS {
                ToolExchange::told(call, CALL_LIMIT)
            } else {
                match self.handle(call, session_id).await? {
                    Handled::Told(exchange) => exchange,
                    Handled::Asks(request) => {
                        let same = |other: &PendingApproval| same_change(other, &request);
                        let told = if waiting.iter().chain(&asked).any(same) { WAITS_ALREADY } else { WAITS };
                        let exchange = ToolExchange::told(request.call.clone(), told);
                        if told == WAITS {
                            asked.push(*request);
                        }
                        exchange
                    }
                }
            };
            exchanges.push(ToolExchange { result: exchange.result + &ignored_note(ignored), ..exchange });
        }
    }

    async fn handle(&self, call: ToolCall, session_id: &SessionId) -> Result<Handled, StoreError> {
        // A request answers no Message of the user, and each gets a Message of its own once it is answered.
        let turn = TurnInProgress {
            session_id,
            answers: &[],
            reply_id: MessageId::mint(),
            exchanges: &[],
            context_tainted: true,
        };
        if TaskService::writes(&call.name) {
            return Ok(match self.tasks.approval(&turn, &call, None) {
                Ok(request) => Handled::Asks(request),
                Err(refused) => Handled::Told(*refused),
            });
        }
        if TaskService::offers(&call.name) {
            return Ok(Handled::Told(self.replies.answer_about_tasks(call).await?));
        }
        if !call.name.starts_with(VAULT_TOOLS) {
            return Ok(Handled::Told(ToolExchange::told(call, NOT_ON_OFFER)));
        }
        Ok(match self.outbound.assess(&turn, &call)? {
            Assessment::NeedsApproval(request) => Handled::Asks(request),
            Assessment::WithinCustody(call) => {
                Handled::Told(self.outbound.read_within_custody(session_id, &call).await)
            }
            Assessment::Declined(exchange) => Handled::Told(exchange),
            Assessment::Refused | Assessment::Covered { .. } => {
                Handled::Told(ToolExchange::told(call, NOT_ON_OFFER))
            }
        })
    }
}

enum Handled {
    Told(ToolExchange),
    Asks(Box<PendingApproval>),
}

/// Whether two requests are for one change: the same call, or an `edit` or `trash` of the same Vault note, which a model
/// words anew in each run.
fn same_change(one: &PendingApproval, other: &PendingApproval) -> bool {
    if (&one.connector, &one.tool) != (&other.connector, &other.tool) {
        return false;
    }
    let path = |request: &PendingApproval| {
        let arguments: Value = serde_json::from_str(&request.call.arguments).ok()?;
        arguments["path"].as_str().map(str::to_string)
    };
    one.arguments_hash == other.arguments_hash
        || (one.connector == VAULT && path(one).is_some() && path(one) == path(other))
}
