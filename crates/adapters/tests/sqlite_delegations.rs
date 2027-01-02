//! The SQLite store of Delegations (ADR 0103), against a real database file.

use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{DelegationStore, SessionRepository};
use pa_domain::delegation::{Agent, Delegation, DelegationState, Step, StepKind};
use pa_domain::model::{DelegationId, Session, SessionId};

#[test]
fn a_delegation_round_trips_is_changed_in_place_and_deleted() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let store = SqliteStore::open(&path).unwrap();
    let at = |text: &str| text.parse().unwrap();
    let session = Session::new(SessionId::mint(), at("2026-09-25T06:00:00Z"), None);
    let session_id = store.open(&session).unwrap();
    let draft = Delegation {
        id: DelegationId::mint(),
        session_id: None,
        source: Some("Theme".into()),
        agent: None,
        folder: None,
        brief: "Add a dark theme.".into(),
        state: DelegationState::Draft,
        branch: None,
        changes: None,
        result: None,
        created_at: at("2026-09-25T07:00:00Z"),
        started_at: None,
        ended_at: None,
    };
    let done = Delegation {
        id: DelegationId::mint(),
        session_id: Some(session_id),
        source: None,
        agent: Some(Agent::Claude),
        folder: Some("/code/app".into()),
        state: DelegationState::Finished,
        branch: Some("assistant/1".into()),
        changes: Some("On a branch.".into()),
        result: Some("Done.".into()),
        created_at: at("2026-09-25T08:00:00Z"),
        started_at: Some(at("2026-09-25T08:01:00Z")),
        ended_at: Some(at("2026-09-25T08:02:00Z")),
        ..draft.clone()
    };
    store.save_delegation(&draft).unwrap();
    store.save_delegation(&done).unwrap();
    drop(store);

    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.delegations().unwrap(), [draft.clone(), done.clone()]);
    let changed = Delegation { state: DelegationState::Waiting, agent: Some(Agent::Pi), ..draft.clone() };
    store.save_delegation(&changed).unwrap();
    assert_eq!(store.delegations().unwrap(), [changed, done.clone()]);
    let step = |kind, text: &str| Step { at: at("2026-09-25T08:01:30Z"), kind, text: text.into() };
    let steps = [step(StepKind::Said, "On it."), step(StepKind::Did, "Read a.rs")];
    for step in &steps {
        store.add_step(draft.id, step).unwrap();
    }
    assert_eq!(store.steps(draft.id).unwrap(), steps);
    assert!(store.steps(done.id).unwrap().is_empty());
    store.delete_delegation(draft.id).unwrap();
    assert!(store.steps(draft.id).unwrap().is_empty());
    assert_eq!(store.delegations().unwrap(), [done]);
}
