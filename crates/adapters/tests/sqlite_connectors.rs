//! The SQLite stores of Approvals, Disclosures, Blocked Calls, Connector exchanges, Notebook pages, the Braindump flag
//! and the saved Vault, against a real database file.

use chrono::{DateTime, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{
    ApprovalStore, BlockedCallLog, DisclosureStore, FactStore, PageSources, PendingEdit, SessionRepository,
    VaultSettingStore, WrittenPage,
};
use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, Disclosure, Link, LinkKind, PendingApproval, StandingApproval, ToolCall,
    ToolExchange, ToolKind,
};
use pa_domain::egress::{BlockedCall, BlockedKind};
use pa_domain::model::{
    ApprovalId, AssistantMessage, DisclosureId, Fact, FactId, Message, MessageId, Mode, Provenance, Session,
    SessionId, Subject, UserMessage,
};
use pa_domain::vault::VaultChoice;
use tempfile::TempDir;

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

struct Db {
    _dir: TempDir,
    path: std::path::PathBuf,
    store: SqliteStore,
}

fn db() -> Db {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let store = SqliteStore::open(&path).unwrap();
    Db { _dir: dir, path, store }
}

fn session(db: &Db) -> SessionId {
    db.store.open(&Session::new(SessionId::mint(), at("2026-09-25T06:00:00Z"), None)).unwrap()
}

fn exchange(name: &str, arguments: &str, result: &str) -> ToolExchange {
    ToolExchange {
        call: ToolCall { id: "call_1".into(), name: name.into(), arguments: arguments.into() },
        result: result.into(),
        connector_content: true,
        links: vec![Link { kind: LinkKind::Mail, id: "m1".into(), title: "Invoice".into() }],
    }
}

