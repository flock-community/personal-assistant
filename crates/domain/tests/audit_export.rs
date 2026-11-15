use std::collections::HashMap;

use chrono::{DateTime, TimeZone, Utc};
use pa_domain::audit::{AuditPage, AuditRecords, audit_export};
use pa_domain::context::SessionState;
use pa_domain::mail::{MailAssistEntry, MailAssistKind};
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, Provenance, Relation, RelationId, RoundId, Session,
    SessionId, Subject, Thread, ThreadId, ThreadSummary, UserMessage,
};
use pa_domain::round::{
    KeptSuggestion, RefKind, Suggestion, SuggestionKind, SuggestionRef, SuggestionStatus,
};
use regex::Regex;
use uuid::Uuid;

fn at(day: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, day, 8, minute, 0).unwrap()
}

fn uuid(prefix: &str) -> Uuid {
    format!("{prefix}-0000-4000-8000-000000000000").parse().unwrap()
}

fn fact(
    statement: &str,
    provenance: Provenance,
    from: DateTime<Utc>,
    to: Option<DateTime<Utc>>,
    thread: Option<ThreadId>,
    message: MessageId,
) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance,
        valid_from: from,
        valid_to: to,
        thread_id: thread,
        message_id: message,
        embedding: None,
        part: None,
        linked_to: None,
    }
}

struct Records {
    r#move: Thread,
    first: Session,
    second: Session,
    march: UserMessage,
    facts: Vec<Fact>,
    summary: ThreadSummary,
}

