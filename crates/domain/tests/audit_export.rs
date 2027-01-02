use std::collections::HashMap;

use chrono::{DateTime, TimeZone, Utc};
use pa_domain::audit::{AuditPage, AuditRecords, audit_export};
use pa_domain::context::{Place, SessionState};
use pa_domain::delegation::{Agent, Delegation, DelegationState, Step, StepKind};
use pa_domain::mail::{MailAssistEntry, MailAssistKind, MailAssistOrigin, MailAssistRun, MailRunOutcome};
use pa_domain::model::{
    AssistantMessage, DelegationId, Fact, FactId, Message, MessageId, Mode, Provenance, Relation, RelationId,
    RoundId, ScheduledTaskId, Session, SessionId, Subject, Thread, ThreadId, ThreadSummary, UserMessage,
};
use pa_domain::round::{GMAIL, RoundBrief, RoundOutcome, ScheduledTask, TaskFailure, TaskRun, Trigger};
use regex::Regex;
use uuid::Uuid;

fn at(day: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, day, 8, minute, 0).unwrap()
}

fn place() -> Place {
    Place::new("Amsterdam", "Europe/Amsterdam").unwrap()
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
        mode: Mode::Sparring.id(),
        attachments: Vec::new(),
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
        mode: Mode::Sparring.id(),
        attachments: Vec::new(),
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
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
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

## Sessions · 2

- [[Session 2026-09-16 aaaa|House move]] · 16 Sep · 2 messages
- [[Session 2026-09-23 bbbb|House move]] · 23 Sep · 2 messages · *open*

## Threads · 1

- [[Thread House move 7a7a]] · current Facts: 2 · superseded: 1

## Subjects · 1

- [[The user]] · Facts: 3
"
    );
}

