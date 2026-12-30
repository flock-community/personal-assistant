use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::ApprovalChoice;
use pa_domain::mail::{AppliedInform, InboxRowClosed, InboxRowState, MailAssistKind, ProposedAct};
use pa_domain::model::ApprovalId;
use pa_domain::vault::{MAX_NOTE_BYTES, note_to_change, note_to_write};
use serde_json::json;

use super::mail_assist::{parse_proposal, parse_verdict};
use super::mail_run_acts::still_applied;
use super::outbound::ButtonAct;
use super::vault::NoteState;
use crate::port::inbound::{MailActOutcome, MailActRequest, MailInforms};
use crate::port::outbound::{Clock, MailAssistStore, MailInboxRunStore, StoreError};
use crate::service::{OutboundPort, VaultService};

const CONNECTOR: &str = "vault";
/// The longest text of an Inform, in characters.
const MAX_TEXT: usize = 4_000;

/// What each call does, in the words the Approval shows next to the note and the text.
pub(crate) const ADDS: &str = "Adds the text to the end of the note";
pub(crate) const MAKES: &str = "Makes the note with the text";
const REMOVES: &str = "Removes the text from the note";
pub(crate) const TRASHES: &str = "Moves the note to .trash";
const GONE: &str = "The note is no longer there. If you moved it, the text is still in it";
const STAYS: &str = "The text stays in the note";

/// Inform of a Mail Inbox Run Report and its undo (ADR 0081). The service decides what each request offers and sends
/// through the OutboundPort, which writes the Disclosure first. The Vault's own tools do the change and check that the
/// note is the one the service read.
pub struct MailInformService {
    outbound: Arc<OutboundPort>,
    vault: Arc<VaultService>,
    store: Arc<dyn MailInboxRunStore>,
    assist: Arc<dyn MailAssistStore>,
    clock: Arc<dyn Clock>,
    /// One Inform or undo at a time, so two windows do not write the text twice.
    busy: tokio::sync::Mutex<()>,
}

impl MailInformService {
    pub fn new(
        outbound: Arc<OutboundPort>,
        vault: Arc<VaultService>,
        store: Arc<dyn MailInboxRunStore>,
        assist: Arc<dyn MailAssistStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { outbound, vault, store, assist, clock, busy: tokio::sync::Mutex::new(()) }
    }

    /// A mail whose stored verdict flags it, whose sender check failed, or that has no verdict gets no Inform: its text
    /// may be written to steer the assistant, and the summary of it would go into the user's notes.
    fn clean(&self, mail_id: &str) -> Result<bool, StoreError> {
        let verdict =
            self.assist.find(mail_id, MailAssistKind::Verdict)?.and_then(|row| parse_verdict(&row.body));
        Ok(verdict.is_some_and(|v| !v.suspect()))
    }

    /// The note Inform works on and whether it is there. A name that ends in a note extension, such as `.txt`, is
    /// looked up as it is first; `note_to_write` would add `.md` to it. Err: the answer to give instead.
    fn existing(&self, note: &str, to_write: &str) -> Result<(String, NoteState), MailActOutcome> {
        let as_named = note_to_change(note).map(|parts| parts.join("/")).ok();
        for path in as_named.iter().map(String::as_str).chain([to_write]) {
            match self.vault.note_state(path) {
                NoteState::Unreadable => return Err(MailActOutcome::Unavailable),
                NoteState::Present => return Ok((path.to_string(), NoteState::Present)),
                NoteState::Missing => {}
            }
        }
        Ok((to_write.to_string(), NoteState::Missing))
    }

    /// Drops the record of an Inform, and opens the row again when nothing else of the set is applied. Tasks or a
    /// draft of the same set keep the row applied; an archived row is opened again by the Undo of the archive.
    fn drop_record(&self, mail_id: &str) -> Result<(), StoreError> {
        self.store.remove_inform(mail_id)?;
        let row = self.store.mails()?.into_iter().find(|m| m.mail_id == mail_id);
        if row.is_some_and(|r| r.closed_as == Some(InboxRowClosed::Applied))
            && !still_applied(self.store.as_ref(), mail_id)?
        {
            self.store.close(mail_id, None, self.clock.now())?;
        }
        Ok(())
    }
}

/// What is shown to the user: the Approval shows what the call does, the note and the text. The call itself is built
/// from the same note and text, and its arguments are not shown.
fn request(tool: &str, does: &str, note: &str, text: &str) -> MailActRequest {
    MailActRequest {
        connector: CONNECTOR.into(),
        tool: tool.into(),
        arguments: json!({ "does": does, "note": note, "text": text }).to_string(),
        offered: vec![ApprovalChoice::Once, ApprovalChoice::Deny],
        always_withheld: None,
    }
}

