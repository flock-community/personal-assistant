//! Erase Everything (ADR 0041) against a real database file: every table of Personal Data is emptied, the settings
//! stay, and nothing erased is left in the bytes of the file.

use chrono::{DateTime, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{
    ApprovalStore, AssistantNameStore, AttachmentStore, BlockedCallLog, BriefStore, CalendarStore,
    DelegationStore, DisclosureStore, ErasedData, EventChanges, EventWindow, ExtensionStore, FactStore,
    HarnessStore, MailAssistStore, MailInboxRunStore, MatterStore, MatterSweep, PageSources,
    PersonalDataStore, RelationStore, RemoteCalendar, RemoteEvent, RoundStore, SessionRepository,
    SessionStateStore, SweepOutcome, SyncStore, TaskStore, ThreadStore, ThreadSummaryStore,
    VaultSettingStore, WrittenPage,
};
use pa_domain::attachment::{Attachment, AttachmentKind};
use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, Disclosure, PendingApproval, StandingApproval, ToolCall, ToolExchange,
    ToolKind,
};
use pa_domain::context::SessionState;
use pa_domain::delegation::{Agent, Delegation, DelegationState};
use pa_domain::egress::BlockedCall;
use pa_domain::mail::{
    InboxRowState, InboxRunMail, InboxRunOrigin, MailAssistEntry, MailAssistKind, MailAssistOrigin,
    MailAssistRun, MailFailureCause, MailRunOutcome,
};
use pa_domain::matter::{ItemKind, Matter, MatterAnswer, MatterSource, MatterState, SeenItem};
use pa_domain::model::{
    ApprovalId, AssistantMessage, AttachmentId, DelegationId, DisclosureId, Fact, FactId, MatterId, Message,
    MessageId, ProjectId, Provenance, RoundId, Session, SessionId, Subject, SubtaskId, TaskId, Thread,
    ThreadId, ThreadSummary, UserMessage,
};
use pa_domain::round::{Round, RoundBrief, RoundOutcome, ScheduledTask, TaskRun};
use pa_domain::tasks::{
    Author, Change, Consent, ExtensionSettings, Fields, Kept, PendingChange, Project, RemoteProject,
    RemoteTask, Replaced, Subtask, Task,
};
use pa_domain::vault::VaultChoice;
use rusqlite::Connection;
use tempfile::TempDir;

/// The tables that hold what the user set up, not Personal Data, and the schema's own.
const KEPT: &[&str] = &[
    "standing_approvals",
    "harness_overrides",
    "vault_setting",
    "assistant_name",
    "modes",
    "mode_defaults",
    "extension_settings",
    "extension_storage",
    // The Calendars are setup (ADR 0077); their Events and points are erased.
    "calendars",
    "schema_history",
];

/// A word that appears in nothing but the Personal Data, so the file can be searched for it.
const TOKEN: &str = "zzqwombatrix";

const CONSENT: Consent = Consent { id: ApprovalId(uuid::Uuid::from_u128(7)), version: 1 };

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