#[test]
fn an_index_line_reads_as_the_sessions_title_else_its_threads_name_else_session() {
    let mut records = records();
    records.first.thread_id = None;
    records.second.title = Some("Moving date".into());
    let index = page(&render(&records), "Index").to_string();

    assert!(index.contains("- [[Session 2026-09-16 aaaa|Session]] · 16 Sep · 2 messages\n"), "{index}");
    assert!(
        index.contains("- [[Session 2026-09-23 bbbb|Moving date]] · 23 Sep · 2 messages · *open*\n"),
        "{index}"
    );
    assert!(!index.contains("No thread"), "{index}");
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
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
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
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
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
        session_id: Some(records.first.id.clone()),
        reply_id: Some(close_reply),
        connector: "mail".into(),
        tool: "search".into(),
        arguments: r#"{"query":"visa"}"#.into(),
        destination: None,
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
            links: Vec::new(),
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
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    });

    let first = page(&pages, "Session 2026-09-16 aaaa");
    assert!(first.contains(
        "Sent out:\n\n- 2026-09-16 08:01 · mail search · {\"query\":\"visa\"} · once · [[Session 2026-09-16 aaaa#Assistant · 22222222]]\n"
    ));
    assert_eq!(first.matches("## Connector · mail search\n\n> mail says: visa").count(), 1);
    assert_eq!(first.matches("## Connector").count(), 1);
    assert!(!page(&pages, "Session 2026-09-23 bbbb").contains("Sent out"));
    assert!(page(&pages, "Disclosures").contains(r#"{"query":"visa"}"#));
    assert!(page(&pages, "Index").contains("## Disclosures · 1\n\n- [[Disclosures]]"));
    assert!(render(&records).iter().all(|p| p.title != "Disclosures"));
}

#[test]
fn a_disclosure_of_a_sync_has_no_session_and_no_reply_and_shows_on_the_disclosures_page_and_in_no_session() {
    use pa_domain::connector::{ApprovalChoice, Disclosure};
    use pa_domain::model::{ApprovalId, DisclosureId};

    let records = records();
    let sent = Disclosure {
        id: DisclosureId(uuid("d15c0001")),
        session_id: None,
        reply_id: None,
        connector: "acme".into(),
        tool: "item_close".into(),
        arguments: r#"{"id":"t1","title":"Buy milk"}"#.into(),
        destination: None,
        approval_id: ApprovalId(uuid("a0a00001")),
        choice: ApprovalChoice::Always,
        disclosed_at: at(16, 2),
    };
    let pages = audit_export(&AuditRecords {
        sessions: &[records.first.clone(), records.second.clone()],
        facts: &records.facts,
        threads: &HashMap::from([(records.r#move.id, records.r#move.clone())]),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: std::slice::from_ref(&sent),
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    });

    assert!(page(&pages, "Disclosures").contains(
        "- 2026-09-16 08:02 · acme item_close · {\"id\":\"t1\",\"title\":\"Buy milk\"} · always · no Session\n"
    ));
    assert!(page(&pages, "Index").contains("## Disclosures · 1\n\n- [[Disclosures]]"));
    for title in ["Session 2026-09-16 aaaa", "Session 2026-09-23 bbbb"] {
        assert!(!page(&pages, title).contains("Sent out"));
    }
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
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    });

    for title in ["Relation Al a1a1", "Relation Alice a11c"] {
        assert!(page(&pages, title).contains("· asserted · Al is Alice. ·"), "{title}");
    }
    assert!(
        page(&pages, "Index")
            .contains("- [[Relation Al a1a1]] · Facts: 1\n- [[Relation Alice a11c]] · Facts: 1\n")
    );
}

#[test]
fn a_relations_page_lists_the_mail_addresses_the_user_gave_it_also_without_facts() {
    let records = records();
    let anna = Relation { id: RelationId(uuid("a2a20000")), name: "Anna".into() };
    let bob = Relation { id: RelationId(uuid("b0b00000")), name: "Bob".into() };
    let rows = Fact {
        subject: Subject::Relation(anna.id),
        ..fact("Anna rows.", Provenance::Asserted, at(16, 0), None, None, records.march.id)
    };
    let pages = audit_export(&AuditRecords {
        sessions: std::slice::from_ref(&records.first),
        facts: &[rows],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &[(anna.id, anna.clone()), (bob.id, bob.clone())].into_iter().collect(),
        addresses: &[
            ("a.smit@work.nl".into(), anna.id),
            ("anna@example.com".into(), anna.id),
            ("bob@example.com".into(), bob.id),
        ],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    });

    assert!(
        page(&pages, "Relation Anna a2a2")
            .contains("Mail addresses you gave this person: a.smit@work.nl, anna@example.com\n")
    );
    assert!(
        page(&pages, "Relation Bob b0b0").contains("Mail addresses you gave this person: bob@example.com\n")
    );
    assert!(page(&pages, "Relation Bob b0b0").contains("No Facts."));
}

fn mail_assist_row(mail: &str, kind: MailAssistKind, model: Option<&str>, body: &str) -> MailAssistEntry {
    MailAssistEntry {
        mail_id: mail.into(),
        thread_id: format!("t-{mail}"),
        kind,
        body: body.into(),
        model: model.map(str::to_string),
        origin: Some(MailAssistOrigin::Prefetch),
        created_at: at(16, 1),
        updated_at: at(16, 5),
    }
}

fn render_mail_assist(rows: &[MailAssistEntry], runs: &[MailAssistRun]) -> Vec<AuditPage> {
    audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: rows,
        mail_runs: runs,
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    })
}

#[test]
fn the_mail_assist_page_lists_every_row_with_its_mail_thread_kind_model_dates_and_body() {
    let pages = render_mail_assist(
        &[
            mail_assist_row("m1", MailAssistKind::Summary, Some("test-model"), "Anna asks\nfor a viewing."),
            MailAssistEntry {
                origin: Some(MailAssistOrigin::User),
                ..mail_assist_row("m2", MailAssistKind::Draft, None, "Dear Anna")
            },
            MailAssistEntry { origin: None, ..mail_assist_row("m3", MailAssistKind::Verdict, None, "{}") },
        ],
        &[],
    );

    assert_eq!(
        page(&pages, "Mail assist"),
        "# Mail assist\n\n\
         m1 · thread t-m1 · summary · asked by the prefetch · test-model · created 2026-09-16 08:01 · updated 2026-09-16 08:05\n\n\
         > Anna asks\n> for a viewing.\n\n\
         m2 · thread t-m2 · draft · asked by the user · no model · created 2026-09-16 08:01 · updated 2026-09-16 08:05\n\n\
         > Dear Anna\n\n\
         m3 · thread t-m3 · verdict · origin unknown · no model · created 2026-09-16 08:01 · updated 2026-09-16 08:05\n\n\
         > {}\n"
    );
    assert_eq!(pages.iter().find(|p| p.title == "Mail assist").unwrap().path, "Mail assist.md");
    assert!(page(&pages, "Index").contains("## Mail assist (3)\n\n- [[Mail assist]] · Runs: 0\n"));
}

