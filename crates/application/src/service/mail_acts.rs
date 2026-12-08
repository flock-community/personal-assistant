use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, StandingApproval};
use pa_domain::mail::{AuthResult, InboxRowClosed, MailAssistKind};
use pa_domain::model::ApprovalId;
use serde_json::json;

use super::mail_assist::parse_verdict;
use super::outbound::ButtonAct;
use crate::port::inbound::{AlwaysWithheld, MailAct, MailActOutcome, MailActRequest, MailActs};
use crate::port::outbound::{ApprovalStore, Clock, MailAssistStore, MailInboxRunStore, StoreError};
use crate::service::{OutboundPort, kind};

const CONNECTOR: &str = "gmail";

/// A Gmail message id, as the Connector checks it. Checked here too, so a bad id writes no Disclosure.
fn is_mail_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Archive and Move to inbox in the Mail tab (ADR 0066). The service decides what each request offers, and sends
/// through the OutboundPort, which writes the Disclosure first. It never calls a Connector itself.
pub struct MailActService {
    outbound: Arc<OutboundPort>,
    approvals: Arc<dyn ApprovalStore>,
    assist: Arc<dyn MailAssistStore>,
    runs: Arc<dyn MailInboxRunStore>,
    clock: Arc<dyn Clock>,
    configured: bool,
}

impl MailActService {
    pub fn new(
        outbound: Arc<OutboundPort>,
        approvals: Arc<dyn ApprovalStore>,
        assist: Arc<dyn MailAssistStore>,
        runs: Arc<dyn MailInboxRunStore>,
        clock: Arc<dyn Clock>,
        configured: bool,
    ) -> Self {
        Self { outbound, approvals, assist, runs, clock, configured }
    }

    /// Always only for a mail with a stored verdict that flags nothing and whose sender check did not fail. The model's
    /// flags are hints (ADR 0038), so a flag can only take a choice away, never add one.
    fn withheld(&self, mail_id: &str) -> Result<Option<AlwaysWithheld>, StoreError> {
        let verdict =
            self.assist.find(mail_id, MailAssistKind::Verdict)?.and_then(|row| parse_verdict(&row.body));
        Ok(match verdict {
            None => Some(AlwaysWithheld::Unchecked),
            Some(verdict) if verdict.flags() || verdict.auth == AuthResult::Fail => {
                Some(AlwaysWithheld::Flagged)
            }
            Some(_) => None,
        })
    }
}

#[async_trait]
impl MailActs for MailActService {
    async fn act(
        &self,
        mail_id: &str,
        act: MailAct,
        choice: Option<ApprovalChoice>,
    ) -> Result<MailActOutcome, StoreError> {
        if !self.configured || !is_mail_id(mail_id) {
            return Ok(MailActOutcome::Unavailable);
        }
        let tool = act.tool();
        let always_withheld = self.withheld(mail_id)?;
        let offered = match always_withheld {
            None => vec![ApprovalChoice::Once, ApprovalChoice::Always, ApprovalChoice::Deny],
            Some(_) => vec![ApprovalChoice::Once, ApprovalChoice::Deny],
        };
        let request = MailActRequest {
            connector: CONNECTOR.into(),
            tool: tool.into(),
            arguments: json!({ "message_id": mail_id }).to_string(),
            offered,
            always_withheld,
        };
        let new_always = choice == Some(ApprovalChoice::Always);
        let (approval, choice) = match choice {
            None => match self.approvals.button_always(CONNECTOR, tool)? {
                Some(standing) if request.offered.contains(&ApprovalChoice::Always) => {
                    (standing.id, ApprovalChoice::Always)
                }
                _ => return Ok(MailActOutcome::ApprovalNeeded(request)),
            },
            Some(choice) if !request.offered.contains(&choice) => return Ok(MailActOutcome::NotOffered),
            Some(ApprovalChoice::Deny) => return Ok(MailActOutcome::Denied(request)),
            // A fresh id for the Disclosure; for a new Always it becomes the grant's id once the act was sent.
            Some(choice) => (ApprovalId::mint(), choice),
        };
        let sent =
            self.outbound.send_button_act(CONNECTOR, tool, &request.arguments, approval, choice).await?;
        tracing::debug!(tool, choice = choice.name(), "mail act");
        let outcome = match sent {
            ButtonAct::Sent => {
                // The row of a Mail Inbox Run follows the act (ADR 0074): Archive closes it, Undo opens it again.
                let closed = (act == MailAct::Archive).then_some(InboxRowClosed::Archived);
                // The act was sent: a row that cannot be marked must not turn it into an error.
                let followed = self.runs.close(mail_id, closed, self.clock.now()).and_then(|_| {
                    // The Undo of an Archive after Apply leaves the row applied: its Tasks are still there.
                    let applied =
                        act == MailAct::Unarchive && self.runs.acts()?.iter().any(|a| a.mail_id == mail_id);
                    applied
                        .then(|| self.runs.close(mail_id, Some(InboxRowClosed::Applied), self.clock.now()))
                        .transpose()
                });
                if let Err(error) = followed {
                    tracing::warn!(
                        error = kind(&error),
                        "the row of the mail inbox run could not follow the act"
                    );
                }
                MailActOutcome::Done(request)
            }
            ButtonAct::Failed => MailActOutcome::Failed,
            ButtonAct::Refused => return Ok(MailActOutcome::Refused),
            ButtonAct::NotOnOffer => return Ok(MailActOutcome::Unavailable),
        };
        // Stored after the send, so a send that was not on offer or refused leaves no grant. A failed call may have been made, so it keeps it.
        if new_always {
            self.approvals.grant(&StandingApproval {
                id: approval,
                connector: CONNECTOR.into(),
                tool: tool.into(),
                session_id: None,
                origin: ApprovalOrigin::Button,
                granted_at: self.clock.now(),
            })?;
        }
        Ok(outcome)
    }
}
