//! The Notebook (ADR 0008): pages computed over Facts by templates. No model writes them.

use std::collections::HashMap;
use std::fmt::Write;

use crate::format::{day, minute};
use crate::model::{Fact, MessageId, Provenance, Session, Thread, ThreadId};

/// The Session log page. Only asserted and confirmed Facts render.
pub fn session_log(sessions: &[Session], facts: &[Fact], threads: &HashMap<ThreadId, Thread>) -> String {
    let mut facts_by_message: HashMap<MessageId, Vec<&Fact>> = HashMap::new();
    for fact in facts.iter().filter(|fact| fact.provenance != Provenance::Inferred) {
        facts_by_message.entry(fact.message_id).or_default().push(fact);
    }
    let mut newest_first: Vec<&Session> = sessions.iter().collect();
    newest_first.sort_by_key(|session| std::cmp::Reverse(session.opened_at));

    let mut page = String::from("# Session log\n");
    for session in newest_first {
        let thread =
            session.thread_id.and_then(|id| threads.get(&id)).map_or("No thread", |t| t.name.as_str());
        let _ = write!(
            page,
            "\n## {} · {thread}\n\nOpened {}",
            day(session.opened_at),
            minute(session.opened_at)
        );
        if let Some(closed_at) = session.closed_at {
            let _ = write!(page, ", closed {}", minute(closed_at));
        }
        page.push_str(".\n");
        let session_facts: Vec<&Fact> = session
            .messages
            .iter()
            .flat_map(|message| facts_by_message.get(&message.id()).into_iter().flatten().copied())
            .collect();
        if !session_facts.is_empty() {
            page.push('\n');
        }
        for fact in session_facts {
            let _ = write!(page, "- {}: {}", day(fact.valid_from), fact.statement);
            if let Some(valid_to) = fact.valid_to {
                let _ = write!(page, " (superseded {})", day(valid_to));
            }
            page.push('\n');
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeZone, Utc};

    use super::*;
    use crate::model::{FactId, Message, SessionId, Subject, UserMessage};

    fn at(day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, day, 8, 0, 0).unwrap()
    }

    fn fact(
        message: &UserMessage,
        statement: &str,
        provenance: Provenance,
        valid_to: Option<DateTime<Utc>>,
    ) -> Fact {
        Fact {
            id: FactId::mint(),
            statement: statement.into(),
            subject: Subject::User,
            provenance,
            valid_from: message.authored_at,
            valid_to,
            thread_id: None,
            message_id: message.id,
            embedding: None,
            part: None,
        }
    }

    #[test]
    fn renders_sessions_newest_first_with_their_asserted_and_confirmed_facts_and_marks_superseded_ones() {
        let r#move = Thread { id: ThreadId::mint(), name: "House move".into() };
        let first = UserMessage { id: MessageId::mint(), authored_at: at(16), text: "March".into() };
        let second = UserMessage { id: MessageId::mint(), authored_at: at(23), text: "April".into() };
        let a = Session {
            messages: vec![Message::User(first.clone())],
            thread_id: Some(r#move.id),
            closed_at: Some(at(16) + chrono::Duration::seconds(1800)),
            ..Session::new(SessionId("a".into()), at(16), None)
        };
        let b = Session {
            messages: vec![Message::User(second.clone())],
            ..Session::new(SessionId("b".into()), at(23), None)
        };

        let page = session_log(
            &[a, b],
            &[
                fact(&first, "The move is planned for March.", Provenance::Asserted, Some(at(23))),
                fact(&first, "The user dreads moving.", Provenance::Inferred, None),
                fact(&second, "The move is planned for April.", Provenance::Confirmed, None),
            ],
            &HashMap::from([(r#move.id, r#move.clone())]),
        );

        assert_eq!(
            page,
            "# Session log\n\n## 2026-09-23 · No thread\n\nOpened 2026-09-23 08:00.\n\n- 2026-09-23: The move is planned for April.\n\n## 2026-09-16 · House move\n\nOpened 2026-09-16 08:00, closed 2026-09-16 08:30.\n\n- 2026-09-16: The move is planned for March. (superseded 2026-09-23)\n"
        );
    }
}