impl MailInformService {
    /// The user's answer to `request`, and the send when it is Once. Err: the outcome to answer instead.
    async fn answered(
        &self,
        request: &MailActRequest,
        arguments: &serde_json::Value,
        choice: Option<ApprovalChoice>,
    ) -> Result<Result<(), MailActOutcome>, StoreError> {
        Ok(match choice {
            None => Err(MailActOutcome::ApprovalNeeded(request.clone())),
            Some(choice) if !request.offered.contains(&choice) => Err(MailActOutcome::NotOffered),
            Some(ApprovalChoice::Deny) => Err(MailActOutcome::Denied(request.clone())),
            Some(choice) => {
                let sent = self
                    .outbound
                    .send_button_act(
                        CONNECTOR,
                        &request.tool,
                        &arguments.to_string(),
                        // The Disclosure keeps the note's name and the text, not the note's lines.
                        &request.arguments,
                        ApprovalId::mint(),
                        choice,
                    )
                    .await?;
                match sent {
                    ButtonAct::Sent => Ok(()),
                    ButtonAct::Failed => Err(MailActOutcome::Failed),
                    ButtonAct::Refused | ButtonAct::SignInRefused => Err(MailActOutcome::Refused),
                    ButtonAct::NotOnOffer => Err(MailActOutcome::Unavailable),
                }
            }
        })
    }
}

/// Where the text goes in a note that is there: the note's last line when it occurs once, so the call carries the
/// added text and one line, else the whole note. Returns the text to find, and the text added after it.
fn anchored(note: &str, text: &str) -> (String, String) {
    let trimmed = note.trim_end();
    let last = trimmed.rsplit('\n').next().unwrap_or_default();
    if !last.trim().is_empty() && note.matches(last).count() == 1 {
        // The added text ends with a line break, so words typed on its last line change it and Undo leaves it.
        return if note[trimmed.len()..].starts_with('\n') {
            (format!("{last}\n"), format!("\n{text}\n"))
        } else {
            (last.to_string(), format!("\n\n{text}\n"))
        };
    }
    let gap = if note.ends_with('\n') { "\n" } else { "\n\n" };
    (note.to_string(), format!("{gap}{text}\n"))
}

/// Where `piece` stands in `note` as whole lines: it starts at the start of a line (or begins with a line break) and
/// ends at a line break or at the end of the note. Inform's text is removed only there, never from the middle of a line
/// the user wrote.
pub(crate) fn whole_line_matches(note: &str, piece: &str) -> Vec<usize> {
    note.match_indices(piece)
        .map(|(start, _)| start)
        .filter(|&start| {
            let end = start + piece.len();
            (start == 0 || note[..start].ends_with('\n') || piece.starts_with('\n'))
                && (end == note.len() || note[end..].starts_with('\n') || piece.ends_with('\n'))
        })
        .collect()
}