fn records() -> Records {
    let r#move = Thread { id: ThreadId(uuid("7a7a0000")), name: "House move".into() };
    let march = UserMessage {
        id: MessageId(uuid("11111111")),
        authored_at: at(16, 0),
        text: "we move in march".into(),
        braindump: false,
    };
    let march_fact = fact(
        "The move is planned for March.",
        Provenance::Asserted,
        at(16, 0),
        Some(at(23, 0)),
        Some(r#move.id),
        march.id,
    );
    let close_reply = AssistantMessage {
        id: MessageId(uuid("22222222")),
        authored_at: at(16, 1),
        text: "March is close.".into(),
        answers: vec![march.id],
        recalled: vec![],
    };
    let april = UserMessage {
        id: MessageId(uuid("33333333")),
        authored_at: at(23, 0),
        text: "it's april now, and I dread it".into(),
        braindump: false,
    };
    let april_fact = fact(
        "The move is planned for April.",
        Provenance::Asserted,
        at(23, 0),
        None,
        Some(r#move.id),
        april.id,
    );
    let dread_fact =
        fact("The user dreads the move.", Provenance::Inferred, at(23, 0), None, Some(r#move.id), april.id);
    let april_reply = AssistantMessage {
        id: MessageId(uuid("44444444")),
        authored_at: at(23, 1),
        text: "April then.".into(),
        answers: vec![april.id],
        recalled: vec![march_fact.id],
    };
    let first = Session {
        messages: vec![Message::User(march.clone()), Message::Assistant(close_reply)],
        thread_id: Some(r#move.id),
        closed_at: Some(at(16, 30)),
        ..Session::new(SessionId(uuid("aaaa0000").to_string()), at(16, 0), None)
    };
    let second = Session {
        messages: vec![Message::User(april), Message::Assistant(april_reply)],
        thread_id: Some(r#move.id),
        ..Session::new(SessionId(uuid("bbbb0000").to_string()), at(23, 0), None)
    };
    let summary = ThreadSummary {
        thread_id: r#move.id,
        text: "The move is planned for April.\nThe user dreads it.".into(),
        made_from: vec![dread_fact.id, april_fact.id],
    };
    Records { r#move, first, second, march, facts: vec![march_fact, april_fact, dread_fact], summary }
}

fn render(records: &Records) -> Vec<AuditPage> {
    let threads = HashMap::from([(records.r#move.id, records.r#move.clone())]);
    let summaries = HashMap::from([(records.r#move.id, records.summary.clone())]);
    let states = HashMap::from([(
        records.first.id.clone(),
        SessionState { intent: Some("Plan the move.".into()), ..SessionState::default() },
    )]);
    audit_export(&AuditRecords {
        sessions: &[records.second.clone(), records.first.clone()],
        facts: &records.facts,
        threads: &threads,
        summaries: &summaries,
        session_states: &states,
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        mail_assist: &[],
        suggestions: &[],
    })
}

fn page<'a>(pages: &'a [AuditPage], title: &str) -> &'a str {
    &pages.iter().find(|page| page.title == title).expect("page exists").markdown
}

#[test]
fn renders_the_index_one_page_per_session_thread_and_subject_and_places_them_in_a_vault() {
    let paths: Vec<String> = render(&records()).into_iter().map(|page| page.path).collect();
    assert_eq!(
        paths,
        [
            "Index.md",
            "Sessions/Session 2026-09-16 aaaa.md",
            "Sessions/Session 2026-09-23 bbbb.md",
            "Threads/Thread House move 7a7a.md",
            "Subjects/The user.md",
        ]
    );
}

#[test]
fn the_index_links_every_page_with_its_counts() {
    assert_eq!(
        page(&render(&records()), "Index"),
        "# Index

## Sessions (2)

- [[Session 2026-09-16 aaaa]] · House move · Messages: 2 · Statements: 1
- [[Session 2026-09-23 bbbb]] · House move · Messages: 2 · Statements: 2

## Threads (1)

- [[Thread House move 7a7a]] · current Facts: 2 · superseded: 1

## Subjects (1)

- [[The user]] · Facts: 3
"
    );
}

#[test]
fn a_session_page_lists_every_message_the_statements_under_each_user_message_and_the_facts_each_reply_recalled()
 {
    let pages = render(&records());
    assert_eq!(
        page(&pages, "Session 2026-09-16 aaaa"),
        "# Session 2026-09-16 aaaa

Opened 2026-09-16 08:00, closed 2026-09-16 08:30.

Thread: [[Thread House move 7a7a]]

Intent: Plan the move.

## User · 11111111

2026-09-16 08:00

> we move in march

Statements:

- 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]

## Assistant · 22222222

2026-09-16 08:01

> March is close.

Recalled nothing.
"
    );
    assert_eq!(
        page(&pages, "Session 2026-09-23 bbbb"),
        "# Session 2026-09-23 bbbb

Opened 2026-09-23 08:00.

Thread: [[Thread House move 7a7a]]

## User · 33333333

2026-09-23 08:00

> it's april now, and I dread it

Statements:

- 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
- 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

## Assistant · 44444444

2026-09-23 08:01

> April then.

Recalled:

- 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]
"
    );
}

#[test]
fn a_thread_page_shows_its_summary_and_the_facts_it_was_made_from_then_current_superseded_and_sessions() {
    assert_eq!(
        page(&render(&records()), "Thread House move 7a7a"),
        "# Thread House move 7a7a

## Thread summary

> The move is planned for April.
> The user dreads it.

Made from:

- 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
- 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

## Current Facts

- 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
- 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

## Superseded Facts

- 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]

## Sessions

- [[Session 2026-09-16 aaaa]]
- [[Session 2026-09-23 bbbb]]
"
    );
}

#[test]
fn a_thread_page_without_a_thread_summary_says_so() {
    let records = records();
    let threads = HashMap::from([(records.r#move.id, records.r#move.clone())]);
    let pages = audit_export(&AuditRecords {
        sessions: &[records.second.clone(), records.first.clone()],
        facts: &records.facts,
        threads: &threads,
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        mail_assist: &[],
        suggestions: &[],
    });
    assert!(
        page(&pages, "Thread House move 7a7a")
            .starts_with("# Thread House move 7a7a\n\n## Thread summary\n\nNone.\n\n## Current Facts")
    );
}

#[test]
fn the_users_page_lists_every_fact_about_the_user_by_thread_inferred_and_superseded_ones_included() {
    assert_eq!(
        page(&render(&records()), "The user"),
        "# The user

## House move

- 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]
- 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
- 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
"
    );
}

#[test]
fn every_link_names_a_page_and_every_heading_it_names_is_on_that_page() {
    let pages = render(&records());
    let link = Regex::new(r"\[\[([^\]#|]+)(?:#([^\]|]+))?]]").unwrap();
    let broken: Vec<String> = pages
        .iter()
        .flat_map(|page| {
            link.captures_iter(&page.markdown)
                .map(|c| (c[1].to_string(), c.get(2).map(|h| h.as_str().to_string())))
                .collect::<Vec<_>>()
        })
        .filter(|(title, heading)| {
            let Some(target) = pages.iter().find(|page| &page.title == title) else { return true };
            heading.as_ref().is_some_and(|heading| {
                !target
                    .markdown
                    .lines()
                    .any(|line| line.starts_with('#') && line.trim_start_matches(['#', ' ']) == heading)
            })
        })
        .map(|(title, heading)| format!("{title}#{heading:?}"))
        .collect();
    assert!(broken.is_empty(), "broken links: {broken:?}");
}

#[test]
fn a_fact_about_a_relation_gets_its_own_subject_page_and_a_fact_without_a_thread_says_so() {
    let records = records();
    let sister = Fact {
        subject: Subject::Relation(RelationId(uuid("5e5e0000"))),
        ..fact("My sister lives in Utrecht.", Provenance::Asserted, at(16, 0), None, None, records.march.id)
    };
    let pages = audit_export(&AuditRecords {
        sessions: std::slice::from_ref(&records.first),
        facts: &[sister],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        mail_assist: &[],
        suggestions: &[],
    });

    assert_eq!(
        page(&pages, "Relation 5e5e"),
        "# Relation 5e5e

## No thread

- 2026-09-16 08:00 – current · asserted · My sister lives in Utrecht. · [[Session 2026-09-16 aaaa#User · 11111111]] · No thread
"
    );
}

#[test]
fn every_disclosure_renders_under_its_reply_and_on_a_disclosures_page_and_so_does_a_stored_result() {
    use pa_domain::connector::{ApprovalChoice, Disclosure, ToolCall, ToolExchange};
    use pa_domain::model::{ApprovalId, ConnectorExchange, DisclosureId};

    let records = records();
    let close_reply = records.first.messages[1].id();
    let disclosure = Disclosure {
        id: DisclosureId(uuid("d15c0000")),
        session_id: records.first.id.clone(),
        reply_id: close_reply,
        connector: "mail".into(),
        tool: "search".into(),
        arguments: r#"{"query":"visa"}"#.into(),
        approval_id: ApprovalId(uuid("a0a00000")),
        choice: ApprovalChoice::Once,
        disclosed_at: at(16, 1),
    };
    let exchange = |result: &str| ConnectorExchange {
        id: MessageId::mint(),
        authored_at: at(16, 1),
        exchange: ToolExchange {
            call: ToolCall { id: "c".into(), name: "mail_search".into(), arguments: "{}".into() },
            result: result.into(),
            connector_content: true,
        },
    };
    let threads = HashMap::from([(records.r#move.id, records.r#move.clone())]);
    let exchanges = HashMap::from([(close_reply, vec![exchange("mail says: visa"), exchange("")])]);
    let pages = audit_export(&AuditRecords {
        sessions: &[records.first.clone(), records.second.clone()],
        facts: &records.facts,
        threads: &threads,
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: std::slice::from_ref(&disclosure),
        exchanges: &exchanges,
        relations: &HashMap::new(),
        mail_assist: &[],
        suggestions: &[],
    });

    let first = page(&pages, "Session 2026-09-16 aaaa");
    assert!(first.contains(
        "Sent out:\n\n- 2026-09-16 08:01 · mail search · {\"query\":\"visa\"} · once · [[Session 2026-09-16 aaaa#Assistant · 22222222]]\n"
    ));
    assert_eq!(first.matches("## Connector · mail search\n\n> mail says: visa").count(), 1);
    assert_eq!(first.matches("## Connector").count(), 1);
    assert!(!page(&pages, "Session 2026-09-23 bbbb").contains("Sent out"));
    assert!(page(&pages, "Disclosures").contains(r#"{"query":"visa"}"#));
    assert!(page(&pages, "Index").contains("## Disclosures (1)\n\n- [[Disclosures]]"));
    assert!(render(&records).iter().all(|p| p.title != "Disclosures"));
}

#[test]
fn a_relations_subject_page_carries_its_name_and_a_link_fact_renders_on_the_pages_of_both_relations() {
    let records = records();
    let al = Relation { id: RelationId(uuid("a1a10000")), name: "Al".into() };
    let alice = Relation { id: RelationId(uuid("a11c0000")), name: "Alice".into() };
    let link = Fact {
        subject: Subject::Relation(al.id),
        linked_to: Some(alice.id),
        ..fact("Al is Alice.", Provenance::Asserted, at(16, 0), None, None, records.march.id)
    };
    let pages = audit_export(&AuditRecords {
        sessions: std::slice::from_ref(&records.first),
        facts: &[link],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &[(al.id, al.clone()), (alice.id, alice.clone())].into_iter().collect(),

        mail_assist: &[],
        suggestions: &[],
    });

    for title in ["Relation Al a1a1", "Relation Alice a11c"] {
        assert!(page(&pages, title).contains("· asserted · Al is Alice. ·"), "{title}");
    }
    assert!(
        page(&pages, "Index")
            .contains("- [[Relation Al a1a1]] · Facts: 1\n- [[Relation Alice a11c]] · Facts: 1\n")
    );
}

fn mail_assist_row(mail: &str, kind: MailAssistKind, model: Option<&str>, body: &str) -> MailAssistEntry {
    MailAssistEntry {
        mail_id: mail.into(),
        thread_id: format!("t-{mail}"),
        kind,
        body: body.into(),
        model: model.map(str::to_string),
        created_at: at(16, 1),
        updated_at: at(16, 5),
    }
}

fn render_mail_assist(rows: &[MailAssistEntry]) -> Vec<AuditPage> {
    audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        mail_assist: rows,
        suggestions: &[],
    })
}

#[test]
fn the_mail_assist_page_lists_every_row_with_its_mail_thread_kind_model_dates_and_body() {
    let pages = render_mail_assist(&[
        mail_assist_row("m1", MailAssistKind::Summary, Some("test-model"), "Anna asks\nfor a viewing."),
        mail_assist_row("m2", MailAssistKind::Draft, None, "Dear Anna"),
    ]);

    assert_eq!(
        page(&pages, "Mail assist"),
        "# Mail assist\n\n\
         m1 · thread t-m1 · summary · test-model · created 2026-09-16 08:01 · updated 2026-09-16 08:05\n\n\
         > Anna asks\n> for a viewing.\n\n\
         m2 · thread t-m2 · draft · no model · created 2026-09-16 08:01 · updated 2026-09-16 08:05\n\n\
         > Dear Anna\n"
    );
    assert_eq!(pages.iter().find(|p| p.title == "Mail assist").unwrap().path, "Mail assist.md");
    assert!(page(&pages, "Index").contains("## Mail assist (2)\n\n- [[Mail assist]]"));
}

#[test]
fn without_mail_assist_rows_there_is_no_mail_assist_page() {
    let pages = render_mail_assist(&[]);

    assert!(pages.iter().all(|p| p.title != "Mail assist"));
    assert!(!page(&pages, "Index").contains("Mail assist"));
}

fn render_suggestions(suggestions: &[Suggestion]) -> Vec<AuditPage> {
    audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        mail_assist: &[],
        suggestions,
    })
}

#[test]
fn the_suggestions_page_lists_every_suggestion_with_its_status_refs_and_feedback() {
    let mut dismissed = KeptSuggestion {
        kind: SuggestionKind::NextStep,
        title: "Call the notary".into(),
        body: "Ask about Friday.".into(),
        rationale: "The offer is due.".into(),
        refs: vec![
            SuggestionRef { kind: RefKind::Note, path: "House.md".into(), text: None },
            SuggestionRef { kind: RefKind::Task, path: "House.md".into(), text: Some("Call".into()) },
        ],
    }
    .into_suggestion(RoundId::mint(), at(16, 1));
    dismissed.status = SuggestionStatus::Dismissed;
    dismissed.status_at = Some(at(16, 5));
    dismissed.feedback = Some("Done already".into());

    let pages = render_suggestions(&[dismissed]);

    assert_eq!(
        page(&pages, "Suggestions"),
        "# Suggestions\n\n\
         next_step · dismissed · created 2026-09-16 08:01 · answered 2026-09-16 08:05\n\n\
         **Call the notary**\n\n> Ask about Friday.\n\nWhy: The offer is due.\n\
         - note House.md\n- task House.md · Call\n\nFeedback:\n\n> Done already\n"
    );
    assert!(page(&pages, "Index").contains("## Suggestions (1)\n\n- [[Suggestions]]"));
    assert!(render_suggestions(&[]).iter().all(|p| p.title != "Suggestions"));
}