fn request(session_id: &SessionId, tool: &str, arguments: &str) -> PendingApproval {
    let id = ApprovalId::mint();
    PendingApproval {
        id,
        group: id,
        session_id: session_id.clone(),
        connector: "stub".into(),
        tool: tool.into(),
        kind: ToolKind::Lookup,
        offered: vec![ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Deny],
        call: ToolCall { id: "call_9".into(), name: format!("stub_{tool}"), arguments: arguments.into() },
        arguments_hash: "hash".into(),
        diff: None,
        editable: false,
        edited: false,
        answers: vec![MessageId::mint()],
        reply_id: MessageId::mint(),
        exchanges: vec![exchange("stub_search", r#"{"query":"one"}"#, "mail one")],
        requested_at: at("2026-09-25T06:00:01.123456Z"),
        status: ApprovalStatus::Pending,
        choice: None,
        reason: None,
        result: None,
        resumed: false,
        progress: None,
    }
}

#[test]
fn a_request_round_trips_and_only_the_first_answer_counts() {
    let db = db();
    let id = session(&db);
    let pending = request(&id, "search", r#"{"query":"visa"}"#);
    ApprovalStore::save(&db.store, &pending).unwrap();

    assert_eq!(ApprovalStore::find(&db.store, pending.id).unwrap(), Some(pending.clone()));
    assert_eq!(db.store.pending().unwrap(), std::slice::from_ref(&pending));
    assert!(
        db.store.answer(pending.id, ApprovalChoice::Deny, Some("no"), at("2026-09-25T07:00:00Z")).unwrap()
    );
    assert!(!db.store.answer(pending.id, ApprovalChoice::Once, None, at("2026-09-25T07:00:00Z")).unwrap());

    let answered = ApprovalStore::find(&db.store, pending.id).unwrap().unwrap();
    assert_eq!(
        (answered.status, answered.choice, answered.reason.as_deref()),
        (ApprovalStatus::Denied, Some(ApprovalChoice::Deny), Some("no"))
    );
    assert!(db.store.pending().unwrap().is_empty());
    assert_eq!(db.store.answered_not_resumed().unwrap().len(), 1);
    db.store.mark_resumed(pending.id).unwrap();
    let resumed = ApprovalStore::find(&db.store, pending.id).unwrap().unwrap();
    assert!(resumed.resumed && resumed.exchanges.is_empty());
    assert!(db.store.answered_not_resumed().unwrap().is_empty());
}

#[test]
fn erase_content_blanks_the_call_wherever_a_request_of_the_session_holds_it() {
    let db = db();
    let id = session(&db);
    let own = request(&id, "search", r#"{"query":"one"}"#);
    let other = request(&id, "label", r#"{"mail":"9"}"#);
    ApprovalStore::save(&db.store, &own).unwrap();
    ApprovalStore::save(&db.store, &other).unwrap();
    db.store.record_result(own.id, "mail one").unwrap();

    db.store.erase_content(&id, "stub", "search", r#"{"query":"one"}"#).unwrap();

    let own = ApprovalStore::find(&db.store, own.id).unwrap().unwrap();
    assert_eq!(own.result, None);
    let other = ApprovalStore::find(&db.store, other.id).unwrap().unwrap();
    assert_eq!(other.exchanges[0].result, "");
    assert_eq!(other.exchanges[0].call.arguments, "{}");
    assert!(!other.exchanges[0].connector_content);
    assert_eq!(other.exchanges[0].links, []);
    assert_eq!(other.call.arguments, r#"{"mail":"9"}"#);
}

#[test]
fn the_diff_of_a_request_round_trips_and_is_erased_with_its_arguments() {
    let db = db();
    let id = session(&db);
    let pending = PendingApproval {
        diff: Some("Changes a.md\n@@ line 1 @@\n-old\n+new".into()),
        ..request(&id, "edit", r#"{"path":"a.md"}"#)
    };
    ApprovalStore::save(&db.store, &pending).unwrap();
    assert_eq!(ApprovalStore::find(&db.store, pending.id).unwrap(), Some(pending.clone()));

    db.store.answer(pending.id, ApprovalChoice::Once, None, at("2026-09-25T07:00:00Z")).unwrap();
    db.store.mark_resumed(pending.id).unwrap();
    db.store.erase_content(&id, "stub", "edit", r#"{"path":"a.md"}"#).unwrap();

    let erased = ApprovalStore::find(&db.store, pending.id).unwrap().unwrap();
    assert_eq!((erased.call.arguments.as_str(), erased.diff), ("{}", None));
}

#[test]
fn the_requests_of_a_group_are_read_in_the_order_stored_and_one_alone_is_its_own_group() {
    let db = db();
    let id = session(&db);
    let first = request(&id, "label", r#"{"n":1}"#);
    let second = PendingApproval { group: first.id, ..request(&id, "label", r#"{"n":2}"#) };
    let alone = request(&id, "search", "{}");
    for approval in [&first, &alone, &second] {
        ApprovalStore::save(&db.store, approval).unwrap();
    }

    let group: Vec<ApprovalId> = db.store.of_group(first.id).unwrap().iter().map(|a| a.id).collect();
    assert_eq!(group, [first.id, second.id]);
    assert_eq!(db.store.of_group(alone.id).unwrap(), [alone]);
}

#[test]
fn an_editable_request_round_trips_and_a_revise_replaces_its_arguments_only_while_it_is_pending() {
    let db = db();
    let id = session(&db);
    let pending = PendingApproval { editable: true, ..request(&id, "plan", r#"{"tracks":["drums"]}"#) };
    ApprovalStore::save(&db.store, &pending).unwrap();
    assert_eq!(ApprovalStore::find(&db.store, pending.id).unwrap(), Some(pending.clone()));

    assert!(db.store.revise(pending.id, r#"{"tracks":["bass"]}"#, "hash2", Some("+ Bass")).unwrap());
    let revised = ApprovalStore::find(&db.store, pending.id).unwrap().unwrap();
    assert_eq!(
        revised,
        PendingApproval {
            call: ToolCall { arguments: r#"{"tracks":["bass"]}"#.into(), ..pending.call.clone() },
            arguments_hash: "hash2".into(),
            diff: Some("+ Bass".into()),
            edited: true,
            ..pending.clone()
        }
    );

    db.store.answer(pending.id, ApprovalChoice::Once, None, at("2026-09-25T07:00:00Z")).unwrap();
    assert!(
        !db.store.revise(pending.id, "{}", "hash3", None).unwrap(),
        "an answered request stays as allowed"
    );
    assert_eq!(ApprovalStore::find(&db.store, pending.id).unwrap().unwrap().arguments_hash, "hash2");
}

#[test]
fn standing_approvals_are_unique_by_scope_and_a_session_approval_ends_with_its_session() {
    let db = db();
    let id = session(&db);
    let grant = |session_id: Option<SessionId>| StandingApproval {
        id: ApprovalId::mint(),
        connector: "stub".into(),
        tool: "search".into(),
        session_id,
        origin: pa_domain::connector::ApprovalOrigin::Model,
        granted_at: at("2026-09-25T06:00:00Z"),
    };
    let first = db.store.grant(&grant(Some(id.clone()))).unwrap();
    assert_eq!(db.store.grant(&grant(Some(id.clone()))).unwrap(), first);
    assert_eq!(db.store.standing("stub", "search", &id).unwrap(), Some(first));
    assert!(db.store.standing_always().unwrap().is_empty());

    db.store.end_connector_approvals("another").unwrap();
    assert!(db.store.standing("stub", "search", &id).unwrap().is_some());
    db.store.end_connector_approvals("stub").unwrap();
    assert!(db.store.standing("stub", "search", &id).unwrap().is_none());
    db.store.grant(&grant(Some(id.clone()))).unwrap();
    db.store.end_session_approvals(&id).unwrap();
    assert_eq!(db.store.standing("stub", "search", &id).unwrap(), None);

    let always = db.store.grant(&grant(None)).unwrap();
    assert_eq!(db.store.standing("stub", "search", &id).unwrap(), Some(always.clone()));
    assert_eq!(db.store.standing_always().unwrap(), std::slice::from_ref(&always));
    assert_eq!(db.store.revoke_always(always.id).unwrap(), Some(always.clone()));
    assert_eq!(db.store.revoke_always(always.id).unwrap(), None);
}

/// ADR 0066: an Always given to a button in the Mail tab and one given to the model for the same tool are two grants.
/// The model's lookup reads model grants only, the button's lookup button grants only; both are listed and revoked.
#[test]
fn a_button_always_and_a_model_always_for_one_tool_are_kept_apart_and_both_are_listed_and_revoked() {
    use pa_domain::connector::ApprovalOrigin;
    let db = db();
    let id = session(&db);
    let grant = |origin| StandingApproval {
        id: ApprovalId::mint(),
        connector: "gmail".into(),
        tool: "archive_message".into(),
        session_id: None,
        origin,
        granted_at: at("2026-09-25T06:00:00Z"),
    };

    let button = db.store.grant(&grant(ApprovalOrigin::Button)).unwrap();
    assert_eq!(db.store.standing("gmail", "archive_message", &id).unwrap(), None);
    assert_eq!(db.store.button_always("gmail", "archive_message").unwrap(), Some(button.clone()));
    assert_eq!(db.store.button_always("gmail", "unarchive_message").unwrap(), None);

    let model = db.store.grant(&grant(ApprovalOrigin::Model)).unwrap();
    assert_ne!(model.id, button.id);
    assert_eq!(db.store.standing("gmail", "archive_message", &id).unwrap(), Some(model.clone()));
    assert_eq!(db.store.button_always("gmail", "archive_message").unwrap(), Some(button.clone()));
    assert_eq!(db.store.grant(&grant(ApprovalOrigin::Button)).unwrap(), button);
    assert_eq!(db.store.standing_always().unwrap(), [button.clone(), model.clone()]);

    assert_eq!(db.store.revoke_always(button.id).unwrap(), Some(button));
    assert_eq!(db.store.button_always("gmail", "archive_message").unwrap(), None);
    assert_eq!(db.store.revoke_always(model.id).unwrap(), Some(model));
    assert!(db.store.standing_always().unwrap().is_empty());
}

#[test]
fn disclosures_list_newest_first_name_their_approval_and_can_be_erased() {
    let db = db();
    let id = session(&db);
    let disclosure = |arguments: &str| Disclosure {
        id: DisclosureId::mint(),
        session_id: Some(id.clone()),
        reply_id: Some(MessageId::mint()),
        connector: "stub".into(),
        tool: "search".into(),
        arguments: arguments.into(),
        destination: None,
        approval_id: ApprovalId::mint(),
        choice: ApprovalChoice::Once,
        disclosed_at: at("2026-09-25T06:00:00Z"),
    };
    let first = disclosure("1");
    let second = Disclosure { destination: Some(".trash/2026-11-10 1.md".into()), ..disclosure("2") };
    DisclosureStore::save(&db.store, &first).unwrap();
    DisclosureStore::save(&db.store, &second).unwrap();

    assert_eq!(DisclosureStore::all(&db.store).unwrap(), [second.clone(), first.clone()]);
    assert!(db.store.exists_for(first.approval_id).unwrap());
    assert_eq!(DisclosureStore::delete(&db.store, first.id).unwrap(), Some(first.clone()));
    assert_eq!(DisclosureStore::delete(&db.store, first.id).unwrap(), None);
    assert!(!db.store.exists_for(first.approval_id).unwrap());
}

#[test]
fn a_reply_is_stored_with_its_exchanges_in_order_and_erasing_a_disclosure_blanks_the_one_it_names() {
    let db = db();
    let id = session(&db);
    let reply = AssistantMessage {
        id: MessageId::mint(),
        authored_at: at("2026-09-25T06:01:00Z"),
        text: "Found it.".into(),
        answers: vec![],
        recalled: vec![],
    };
    let first = exchange("stub_search", r#"{"query":"one"}"#, "mail one");
    let second = exchange("stub_search", r#"{"query":"two"}"#, "mail two");
    db.store.append_reply(&id, &reply, &[first.clone(), second.clone()]).unwrap();

    let stored = db.store.exchanges(&id).unwrap();
    let exchanges: Vec<&ToolExchange> = stored[&reply.id].iter().map(|e| &e.exchange).collect();
    assert_eq!(exchanges, [&first, &second]);

    db.store.erase_exchange_content(reply.id, "stub_search", r#"{"query":"one"}"#).unwrap();

    let stored = db.store.exchanges(&id).unwrap();
    let blanked = &stored[&reply.id][0].exchange;
    assert_eq!(
        (blanked.call.arguments.as_str(), blanked.result.as_str(), blanked.connector_content),
        ("{}", "", false)
    );
    assert_eq!(blanked.links, []);
    assert_eq!(stored[&reply.id][1].exchange, second);
    assert_eq!(SessionRepository::find(&db.store, &id).unwrap().unwrap().messages.len(), 1);
}

fn opening(text: &str) -> AssistantMessage {
    AssistantMessage {
        id: MessageId::mint(),
        authored_at: at("2026-09-25T06:00:00Z"),
        text: text.into(),
        answers: vec![],
        recalled: vec![],
    }
}

/// A Session opened with Discuss in chat (ADR 0058) at `opened_at`.
fn discussed(db: &Db, opened_at: &str) -> (SessionId, AssistantMessage) {
    let session = Session::new(SessionId::mint(), at(opened_at), None);
    let opening = opening("I've attached a mail.");
    let mail = exchange("gmail_get_message", r#"{"id":"m1"}"#, "<connector-data>mail</connector-data>");
    db.store.open_with_exchange(&session, &opening, &mail).unwrap();
    (session.id, opening)
}

#[test]
fn a_session_opened_with_an_exchange_holds_the_opening_and_the_exchange_and_no_pending_extraction() {
    let db = db();

    let (id, opening) = discussed(&db, "2026-09-25T06:00:00Z");

    let session = SessionRepository::find(&db.store, &id).unwrap().unwrap();
    assert_eq!(session.messages, [Message::Assistant(opening.clone())]);
    let stored = db.store.exchanges(&id).unwrap();
    assert_eq!(stored[&opening.id][0].exchange.call.arguments, r#"{"id":"m1"}"#);
    assert!(stored[&opening.id][0].exchange.connector_content);
    assert!(db.store.pending_extractions().unwrap().is_empty());
    assert!(db.store.listed().unwrap().is_empty());
}

#[test]
fn only_the_exchanges_of_old_sessions_without_a_user_message_are_blanked() {
    let db = db();
    let (old_unused, old_opening) = discussed(&db, "2026-09-01T06:00:00Z");
    let (old_used, used_opening) = discussed(&db, "2026-09-01T06:00:00Z");
    let message = UserMessage::new(MessageId::mint(), at("2026-09-01T06:01:00Z"), "Draft a reply");
    db.store.append(&old_used, &[Message::User(message)]).unwrap();
    let (fresh, fresh_opening) = discussed(&db, "2026-09-25T06:00:00Z");

    assert_eq!(db.store.blank_unused_exchanges(at("2026-09-20T00:00:00Z")).unwrap(), 1);
    assert_eq!(db.store.blank_unused_exchanges(at("2026-09-20T00:00:00Z")).unwrap(), 0);

    let result = |id: &SessionId, reply: &AssistantMessage| {
        db.store.exchanges(id).unwrap()[&reply.id][0].exchange.clone()
    };
    let blanked = result(&old_unused, &old_opening);
    assert_eq!(
        (blanked.call.arguments.as_str(), blanked.result.as_str(), blanked.connector_content),
        ("{}", "", false)
    );
    assert_eq!(blanked.links, []);
    assert!(result(&old_used, &used_opening).connector_content);
    assert!(result(&fresh, &fresh_opening).connector_content);
}

#[test]
fn the_exchange_of_a_session_a_scheduled_task_posted_in_stays_connector_content_when_blanked() {
    let db = db();
    let (id, opening) = discussed(&db, "2026-09-01T06:00:00Z");
    db.store
        .update(&id, &mut |session| session.title = Some("Tell me what the school wrote".into()))
        .unwrap();

    assert_eq!(db.store.blank_unused_exchanges(at("2026-09-20T00:00:00Z")).unwrap(), 1);

    let blanked = db.store.exchanges(&id).unwrap()[&opening.id][0].exchange.clone();
    assert_eq!((blanked.result.as_str(), blanked.connector_content), ("", true));
}

#[test]
fn a_user_message_keeps_its_mode() {
    let db = db();
    let id = session(&db);
    let message = UserMessage {
        mode: Mode::Braindump.id(),
        ..UserMessage::new(MessageId::mint(), at("2026-09-25T06:00:00Z"), "groceries")
    };
    db.store.append(&id, &[Message::User(message.clone())]).unwrap();

    assert_eq!(SessionRepository::find(&db.store, &id).unwrap().unwrap().messages, [Message::User(message)]);
}

fn saved_fact(db: &Db) -> FactId {
    let fact = Fact {
        id: FactId::mint(),
        statement: "I work at Acme.".into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: at("2026-09-25T06:00:00Z"),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part: None,
        linked_to: None,
    };
    FactStore::save(&db.store, &fact).unwrap();
    fact.id
}

#[test]
fn a_page_round_trips_with_its_sources_and_release_marks_it_to_be_written_from_its_sources_alone() {
    let db = db();
    let (kept, released) = (saved_fact(&db), saved_fact(&db));
    let page = WrittenPage {
        path: "Threads/Work.md".into(),
        title: "Work".into(),
        content: "---\nowned-by: personal-assistant\n---\n# Work\n".into(),
        source_hash: Some("abc".into()),
        sources: vec![kept, released],
        from_sources_only: false,
        pending_edit: Some(PendingEdit { session_id: SessionId("s".into()), message_id: MessageId::mint() }),
    };
    PageSources::save(&db.store, &page).unwrap();

    let mut stored = PageSources::all(&db.store).unwrap();
    stored[0].sources.sort();
    let mut expected = page.clone();
    expected.sources.sort();
    assert_eq!(stored, [expected]);
    assert_eq!(db.store.citing(released).unwrap(), ["Threads/Work.md"]);
    assert!(FactStore::erase(&db.store, released).is_err(), "a page that cites the Fact refuses its Erase");

    assert_eq!(db.store.release(&[released]).unwrap(), ["Threads/Work.md"]);

    let after = PageSources::all(&db.store).unwrap().remove(0);
    assert_eq!((after.source_hash, after.from_sources_only, after.sources), (None, true, vec![kept]));
    FactStore::erase(&db.store, released).unwrap();
    PageSources::delete(&db.store, "Threads/Work.md").unwrap();
    assert!(PageSources::all(&db.store).unwrap().is_empty());
    let _ = &db.path;
}

#[test]
fn a_page_cannot_cite_a_fact_that_does_not_exist() {
    let db = db();
    let page = WrittenPage {
        path: "About you.md".into(),
        title: "About you".into(),
        content: String::new(),
        source_hash: None,
        sources: vec![FactId::mint()],
        from_sources_only: false,
        pending_edit: None,
    };
    assert!(PageSources::save(&db.store, &page).is_err());
}

#[test]
fn blocked_calls_are_kept_across_a_reopen_newest_first_until_the_user_erases_them() {
    let db = db();
    let session = session(&db);
    let tool = BlockedCall::tool(
        &session,
        "web_fetch",
        r#"{"url":"https://x.example"}"#,
        at("2026-09-25T06:01:00Z"),
    );
    let host = BlockedCall::host("https://y.example", at("2026-09-25T06:02:00Z"));
    db.store.record(&tool).unwrap();
    db.store.record(&host).unwrap();

    let reopened = SqliteStore::open(&db.path).unwrap();
    assert_eq!(BlockedCallLog::all(&reopened).unwrap(), [host.clone(), tool]);
    assert_eq!(host.kind, BlockedKind::Host);

    assert_eq!(reopened.erase_all().unwrap(), 2);
    assert!(BlockedCallLog::all(&db.store).unwrap().is_empty());
}

#[test]
fn the_saved_vault_is_one_choice_that_survives_a_reopen_is_replaced_by_the_next_and_can_be_forgotten() {
    let db = db();
    assert_eq!(db.store.saved_vault().unwrap(), None);

    db.store.save_vault(&VaultChoice::new("~/vaults/me", None)).unwrap();
    db.store.save_vault(&VaultChoice::new("~/Notes", Some("Claude"))).unwrap();

    let reopened = SqliteStore::open(&db.path).unwrap();
    let saved = VaultChoice { path: "~/Notes".into(), writable_folder: "Claude".into() };
    assert_eq!(reopened.saved_vault().unwrap(), Some(saved));
    reopened.save_vault(&VaultChoice::new("", None)).unwrap();
    assert!(reopened.saved_vault().unwrap().unwrap().is_off());
    reopened.forget_vault().unwrap();
    assert_eq!(SqliteStore::open(&db.path).unwrap().saved_vault().unwrap(), None);
}
