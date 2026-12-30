use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, Disclosure, PendingApproval, StandingApproval};
use pa_domain::egress::BlockedCall;
use pa_domain::model::{ApprovalId, DisclosureId};

use super::chore::erase_chore_call;
use super::{Ports, ReplyService};
use crate::port::inbound::{AnswerOutcome, Approvals};
use crate::port::outbound::{StoreError, in_transaction};

/// What the user does with Approvals in the client (ADR 0020): answers a request, sees and revokes the Always ones,
/// reads and erases the Disclosures and the Blocked Calls.
pub struct ApprovalService {
    ports: Ports,
    replies: Arc<ReplyService>,
}

impl ApprovalService {
    pub fn new(ports: Ports, replies: Arc<ReplyService>) -> Self {
        Self { ports, replies }
    }
}

#[async_trait]
impl Approvals for ApprovalService {
    async fn answer(
        &self,
        id: ApprovalId,
        choice: ApprovalChoice,
        reason: Option<String>,
    ) -> Result<AnswerOutcome, StoreError> {
        let ports = &self.ports;
        let Some(request) = ports.approvals.find(id)? else { return Ok(AnswerOutcome::Unknown) };
        if !request.offered.contains(&choice) {
            return Ok(AnswerOutcome::NotOffered);
        }
        let now = ports.clock.now();
        let reason =
            reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty() && choice == ApprovalChoice::Deny);
        let first = in_transaction(ports.transactions.as_ref(), || {
            let first = ports.approvals.answer(id, choice, reason.as_deref(), now)?;
            // A closed Session has ended its Session Approvals: this answer allows the one call.
            let open = ports.sessions.find(&request.session_id)?.is_some_and(|s| !s.is_closed());
            let scope = match choice {
                ApprovalChoice::Session if open => Some(Some(request.session_id.clone())),
                ApprovalChoice::Always => Some(None),
                _ => None,
            };
            if first && let Some(session_id) = scope {
                ports.approvals.grant(&StandingApproval {
                    id: ApprovalId::mint(),
                    connector: request.connector.clone(),
                    tool: request.tool.clone(),
                    session_id,
                    origin: ApprovalOrigin::Model,
                    granted_at: now,
                })?;
            }
            Ok(first)
        })?;
        let recorded = ports.approvals.find(id)?.ok_or_else(|| StoreError("a request vanished".into()))?;
        if !first {
            return Ok(AnswerOutcome::Conflict(recorded));
        }
        tracing::debug!(approval = %id, session = %request.session_id, choice = choice.name(), "answered");
        self.replies.resume(&request.session_id, id);
        Ok(AnswerOutcome::Recorded(recorded))
    }

    async fn pending(&self) -> Result<Vec<PendingApproval>, StoreError> {
        self.ports.approvals.pending()
    }

    async fn standing_always(&self) -> Result<Vec<StandingApproval>, StoreError> {
        self.ports.approvals.standing_always()
    }

    async fn revoke(&self, id: ApprovalId) -> Result<Option<StandingApproval>, StoreError> {
        self.ports.approvals.revoke_always(id)
    }

    async fn disclosures(&self) -> Result<Vec<Disclosure>, StoreError> {
        self.ports.disclosures.all()
    }

    async fn erase_disclosure(&self, id: DisclosureId) -> Result<Option<Disclosure>, StoreError> {
        let ports = &self.ports;
        in_transaction(ports.transactions.as_ref(), || {
            let Some(disclosure) = ports.disclosures.delete(id)? else { return Ok(None) };
            // A send of a Sync has no Session, so no request or reply holds its content.
            if let (Some(session_id), Some(reply_id)) = (&disclosure.session_id, disclosure.reply_id) {
                ports.approvals.erase_content(
                    session_id,
                    &disclosure.connector,
                    &disclosure.tool,
                    &disclosure.arguments,
                )?;
                ports.sessions.erase_exchange_content(
                    reply_id,
                    &format!("{}_{}", disclosure.connector, disclosure.tool),
                    &disclosure.arguments,
                )?;
                erase_chore_call(&*ports.chores, reply_id, &disclosure)?;
            }
            Ok(Some(disclosure))
        })
    }

    async fn blocked_calls(&self) -> Result<Vec<BlockedCall>, StoreError> {
        self.ports.blocked.all()
    }

    async fn erase_blocked_calls(&self) -> Result<usize, StoreError> {
        self.ports.blocked.erase_all()
    }
}