#[test]
fn without_mail_assist_rows_there_is_no_mail_assist_page() {
    let pages = render_mail_assist(&[], &[]);

    assert!(pages.iter().all(|p| p.title != "Mail assist"));
    assert!(!page(&pages, "Index").contains("Mail assist"));
}

#[test]
fn the_mail_assist_page_lists_the_runs_oldest_first_also_without_rows() {
    let run = |task: &str, start: u32, outcome, counts: [usize; 4]| MailAssistRun {
        task: task.into(),
        started_at: at(16, start),
        ended_at: at(16, start + 1),
        outcome,
        handled: counts[0],
        skipped: counts[1],
        deleted: counts[2],
        blanked: counts[3],
    };
    let pages = render_mail_assist(
        &[],
        &[
            run("prefetch", 10, MailRunOutcome::Stopped, [2, 1, 0, 0]),
            run("sweep", 5, MailRunOutcome::Done, [0, 0, 4, 1]),
        ],
    );

    assert_eq!(
        page(&pages, "Mail assist"),
        "# Mail assist\n\n## Runs\n\n\
         - sweep · started 2026-09-16 08:05 · ended 2026-09-16 08:06 · done · deleted 4 · blanked 1\n\
         - prefetch · started 2026-09-16 08:10 · ended 2026-09-16 08:11 · stopped · handled 2 · skipped 1\n"
    );
    assert!(page(&pages, "Index").contains("## Mail assist (0)\n\n- [[Mail assist]] · Runs: 2\n"));
}

fn render_scheduled(briefs: &[RoundBrief], tasks: &[ScheduledTask], task_runs: &[TaskRun]) -> Vec<AuditPage> {
    audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs,
        tasks,
        task_runs,
        matters: &[],
        place: &place(),
        delegations: &[],
        delegation_steps: &HashMap::new(),
    })
}

fn render_briefs(briefs: &[RoundBrief]) -> Vec<AuditPage> {
    render_scheduled(briefs, &[], &[])
}

#[test]
fn the_scheduled_tasks_page_lists_each_task_with_its_prompt_and_its_runs() {
    let task = ScheduledTask {
        id: ScheduledTaskId::mint(),
        name: Some("Garage".into()),
        prompt: "Remind me to call the garage".into(),
        enabled: true,
        trigger: Trigger::Once,
        next_at: None,
        ..ScheduledTask::off_the_list(at(16, 0))
    };
    let mail = ScheduledTask {
        id: ScheduledTaskId::mint(),
        name: None,
        prompt: "Tell me what the school newsletter means for our week".into(),
        wait_for_idle: false,
        scope: vec![GMAIL.into()],
        ..task.clone()
    };
    let run = TaskRun {
        id: RoundId::mint(),
        task_id: task.id,
        started_at: at(16, 5),
        ended_at: at(16, 6),
        outcome: RoundOutcome::Briefed,
        failure: None,
        session_id: None,
        model: None,
    };
    let failed = TaskRun {
        id: RoundId::mint(),
        started_at: at(16, 30),
        ended_at: at(16, 31),
        outcome: RoundOutcome::Failed,
        failure: Some(TaskFailure::GaveWay),
        ..run.clone()
    };

    let pages = render_scheduled(&[], &[task, mail], &[failed, run]);

    assert_eq!(
        page(&pages, "Scheduled tasks"),
        "# Scheduled tasks\n\n\
         ## Garage\n\n\
         Created 2026-09-16 08:00 · Once · done · waits until you are idle · local only\n\n\
         > Remind me to call the garage\n\n- 2026-09-16 08:05 · briefed\n\
         - 2026-09-16 08:30 · failed (gave_way)\n\n\
         ## Tell me what the school newsletter means for our week\n\n\
         Created 2026-09-16 08:00 · Once · done · reads Gmail\n\n\
         > Tell me what the school newsletter means for our week\n"
    );
    assert!(page(&pages, "Index").contains("## Scheduled tasks (2)\n\n- [[Scheduled tasks]]"));
}