#[async_trait]
impl MailInforms for MailInformService {
    async fn inform(
        &self,
        mail_id: &str,
        note: &str,
        text: &str,
        choice: Option<ApprovalChoice>,
    ) -> Result<MailActOutcome, StoreError> {
        let _one_at_a_time = self.busy.lock().await;
        let Some(row) = self.store.mails()?.into_iter().find(|m| m.mail_id == mail_id) else {
            return Ok(MailActOutcome::NotInRun);
        };
        // Applied is the row after the Tasks of the same set. Archive comes after Inform, so it is not open to it.
        let open = row.state == InboxRowState::Proposed
            && matches!(row.closed_as, None | Some(InboxRowClosed::Applied))
            && !self.store.informs()?.iter().any(|i| i.mail_id == mail_id);
        // Only a row that was proposed Inform is open to it.
        let proposed = self
            .assist
            .find(mail_id, MailAssistKind::Triage)?
            .and_then(|row| parse_proposal(&row.body))
            .is_some_and(|p| p.act == ProposedAct::Inform);
        if !open || !proposed || !self.clean(mail_id)? {
            return Ok(MailActOutcome::NotAllowed);
        }
        let text = text.trim();
        let Ok(parts) = note_to_write(note) else { return Ok(MailActOutcome::Invalid) };
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Ok(MailActOutcome::Invalid);
        }
        let (path, state) = match self.existing(note, &parts.join("/")) {
            Ok(found) => found,
            Err(outcome) => return Ok(outcome),
        };
        let created = state == NoteState::Missing;
        let (tool, does, arguments, written) = if created {
            let content = format!("{text}\n");
            // The Vault's `write` unescapes `& < >` as it does for the model's calls; escaping `&` keeps the note
            // exactly the text the Approval showed.
            let escaped = format!("{}\n", text.replace('&', "&amp;"));
            ("write", MAKES, json!({ "path": path, "content": escaped }), content)
        } else {
            // A note too long to read in full cannot be changed (ADR 0064).
            let Some(whole) = self.vault.whole(&path) else { return Ok(MailActOutcome::NotAllowed) };
            // The text is in the note already, for example after Undo left it there: it is not added twice.
            if whole.text.contains(text) {
                return Ok(MailActOutcome::NotAllowed);
            }
            let (old, added) = anchored(&whole.text, text);
            if whole.text.is_empty() || whole.text.len() + added.len() > MAX_NOTE_BYTES {
                return Ok(MailActOutcome::NotAllowed);
            }
            let changes = json!([{ "old": old, "new": format!("{old}{added}") }]);
            ("edit", ADDS, json!({ "path": path, "version": whole.version, "changes": changes }), added)
        };
        let request = request(tool, does, &path, text);
        if let Err(outcome) = self.answered(&request, &arguments, choice).await? {
            return Ok(outcome);
        }
        // Without its record Undo all could not take the text out again.
        self.store.add_inform(&AppliedInform {
            mail_id: mail_id.to_string(),
            note: path,
            written,
            created,
            applied_at: self.clock.now(),
        })?;
        if row.closed_as.is_none() {
            self.store.close(mail_id, Some(InboxRowClosed::Applied), self.clock.now())?;
        }
        Ok(MailActOutcome::Done(request))
    }

    async fn undo(
        &self,
        mail_id: &str,
        choice: Option<ApprovalChoice>,
    ) -> Result<MailActOutcome, StoreError> {
        let _one_at_a_time = self.busy.lock().await;
        let Some(inform) = self.store.informs()?.into_iter().find(|i| i.mail_id == mail_id) else {
            return Ok(MailActOutcome::NotInRun);
        };
        let shown = inform.written.trim();
        // A Vault that is off or a folder that cannot be read says nothing about the note: the record stays.
        let state = self.vault.note_state(&inform.note);
        if state == NoteState::Unreadable {
            return Ok(MailActOutcome::Unavailable);
        }
        if state == NoteState::Missing {
            self.drop_record(mail_id)?;
            return Ok(MailActOutcome::TextStays(request("edit", GONE, &inform.note, shown)));
        }
        let Some(whole) = self.vault.whole(&inform.note) else {
            // Too long to change, or not readable now: only a note that reads is told apart from a failure.
            if !self.vault.has_note(&inform.note) {
                return Ok(MailActOutcome::Unavailable);
            }
            self.drop_record(mail_id)?;
            return Ok(MailActOutcome::TextStays(request("edit", STAYS, &inform.note, shown)));
        };
        let (tool, does, arguments) = if inform.created && whole.text == inform.written {
            ("trash", TRASHES, json!({ "path": inform.note, "version": whole.version }))
        } else if whole.text.matches(&inform.written).count() == 1
            && !whole_line_matches(&whole.text, &inform.written).is_empty()
        {
            // Text that Inform put after a blank line it made, with the user's own lines after it, leaves one line break,
            // so the line before it and the next one stay apart.
            let at = whole.text.find(&inform.written).unwrap_or_default();
            let behind = at + inform.written.len() < whole.text.len();
            let left = if inform.written.starts_with("\n\n") && behind { "\n" } else { "" };
            (
                "edit",
                REMOVES,
                json!({
                    "path": inform.note,
                    "version": whole.version,
                    "changes": [{ "old": inform.written, "new": left }],
                }),
            )
        } else {
            // The user changed the text Inform wrote, or it is not in the note once: they take it out by hand.
            self.drop_record(mail_id)?;
            return Ok(MailActOutcome::TextStays(request("edit", STAYS, &inform.note, shown)));
        };
        let request = request(tool, does, &inform.note, shown);
        if let Err(outcome) = self.answered(&request, &arguments, choice).await? {
            return Ok(outcome);
        }
        self.drop_record(mail_id)?;
        Ok(MailActOutcome::Done(request))
    }
}

#[cfg(test)]
mod tests {
    use super::anchored;

    #[test]
    fn the_edit_anchors_on_the_last_line_when_it_occurs_once_and_else_sends_the_whole_note() {
        let (old, added) = anchored("# Plan\n\nBring the papers.\n", "Text.");
        assert_eq!((old.as_str(), added.as_str()), ("Bring the papers.\n", "\nText.\n"));
        let (old, added) = anchored("- item\nOther.\n- item\n", "Text.");
        assert_eq!((old.as_str(), added.as_str()), ("- item\nOther.\n- item\n", "\nText.\n"));
    }
}