fn count(raw: &Connection, table: &str) -> i64 {
    raw.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

fn grant(session_id: Option<SessionId>, tool: &str) -> StandingApproval {
    StandingApproval {
        id: ApprovalId::mint(),
        connector: "gmail".into(),
        tool: tool.into(),
        session_id,
        origin: pa_domain::connector::ApprovalOrigin::Model,
        granted_at: at("2026-09-25T06:00:00Z"),
    }
}

/// Fills every table of Personal Data, each row carrying the token where it holds text.
fn fill(store: &SqliteStore) -> SessionId {
    let thread = Thread { id: ThreadId::mint(), name: format!("Move {TOKEN}") };
    ThreadStore::save(store, &thread).unwrap();
    let session = store
        .open(&Session {
            thread_id: Some(thread.id),
            ..Session::new(SessionId::mint(), at("2026-09-25T06:00:00Z"), None)
        })
        .unwrap();
    let question =
        UserMessage::new(MessageId::mint(), at("2026-09-25T06:00:00Z"), format!("we move {TOKEN}"));
    store.append(&session, &[Message::User(question.clone())]).unwrap();
    let attachment = Attachment {
        id: AttachmentId::mint(),
        name: format!("{TOKEN}.txt"),
        media_type: "text/plain".into(),
        size: 12,
        kind: AttachmentKind::Document,
        text: Some(TOKEN.into()),
        page_images: 0,
    };
    AttachmentStore::save(store, &attachment, format!("bytes {TOKEN}").as_bytes()).unwrap();
    store.attach(question.id, &[attachment.id]).unwrap();
    let reply = AssistantMessage {
        id: MessageId::mint(),
        authored_at: at("2026-09-25T06:01:00Z"),
        text: format!("Moving {TOKEN} then."),
        answers: vec![question.id],
        recalled: vec![],
    };
    let exchange = ToolExchange {
        call: ToolCall {
            id: "call_1".into(),
            name: "gmail_search_messages".into(),
            arguments: format!("{{\"q\":\"{TOKEN}\"}}"),
        },
        result: format!("mail about {TOKEN}"),
        connector_content: true,
        links: Vec::new(),
    };
    store.append_reply(&session, &reply, std::slice::from_ref(&exchange)).unwrap();
    SessionStateStore::save(
        store,
        &session,
        &SessionState {
            intent: Some(format!("Plan {TOKEN}")),
            decisions: vec![TOKEN.into()],
            ..SessionState::default()
        },
    )
    .unwrap();

    let relation = store.named(&format!("Anouk{TOKEN}")).unwrap();
    store.add_address(relation.id, &format!("anouk{TOKEN}@example.com")).unwrap();
    let mine = Fact {
        id: FactId::mint(),
        statement: format!("I move to {TOKEN}."),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: at("2026-09-25T06:00:00Z"),
        valid_to: None,
        thread_id: Some(thread.id),
        message_id: question.id,
        embedding: Some(vec![123.456, -654.321, 42.4242]),
        part: None,
        linked_to: None,
    };
    let theirs = Fact {
        id: FactId::mint(),
        subject: Subject::Relation(relation.id),
        statement: format!("Anouk{TOKEN} helps."),
        ..mine.clone()
    };
    FactStore::save(store, &mine).unwrap();
    FactStore::save(store, &theirs).unwrap();
    ThreadSummaryStore::save(
        store,
        &ThreadSummary { thread_id: thread.id, text: format!("A move {TOKEN}."), made_from: vec![mine.id] },
    )
    .unwrap();
    store.mark_pending(&[thread.id]).unwrap();
    PageSources::save(
        store,
        &WrittenPage {
            path: "Threads/Move.md".into(),
            title: "Move".into(),
            content: format!("---\nowned-by: personal-assistant\n---\n# Move {TOKEN}\n"),
            source_hash: Some("abc".into()),
            sources: vec![mine.id],
            from_sources_only: false,
            pending_edit: None,
        },
    )
    .unwrap();

    let approval_id = ApprovalId::mint();
    ApprovalStore::save(
        store,
        &PendingApproval {
            id: approval_id,
            group: approval_id,
            session_id: session.clone(),
            connector: "gmail".into(),
            tool: "search_messages".into(),
            kind: ToolKind::Lookup,
            offered: vec![ApprovalChoice::Once, ApprovalChoice::Deny],
            call: exchange.call.clone(),
            arguments_hash: "hash".into(),
            diff: None,
            answers: vec![question.id],
            reply_id: reply.id,
            exchanges: vec![exchange.clone()],
            requested_at: at("2026-09-25T06:00:01Z"),
            status: ApprovalStatus::Pending,
            choice: None,
            reason: None,
            result: None,
            resumed: false,
            progress: None,
        },
    )
    .unwrap();
    DisclosureStore::save(
        store,
        &Disclosure {
            id: DisclosureId::mint(),
            session_id: Some(session.clone()),
            reply_id: Some(reply.id),
            connector: "gmail".into(),
            tool: "search_messages".into(),
            arguments: exchange.call.arguments.clone(),
            destination: None,
            approval_id: ApprovalId::mint(),
            choice: ApprovalChoice::Once,
            disclosed_at: at("2026-09-25T06:00:02Z"),
        },
    )
    .unwrap();
    BlockedCallLog::record(
        store,
        &BlockedCall::tool(
            &session,
            "web_fetch",
            &format!("{{\"url\":\"{TOKEN}\"}}"),
            at("2026-09-25T06:03:00Z"),
        ),
    )
    .unwrap();

    MailAssistStore::save(
        store,
        &MailAssistEntry {
            mail_id: "m1".into(),
            thread_id: "t1".into(),
            kind: MailAssistKind::Summary,
            body: format!("Anouk writes about {TOKEN}."),
            model: Some("test-model".into()),
            origin: Some(MailAssistOrigin::Prefetch),
            created_at: at("2026-09-25T06:04:00Z"),
            updated_at: at("2026-09-25T06:04:00Z"),
        },
    )
    .unwrap();
    store.record_run("prefetch", at("2026-09-25T06:04:00Z")).unwrap();
    store
        .note_failure(
            "m1",
            MailAssistKind::Verdict,
            MailFailureCause::Model,
            true,
            at("2026-09-25T06:04:00Z"),
        )
        .unwrap();
    store
        .log_run(&MailAssistRun {
            task: "prefetch".into(),
            started_at: at("2026-09-25T06:03:00Z"),
            ended_at: at("2026-09-25T06:04:00Z"),
            outcome: MailRunOutcome::Done,
            handled: 1,
            skipped: 0,
            deleted: 0,
            blanked: 0,
        })
        .unwrap();
    let inbox_run =
        MailInboxRunStore::start(store, InboxRunOrigin::User, at("2026-09-25T06:03:00Z"), false).unwrap();
    MailInboxRunStore::add_mail(
        store,
        &InboxRunMail {
            mail_id: "m1".into(),
            run_id: inbox_run,
            thread_id: "t1".into(),
            position: 1,
            state: InboxRowState::Proposed,
            closed_as: None,
            closed_at: None,
            waiting_for: false,
        },
    )
    .unwrap();
    MailInboxRunStore::add_act(
        store,
        &pa_domain::mail::AppliedAct {
            mail_id: "m1".into(),
            act: pa_domain::mail::ProposedAct::Task,
            task_id: pa_domain::model::TaskId::mint(),
            applied_at: at("2026-09-25T06:03:30Z"),
        },
    )
    .unwrap();
    MailInboxRunStore::add_draft(
        store,
        &pa_domain::mail::AppliedDraft {
            mail_id: "m1".into(),
            body: format!("Dear Anouk, {TOKEN}"),
            created: true,
            applied_at: at("2026-09-25T06:03:40Z"),
        },
    )
    .unwrap();
    MailInboxRunStore::add_inform(
        store,
        &pa_domain::mail::AppliedInform {
            mail_id: "m1".into(),
            note: "Projects/Viewing plan.md".into(),
            written: "\n\nSummary of a mail.\n".into(),
            created: false,
            applied_at: at("2026-09-25T06:03:40Z"),
        },
    )
    .unwrap();
    MailInboxRunStore::end(
        store,
        inbox_run,
        MailRunOutcome::Done,
        Some(&format!("Anouk writes about {TOKEN}.")),
        at("2026-09-25T06:04:00Z"),
    )
    .unwrap();
    let round = Round {
        id: RoundId::mint(),
        started_at: at("2026-09-25T06:05:00Z"),
        ended_at: at("2026-09-25T06:06:00Z"),
        outcome: RoundOutcome::Briefed,
        notes: 1,
        tasks: 0,
        events: 0,
        mails: 1,
        model: None,
    };
    RoundStore::record(store, &round, 10).unwrap();
    store.set_watermark("vault", at("2026-09-25T06:05:00Z")).unwrap();
    store
        .save_brief(
            &RoundBrief {
                round_id: round.id,
                written_at: at("2026-09-25T06:06:00Z"),
                text: format!("The move to {TOKEN} is Friday."),
                fingerprint: "f".into(),
                from_mail: true,
                model: None,
            },
            10,
        )
        .unwrap();
    let task = ScheduledTask {
        name: Some(format!("Move {TOKEN}")),
        prompt: format!("Remind me of the move to {TOKEN}"),
        enabled: true,
        ..ScheduledTask::off_the_list(at("2026-09-25T06:00:00Z"))
    };
    store.save_task(&task).unwrap();
    store
        .record_task_run(
            &TaskRun {
                id: RoundId::mint(),
                task_id: task.id,
                started_at: at("2026-09-25T06:07:00Z"),
                ended_at: at("2026-09-25T06:08:00Z"),
                outcome: RoundOutcome::Briefed,
                failure: None,
                session_id: Some(SessionId(TOKEN.into())),
                model: None,
            },
            10,
        )
        .unwrap();
    let source = MatterSource {
        kind: ItemKind::Mail,
        key: format!("mail:{TOKEN}"),
        label: TOKEN.into(),
        target: None,
    };
    store
        .save_seen(&SeenItem {
            key: source.key.clone(),
            content: TOKEN.into(),
            since: at("2026-09-25T06:05:00Z"),
            asked: Some(TOKEN.into()),
            muted: false,
        })
        .unwrap();
    store
        .save_matter(
            &Matter {
                id: MatterId::mint(),
                title: format!("Move to {TOKEN}?"),
                context: TOKEN.into(),
                sources: vec![source],
                waiting_for: Some(TOKEN.into()),
                options: Vec::new(),
                recommended: None,
                reason: TOKEN.into(),
                due: None,
                ends: None,
                state: MatterState::Answered,
                opened_at: at("2026-09-25T06:05:00Z"),
                closed_at: Some(at("2026-09-25T06:06:00Z")),
                answer: Some(MatterAnswer { option: None, text: Some(TOKEN.into()) }),
                outcome: Some(TOKEN.into()),
            },
            10,
        )
        .unwrap();
    store
        .record_sweep(&MatterSweep {
            at: at("2026-09-25T06:05:00Z"),
            outcome: SweepOutcome::Raised,
            read: 1,
            raised: 1,
        })
        .unwrap();
    let project = Project {
        id: ProjectId::mint(),
        title: format!("Move {TOKEN}"),
        description: TOKEN.into(),
        archived: false,
        link: None,
    };
    store.add_project(&project).unwrap();
    store
        .add_project(&Project {
            id: ProjectId::mint(),
            title: format!("Old {TOKEN}"),
            description: TOKEN.into(),
            archived: true,
            link: None,
        })
        .unwrap();
    let task = Task {
        id: TaskId::mint(),
        project: Some(project.id),
        title: format!("Pack {TOKEN}"),
        description: TOKEN.into(),
        done: false,
        due: Some(chrono::NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()),
        link: None,
        repeats: None,
        unsent: None,
    };
    store.add_task(&task).unwrap();
    store
        .add_subtask(&Subtask {
            id: SubtaskId::mint(),
            task: task.id,
            title: format!("Tape {TOKEN}"),
            description: TOKEN.into(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
            below: Vec::new(),
        })
        .unwrap();
    // Linked rows: the link and the rule text are Personal Data too.
    store.save_sync_point("acme", TOKEN).unwrap();
    // A Linked Calendar is setup; its Events and its point are Personal Data (ADR 0077).
    let calendar = &store
        .put_linked_calendars(
            "ics",
            &[RemoteCalendar { id: "work".into(), name: "Work".into(), colour: None, writable: false }],
        )
        .unwrap()[0];
    let start = at("2026-11-19T09:00:00Z");
    store
        .apply_event_changes(
            &calendar.id,
            EventWindow { from: at("2026-01-01T00:00:00Z"), until: at("2027-01-01T00:00:00Z") },
            &EventChanges {
                events: vec![RemoteEvent {
                    id: format!("uid-{TOKEN}"),
                    title: format!("Meeting {TOKEN}"),
                    start,
                    end: start,
                    all_day: false,
                    location: None,
                    notes: String::new(),
                    series: None,
                    original_start: None,
                    version: None,
                    attendees: vec![TOKEN.into()],
                }],
                removed: Vec::new(),
                point: Some(TOKEN.into()),
                everything: true,
            },
        )
        .unwrap();
    store
        .put_connector_project(
            "acme",
            &RemoteProject { id: TOKEN.into(), name: format!("Shop {TOKEN}"), archived: false },
        )
        .unwrap();
    let linked = store
        .put_linked_project(
            "acme",
            "Acme",
            &RemoteProject { id: TOKEN.into(), name: format!("Shop {TOKEN}"), archived: false },
        )
        .unwrap();
    let remote = RemoteTask {
        id: TOKEN.into(),
        project_id: TOKEN.into(),
        parent: None,
        title: format!("Milk {TOKEN}"),
        description: TOKEN.into(),
        done: false,
        due: None,
        repeats: Some(format!("every {TOKEN}")),
    };
    let linked_task = store.put_linked_task("acme", linked, &remote).unwrap();
    let sub = RemoteTask { id: format!("sub-{TOKEN}"), parent: Some(TOKEN.into()), ..remote };
    store.put_linked_subtask("acme", linked_task, &sub).unwrap();
    // The values both sides last agreed on, and the user's values a merge replaced, hold Personal Data too.
    let agreed = Fields { title: format!("Agreed {TOKEN}"), description: TOKEN.into(), due: None };
    let replaced =
        Replaced { title: Some(format!("Mine {TOKEN}")), description: Some(TOKEN.into()), due: Some(None) };
    store.save_agreed("acme", TOKEN, &agreed, &replaced).unwrap();
    store.save_agreed("acme", &format!("sub-{TOKEN}"), &agreed, &replaced).unwrap();
    store
        .save_extension_settings(
            "acme",
            &ExtensionSettings {
                connected_at: Some(at("2026-11-19T08:00:00Z")),
                consent: Some(CONSENT),
                kept: Kept::Some(vec!["p1".into()]),
                interval_minutes: 15,
            },
        )
        .unwrap();
    // The Extension's storage is setup and stays.
    store.set("acme", "token", "stored-secret-value").unwrap();
    // A change waiting to be sent, and the Disclosure of an earlier send, which belongs to no Session (ADR 0049).
    store
        .add_change(&PendingChange {
            connector: "acme".into(),
            external_id: format!("t-{TOKEN}"),
            change: Change::Done(true),
            key: format!("key-{TOKEN}"),
            author: Author::User,
            made_at: at("2026-11-19T08:00:00Z"),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
        .unwrap();
    store
        .add_change(&PendingChange {
            connector: "acme".into(),
            external_id: format!("t-{TOKEN}"),
            change: Change::Edit,
            key: format!("edit-{TOKEN}"),
            author: Author::User,
            made_at: at("2026-11-19T08:00:00Z"),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
        .unwrap();
    // A create waiting for a Task with no link, a delete that is hiding a Linked Task, and the notice of an earlier delete.
    for (kind, id) in [(Change::Create, format!("local-{TOKEN}")), (Change::Delete, TOKEN.to_string())] {
        store
            .add_change(&PendingChange {
                connector: "acme".into(),
                external_id: id,
                change: kind,
                key: format!("{kind:?}-{TOKEN}"),
                author: Author::User,
                made_at: at("2026-11-19T08:00:00Z"),
                attempts: 0,
                tried: None,
                tried_edit: Replaced::default(),
            })
            .unwrap();
    }
    store.set_notice("acme", &format!("sub-{TOKEN}"), Some(pa_domain::tasks::Notice::DeleteFailed)).unwrap();
    DisclosureStore::save(
        store,
        &Disclosure {
            id: DisclosureId::mint(),
            session_id: None,
            reply_id: None,
            connector: "acme".into(),
            tool: "item_close".into(),
            arguments: format!("{{\"id\":\"t-{TOKEN}\",\"title\":\"Milk {TOKEN}\"}}"),
            destination: None,
            approval_id: CONSENT.id,
            choice: ApprovalChoice::Always,
            disclosed_at: at("2026-11-19T08:00:01Z"),
        },
    )
    .unwrap();
    store
        .save_delegation(&Delegation {
            id: DelegationId::mint(),
            session_id: Some(session.clone()),
            source: Some(TOKEN.into()),
            agent: Some(Agent::Pi),
            folder: Some(format!("/code/{TOKEN}")),
            brief: format!("Add {TOKEN}"),
            state: DelegationState::Finished,
            branch: Some("assistant/1".into()),
            changes: None,
            result: Some(format!("Added {TOKEN}")),
            created_at: at("2026-11-19T08:00:01Z"),
            started_at: None,
            ended_at: None,
        })
        .unwrap();
    session
}

#[test]
fn every_table_of_personal_data_is_emptied_and_leaves_no_trace_in_the_file_while_the_settings_stay() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let store = SqliteStore::open(&path).unwrap();
    let session = fill(&store);
    store.grant(&grant(Some(session), "modify_labels")).unwrap();
    let always = store.grant(&grant(None, "search_messages")).unwrap();
    store.set_assistant_name("Juno").unwrap();
    store.save_vault(&VaultChoice::new("~/Notes", Some("Assistant"))).unwrap();
    store.replace_overrides(&[("recall.limit".into(), "12".into())]).unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        let tables: Vec<String> = raw
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'facts_fts%' AND name NOT LIKE 'sqlite_%'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for table in tables.iter().filter(|t| !KEPT.contains(&t.as_str())) {
            assert!(count(&raw, table) > 0, "the test fills {table}, so a new table is not forgotten");
        }
    }

    let erased = store.erase_personal_data().unwrap();

    assert_eq!(
        erased,
        ErasedData { sessions: 1, messages: 2, facts: 2, relations: 1, disclosures: 2, attachments: 1 }
    );
    let raw = Connection::open(&path).unwrap();
    let tables: Vec<String> = raw
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'facts_fts_%' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for table in tables.iter().filter(|t| !KEPT.contains(&t.as_str())) {
        assert_eq!(count(&raw, table), 0, "{table} is emptied");
    }
    assert_eq!(store.standing_always().unwrap(), [always]);
    assert_eq!(count(&raw, "standing_approvals"), 1);
    assert_eq!(store.assistant_name().unwrap().as_deref(), Some("Juno"));
    assert_eq!(store.saved_vault().unwrap().unwrap().path, "~/Notes");
    assert_eq!(store.overrides().unwrap(), [("recall.limit".to_string(), "12".to_string())]);
    assert_eq!(
        store.extension_settings("acme").unwrap(),
        ExtensionSettings {
            connected_at: Some(at("2026-11-19T08:00:00Z")),
            consent: Some(CONSENT),
            kept: Kept::Some(vec!["p1".into()]),
            interval_minutes: 15
        }
    );
    assert_eq!(store.get("acme", "token").unwrap().as_deref(), Some("stored-secret-value"));
    let calendars: Vec<String> = store.calendars().unwrap().into_iter().map(|c| c.name).collect();
    assert_eq!(calendars, ["Personal", "Work"]);
    assert!(store.event_point(&store.calendars().unwrap()[1].id).unwrap().is_none());
    assert!(ThreadStore::all(&store).unwrap().is_empty());
    assert!(BlockedCallLog::all(&store).unwrap().is_empty());

    drop(raw);
    drop(store);
    let file = std::fs::read(&path).unwrap();
    assert!(!contains(&file, TOKEN.as_bytes()), "the token is left in the file");
    let embedding: Vec<u8> = [123.456f32, -654.321, 42.4242].iter().flat_map(|v| v.to_le_bytes()).collect();
    assert!(!contains(&file, &embedding));
}

#[test]
fn the_store_takes_new_personal_data_after_it() {
    let dir = TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("assistant.db")).unwrap();
    fill(&store);
    store.erase_personal_data().unwrap();

    fill(&store);

    assert_eq!(SessionRepository::all(&store).unwrap().len(), 1);
    assert_eq!(RelationStore::all(&store).unwrap().len(), 1);
}

#[test]
fn the_copies_of_a_test_drive_go_too() {
    let dir = TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("pa.db")).unwrap();
    let copies = dir.path().join("test-drive");
    std::fs::create_dir(&copies).unwrap();
    for name in ["before.db", "before.db-journal", "left.db", "migrations"] {
        std::fs::write(copies.join(name), "x").unwrap();
    }
    store.erase_personal_data().unwrap();
    let left: Vec<_> = std::fs::read_dir(&copies).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["migrations"]);
}