#[test]
fn the_latest_developments_page_lists_every_kept_brief_oldest_first() {
    let brief = |minute: u32, text: &str, from_mail: bool| RoundBrief {
        round_id: RoundId::mint(),
        written_at: at(16, minute),
        text: text.into(),
        fingerprint: "f".into(),
        from_mail,
        model: Some("test-model".into()),
    };

    let pages = render_briefs(&[brief(5, "The viewing moved.", true), brief(1, "Offer due Friday.", false)]);

    assert_eq!(
        page(&pages, "Latest developments"),
        "# Latest developments\n\n\
         Written 2026-09-16 08:01 · test-model\n\n> Offer due Friday.\n\n\
         Written 2026-09-16 08:05 · test-model · read mail\n\n> The viewing moved.\n"
    );
    assert!(page(&pages, "Index").contains("## Latest developments (2)\n\n- [[Latest developments]]"));
    assert!(render_briefs(&[]).iter().all(|p| p.title != "Latest developments"));
}

fn check_in(id: &str, opened_at: DateTime<Utc>, answer: Option<(&str, &str)>) -> Session {
    let question = AssistantMessage {
        id: MessageId::mint(),
        authored_at: opened_at,
        text: pa_domain::context::check_in_message().into(),
        answers: vec![],
        recalled: vec![],
    };
    let mut messages = vec![Message::Assistant(question)];
    if let Some((message_id, text)) = answer {
        messages.push(Message::User(UserMessage {
            id: MessageId(uuid(message_id)),
            authored_at: opened_at + chrono::Duration::minutes(1),
            text: text.into(),
            mode: Mode::Sparring.id(),
            attachments: Vec::new(),
        }));
    }
    Session { messages, ..Session::new(SessionId(uuid(id).to_string()), opened_at, None) }
}

fn render_sessions(
    sessions: &[Session],
    facts: &[Fact],
    states: &HashMap<SessionId, SessionState>,
) -> Vec<AuditPage> {
    audit_export(&AuditRecords {
        sessions,
        facts,
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: states,
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    })
}

