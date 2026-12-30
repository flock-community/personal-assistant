use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, StandingApproval};
use pa_domain::mail::{InboxRowClosed, MailAssistKind, account_of};
use pa_domain::model::ApprovalId;
use serde_json::json;

use super::mail::may_store;
use super::mail_assist::parse_verdict;
use super::mail_run_acts::still_applied;
use super::outbound::ButtonAct;
use crate::port::inbound::{
    AlwaysWithheld, Mail, MailAccount, MailAct, MailActOutcome, MailActRequest, MailActs,
};
use crate::port::outbound::{ApprovalStore, Clock, MailAssistStore, MailInboxRunStore, StoreError};
use crate::service::{OutboundPort, kind};

/// A mail id, as the Connector of its account checks it. Checked here too, so a bad id writes no Disclosure.
fn is_mail_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Archive, Move to inbox, Report spam and Not spam (ADR 0066, ADR 0078), each sent to the Connector of the account the
/// mail is in. The service decides what each request offers, and sends
/// through the OutboundPort, which writes the Disclosure first. It never calls a Connector itself.
pub struct MailActService {
    outbound: Arc<OutboundPort>,
    approvals: Arc<dyn ApprovalStore>,
    assist: Arc<dyn MailAssistStore>,
    runs: Arc<dyn MailInboxRunStore>,
    mail: Arc<dyn Mail>,
    clock: Arc<dyn Clock>,
}

impl MailActService {
    pub fn new(
        outbound: Arc<OutboundPort>,
        approvals: Arc<dyn ApprovalStore>,
        assist: Arc<dyn MailAssistStore>,
        runs: Arc<dyn MailInboxRunStore>,
        mail: Arc<dyn Mail>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { outbound, approvals, assist, runs, mail, clock }
    }

    /// Always only for a mail with a stored verdict that flags nothing and whose sender check did not fail. The model's
    /// flags are hints (ADR 0038), so a flag can only take a choice away, never add one. A mail account other than Gmail
    /// has no sender check, so there only the verdict takes the choice away.
    fn withheld(&self, mail_id: &str) -> Result<Option<AlwaysWithheld>, StoreError> {
        let verdict =
            self.assist.find(mail_id, MailAssistKind::Verdict)?.and_then(|row| parse_verdict(&row.body));
        Ok(match verdict {
            None => Some(AlwaysWithheld::Unchecked),
            Some(verdict) if verdict.suspect() => Some(AlwaysWithheld::Flagged),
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
        let connector = account_of(mail_id);
        let offers = |account: &MailAccount| match act {
            MailAct::Archive | MailAct::Unarchive => account.archive,
            MailAct::ReportSpam | MailAct::UnreportSpam => account.spam,
        };
        let on_offer = self.mail.accounts().iter().any(|own| own.id == connector && offers(own));
        if !is_mail_id(mail_id) || !on_offer {
            return Ok(MailActOutcome::Unavailable);
        }
        // Not spam asks only for a mail that is in Spam. A mail that cannot be read goes on: the Connector refuses it.
        if act == MailAct::UnreportSpam
            && matches!(self.mail.message(mail_id).await, Ok(Some(found)) if !found.in_spam)
        {
            return Ok(MailActOutcome::NotInSpam);
        }
        let tool = act.tool();
        // Report spam and its undo never offer always, whatever the verdict says (ADR 0078).
        let always_withheld = match act {
            MailAct::ReportSpam | MailAct::UnreportSpam => Some(AlwaysWithheld::Never),
            MailAct::Archive | MailAct::Unarchive => self.withheld(mail_id)?,
        };
        let offered = match always_withheld {
            None => vec![ApprovalChoice::Once, ApprovalChoice::Always, ApprovalChoice::Deny],
            Some(_) => vec![ApprovalChoice::Once, ApprovalChoice::Deny],
        };
        let request = MailActRequest {
            connector: connector.into(),
            tool: tool.into(),
            arguments: json!({ "message_id": mail_id }).to_string(),
            offered,
            always_withheld,
        };
        let new_always = choice == Some(ApprovalChoice::Always);
        let (approval, choice) = match choice {
            // No grant is read when always is not offered: Report spam never has one.
            None if !request.offered.contains(&ApprovalChoice::Always) => {
                return Ok(MailActOutcome::ApprovalNeeded(request));
            }
            None => match self.approvals.button_always(connector, tool)? {
                Some(standing) => (standing.id, ApprovalChoice::Always),
                None => return Ok(MailActOutcome::ApprovalNeeded(request)),
            },
            Some(choice) if !request.offered.contains(&choice) => return Ok(MailActOutcome::NotOffered),
            Some(ApprovalChoice::Deny) => return Ok(MailActOutcome::Denied(request)),
            // A fresh id for the Disclosure; for a new Always it becomes the grant's id once the act was sent.
            Some(choice) => (ApprovalId::mint(), choice),
        };
        let sent = self
            .outbound
            .send_button_act(connector, tool, &request.arguments, &request.arguments, approval, choice)
            .await?;
        tracing::debug!(tool, choice = choice.name(), "mail act");
        let outcome = match sent {
            ButtonAct::Sent => {
                // The row of a Mail Inbox Run follows the act (ADR 0074): Archive closes it, Undo opens it again.
                let closed = match act {
                    MailAct::Archive => Some(InboxRowClosed::Archived),
                    MailAct::ReportSpam => Some(InboxRowClosed::Spam),
                    MailAct::Unarchive | MailAct::UnreportSpam => None,
                };
                // The act was sent: a row that cannot be marked must not turn it into an error.
                let followed = self.runs.close(mail_id, closed, self.clock.now()).and_then(|_| {
                    // The Undo of an Archive or of a report as spam after Apply leaves the row applied: its Tasks,
                    // the draft of a Reply or its Inform are still there.
                    let applied = matches!(act, MailAct::Unarchive | MailAct::UnreportSpam)
                        && still_applied(self.runs.as_ref(), mail_id)?;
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
            ButtonAct::SignInRefused => return Ok(MailActOutcome::SignInRefused),
            ButtonAct::NotOnOffer => return Ok(MailActOutcome::Unavailable),
        };
        // Stored after the send, so a send that was not on offer or refused leaves no grant. A failed call may have been made, so it keeps it,
        // unless the account was removed during the call.
        if new_always && may_store(self.mail.as_ref(), mail_id) {
            self.approvals.grant(&StandingApproval {
                id: approval,
                connector: connector.into(),
                tool: tool.into(),
                session_id: None,
                origin: ApprovalOrigin::Button,
                granted_at: self.clock.now(),
            })?;
        }
        Ok(outcome)
    }
}