#[test]
fn the_focus_of_each_day_is_the_answer_to_its_earliest_answered_check_in_where_the_user_is() {
    // 23:30 UTC on the 16th is the 17th in Amsterdam.
    let late = check_in(
        "cccc0000",
        Utc.with_ymd_and_hms(2026, 9, 16, 23, 30, 0).unwrap(),
        Some(("55555555", "Finish the tax return")),
    );
    let unanswered = check_in("dddd0000", at(16, 0), None);
    let first = check_in("eeee0000", at(16, 5), Some(("66666666", "Call the movers")));
    let second = check_in("ffff0000", at(16, 40), Some(("77777777", "Something else")));
    let pages = render_sessions(&[second, late, unanswered, first], &[], &HashMap::new());

    assert_eq!(
        page(&pages, "Focus by day"),
        "# Focus by day

## 2026-09-16

> Call the movers

The answer to the check-in: [[Session 2026-09-16 eeee#User · 66666666]]

## 2026-09-17

> Finish the tax return

The answer to the check-in: [[Session 2026-09-16 cccc#User · 55555555]]
"
    );
    assert!(page(&pages, "Index").contains("\n## Focus by day (2)\n\n- [[Focus by day]]\n"));
    assert!(
        page(&pages, "Session 2026-09-16 eeee")
            .contains("\nCheck-in: its answer is the focus of 2026-09-16, in [[Focus by day]].\n")
    );
    assert!(!page(&pages, "Session 2026-09-16 ffff").contains("Check-in:"));
}

#[test]
fn without_an_answered_check_in_there_is_no_focus_page() {
    let pages = render_sessions(&[check_in("dddd0000", at(16, 0), None)], &[], &HashMap::new());

    assert!(pages.iter().all(|page| page.title != "Focus by day"));
    assert!(!page(&pages, "Index").contains("Focus"));
}

#[test]
fn a_session_page_shows_the_whole_session_state() {
    let records = records();
    let state = SessionState {
        intent: Some("Plan the move.".into()),
        language: Some("Dutch".into()),
        constraints: vec!["No moving on a weekday.".into()],
        removed_constraints: vec!["Before February.".into()],
        decisions: vec!["Hire movers.".into()],
        open_questions: vec!["Which movers?".into()],
    };
    let states = HashMap::from([(records.first.id.clone(), state)]);
    let pages = render_sessions(std::slice::from_ref(&records.first), &[], &states);

    assert!(page(&pages, "Session 2026-09-16 aaaa").contains(
        "\nIntent: Plan the move.

Language: Dutch

Constraints:

- No moving on a weekday.

Removed constraints:

- Before February.

Decisions:

- Hire movers.

Open questions:

- Which movers?
"
    ));
}

#[test]
fn a_fact_line_names_the_part_of_the_model_it_belongs_to() {
    let records = records();
    let backstory = Fact {
        part: Some(pa_domain::model::ModelPart::Backstory),
        ..fact("I live in Utrecht.", Provenance::Asserted, at(16, 0), None, None, records.march.id)
    };
    let pages = render_sessions(std::slice::from_ref(&records.first), &[backstory], &HashMap::new());

    assert!(page(&pages, "The user").contains(" · asserted · Backstory · I live in Utrecht. · "));
}

#[test]
fn the_mail_inbox_runs_page_lists_each_run_with_its_summary_and_the_mails_it_took() {
    use pa_domain::mail::{InboxRowClosed, InboxRowState, InboxRun, InboxRunMail, InboxRunOrigin};
    let run = InboxRun {
        id: 1,
        origin: InboxRunOrigin::User,
        started_at: at(16, 1),
        ended_at: Some(at(16, 4)),
        outcome: Some(MailRunOutcome::Done),
        summary: Some("Anna asks for a viewing.".into()),
        older_not_read: true,
    };
    let mail = |id: &str, state, closed_as| InboxRunMail {
        mail_id: id.into(),
        run_id: 1,
        thread_id: format!("t-{id}"),
        position: 1,
        state,
        closed_as,
        closed_at: closed_as.map(|_| at(16, 6)),
        waiting_for: false,
    };
    let mails = [
        mail("m1", InboxRowState::Proposed, None),
        mail("m2", InboxRowState::Instructing, Some(InboxRowClosed::Skipped)),
    ];

    let pages = audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[run],
        inbox_mails: &mails,
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        delegations: &[],
        delegation_steps: &HashMap::new(),
        matters: &[],
        place: &place(),
    });

    assert_eq!(
        page(&pages, "Mail inbox runs"),
        "# Mail inbox runs\n\n## Run 1 · user · started 2026-09-16 08:01 · ended 2026-09-16 08:04 · done\n\n\
         Older mail was not read.\n\n> Anna asks for a viewing.\n\n\
         - m1 · thread t-m1 · proposed · open\n\
         - m2 · thread t-m2 · instructing · skipped 2026-09-16 08:06\n"
    );
    assert!(page(&pages, "Index").contains("## Mail inbox runs (1)\n\n- [[Mail inbox runs]]\n"));
}

#[test]
fn work_handed_to_an_agent_is_exported_with_its_brief_and_its_answer() {
    let work = Delegation {
        id: DelegationId::mint(),
        session_id: None,
        source: None,
        agent: Some(Agent::Pi),
        folder: Some("/code/app".into()),
        brief: "Add a dark theme.\nRun the tests.".into(),
        state: DelegationState::Finished,
        branch: Some("assistant/1".into()),
        changes: Some("Its changes are on a branch.".into()),
        result: Some("Done.".into()),
        created_at: "2026-09-16T08:00:00Z".parse().unwrap(),
        started_at: None,
        ended_at: None,
    };
    let step = Step { at: work.created_at, kind: StepKind::Did, text: "Run make\ntest".into() };
    let steps = HashMap::from([(work.id, vec![step])]);
    let pages = audit_export(&AuditRecords {
        sessions: &[],
        facts: &[],
        threads: &HashMap::new(),
        summaries: &HashMap::new(),
        session_states: &HashMap::new(),
        disclosures: &[],
        exchanges: &HashMap::new(),
        relations: &HashMap::new(),
        addresses: &[],
        mail_assist: &[],
        mail_runs: &[],
        mail_failures: &[],
        inbox_runs: &[],
        inbox_mails: &[],
        briefs: &[],
        tasks: &[],
        task_runs: &[],
        matters: &[],
        delegations: &[work],
        delegation_steps: &steps,
        place: &place(),
    });
    assert_eq!(
        page(&pages, "Delegations"),
        "# Delegations\n\n## 2026-09-16 08:00 · finished\n\nPi in /code/app\n\n\
         > Add a dark theme.\n> Run the tests.\n\n> Its changes are on a branch.\n\n> Done.\n\nSteps:\n\n\
         - 2026-09-16 08:00 did: Run make test\n"
    );
    assert!(page(&pages, "Index").contains("## Delegations (1)\n\n- [[Delegations]]"));
}
