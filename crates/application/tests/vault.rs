//! ADR 0037: the user's Vault. Its Lookups read on this machine without an Approval or a Disclosure, its write is an
//! Outward Act asked Once, the notes the user changed last lead the current Message, and a Vault saved in the client
//! takes the place of the configured one.

mod support;

use pa_application::port::inbound::{
    Approvals, VaultChange, VaultRefusal, VaultSettings, VaultSource, VaultView,
};
use pa_application::port::outbound::VaultSettingStore;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::{ApprovalChoice, ToolKind};
use pa_domain::vault::VaultChoice;
use support::{App, settings};

const VAULT: &str = "/home/me/vault";

fn fakes() -> Fakes {
    let fakes = Fakes::new();
    fakes.vault.folder(VAULT);
    fakes.vault.put("Journal/2026-09-20.md", "Slept badly before the move.", "2026-09-20T21:00:00Z");
    fakes.vault.put("Projects/House.md", "Offer on the flat in Kerkstraat.", "2026-09-23T09:00:00Z");
    fakes.vault.put("Recipes/Soup.md", "Leek and potato.", "2026-01-02T09:00:00Z");
    fakes
}

fn configured() -> Settings {
    Settings { vault: Some(VaultChoice::new(VAULT, None)), ..settings() }
}

fn app() -> App {
    App::on(fakes(), configured())
}

/// The Vault's tools offered on the last turn; the in-process tools are always on offer besides them.
fn offered(app: &App) -> Vec<String> {
    app.fakes
        .model
        .last_turn()
        .tools
        .into_iter()
        .map(|t| t.name)
        .filter(|n| n.starts_with("vault_"))
        .collect()
}

#[tokio::test]
async fn with_a_vault_the_model_is_offered_its_tools_and_without_one_none() {
    let app = app();
    app.send(None, "hello").await;
    assert_eq!(
        offered(&app),
        [
            "vault_recent",
            "vault_list",
            "vault_search",
            "vault_read",
            "vault_conflicts",
            "vault_write",
            "vault_resolve_conflict"
        ]
    );

    let without = App::on(fakes(), settings());
    without.send(None, "hello").await;
    assert!(offered(&without).is_empty());
}

#[tokio::test]
async fn a_read_needs_no_approval_writes_no_disclosure_and_reaches_the_model_as_marked_data() {
    let app = app();
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.reply(Ok("You made an offer."));

    let id = app.send(None, "what about the house?").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert!(app.approvals.disclosures().await.unwrap().is_empty());
    let told = app.fakes.model.last_told();
    assert!(told.starts_with("Result of vault read."));
    assert!(told.contains("<connector-data>\nOffer on the flat in Kerkstraat.\n</connector-data>"));
    assert_eq!(app.session(&id).await.session.messages[1].text(), "You made an offer.");
}

#[tokio::test]
async fn search_and_recent_list_paths_with_dates_newest_first() {
    let app = app();
    app.fakes.model.call("vault_recent", r#"{"max_results":2}"#);
    app.send(None, "what have I been writing?").await;
    let told = app.fakes.model.last_told();
    let house = told.find("Projects/House.md (2026-09-23)").unwrap();
    let journal = told.find("Journal/2026-09-20.md (2026-09-20)").unwrap();
    assert!(house < journal);
    assert!(!told.contains("Soup"));

    app.fakes.model.call("vault_search", r#"{"query":"MOVE slept"}"#);
    app.send(None, "when did I move?").await;
    let told = app.fakes.model.last_told();
    assert!(told.contains("Journal/2026-09-20.md") && !told.contains("House"));
}

#[tokio::test]
async fn a_path_out_of_the_vault_is_refused_with_the_rule_and_nothing_is_read() {
    let app = app();
    app.fakes.model.call("vault_read", r#"{"path":"../secrets.md"}"#);

    app.send(None, "read it").await;

    assert_eq!(app.fakes.model.last_told(), "The call failed: The path may not use '..'.");
}

#[tokio::test]
async fn a_write_is_an_outward_act_asked_once_and_lands_in_the_writable_folder_after_its_disclosure() {
    let app = app();
    app.fakes.model.call("vault_write", r##"{"path":"Research/Heat pumps","content":"# Heat pumps"}"##);

    app.send(None, "write up what we found").await;

    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!((request.connector.as_str(), request.tool.as_str()), ("vault", "write"));
    assert_eq!(request.kind, ToolKind::OutwardAct);
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md"), None);

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md").as_deref(), Some("# Heat pumps"));
    assert_eq!(app.approvals.disclosures().await.unwrap()[0].connector, "vault");
    assert!(app.fakes.model.last_told().contains("Wrote Assistant/Research/Heat pumps.md"));
}

#[tokio::test]
async fn a_write_over_an_existing_note_is_refused_and_the_model_is_told_why() {
    let app = app();
    app.fakes.vault.put("Assistant/Plan.md", "mine", "2026-09-01T00:00:00Z");
    app.fakes.model.call("vault_write", r#"{"path":"Plan.md","content":"theirs"}"#);
    app.send(None, "write the plan").await;
    let request = app.approvals.pending().await.unwrap().remove(0);

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get("Assistant/Plan.md").as_deref(), Some("mine"));
    assert!(app.fakes.model.last_told().contains("A note with that name exists"));
}

const DAY: &str = "Journal/2026/11 - November/2026-11-19.md";
const CONFLICT_A: &str = "Journal/2026/11 - November/2026-11-19.sync-conflict-20261121-095422-Y5QQ2OF.md";
const CONFLICT_B: &str = "Journal/2026/11 - November/2026-11-19.sync-conflict-20261121-101500-ABCDEFG.md";

fn with_conflicts() -> App {
    let app = app();
    app.fakes.vault.put(DAY, "Ran 5 km.", "2026-11-19T21:00:00Z");
    app.fakes.vault.put(CONFLICT_A, "Ran 5 km. Called mum.", "2026-11-20T08:00:00Z");
    app.fakes.vault.put(CONFLICT_B, "Bought bread.", "2026-11-21T09:00:00Z");
    app
}

fn merge(content: &str) -> String {
    serde_json::json!({ "path": DAY, "content": content }).to_string()
}

#[tokio::test]
async fn a_merge_asks_once_with_the_old_text_and_the_conflict_files_and_archives_them() {
    let app = with_conflicts();
    app.fakes.model.call("vault_resolve_conflict", &merge("Ran 5 km. Called mum. Bought bread."));

    app.send(None, "merge these and clean up the duplicates").await;

    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!((request.connector.as_str(), request.tool.as_str()), ("vault", "resolve_conflict"));
    assert_eq!(request.kind, ToolKind::OutwardAct);
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    let shown: serde_json::Value = serde_json::from_str(&request.call.arguments).unwrap();
    assert_eq!(shown["previous"], "Ran 5 km.");
    assert_eq!(shown["conflicts"], serde_json::json!([CONFLICT_A, CONFLICT_B]));
    assert_eq!(app.fakes.vault.get(DAY).as_deref(), Some("Ran 5 km."));

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get(DAY).as_deref(), Some("Ran 5 km. Called mum. Bought bread."));
    assert_eq!(app.fakes.vault.get(CONFLICT_A), None);
    assert_eq!(app.fakes.vault.get(CONFLICT_B), None);
    assert_eq!(
        app.fakes.vault.get(&format!("Assistant/Sync conflicts/{CONFLICT_A}")).as_deref(),
        Some("Ran 5 km. Called mum.")
    );
    assert_eq!(
        app.fakes.vault.get(&format!("Assistant/Sync conflicts/{CONFLICT_B}")).as_deref(),
        Some("Bought bread.")
    );
    let disclosure = app.approvals.disclosures().await.unwrap().remove(0);
    assert!(disclosure.arguments.contains(r#""previous":"Ran 5 km.""#));
    assert!(app.fakes.model.last_told().contains("Merged into Journal/2026/11 - November/2026-11-19.md"));
}

#[tokio::test]
async fn a_merge_of_a_note_without_conflict_files_is_refused_without_asking() {
    let app = app();
    app.fakes.model.call("vault_resolve_conflict", r#"{"path":"Projects/House.md","content":"gone"}"#);

    app.send(None, "merge it").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert_eq!(app.fakes.model.last_told(), "The call failed: The note has no sync conflict files.");
    assert_eq!(app.fakes.vault.get("Projects/House.md").as_deref(), Some("Offer on the flat in Kerkstraat."));
}

#[tokio::test]
async fn a_merge_out_of_the_vault_is_refused_with_the_rule_without_asking() {
    let app = with_conflicts();
    app.fakes.model.call("vault_resolve_conflict", r#"{"path":"../outside.md","content":"x"}"#);

    app.send(None, "merge it").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert_eq!(app.fakes.model.last_told(), "The call failed: The path may not use '..'.");
}

#[tokio::test]
async fn a_merge_is_refused_when_the_note_changed_after_the_user_was_asked() {
    let app = with_conflicts();
    app.fakes.model.call("vault_resolve_conflict", &merge("merged"));
    app.send(None, "merge these").await;
    let request = app.approvals.pending().await.unwrap().remove(0);
    app.fakes.vault.put(DAY, "Ran 5 km. Added on the phone.", "2026-11-21T10:00:00Z");

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get(DAY).as_deref(), Some("Ran 5 km. Added on the phone."));
    assert!(app.fakes.vault.get(CONFLICT_A).is_some());
    assert!(app.fakes.model.last_told().contains("changed; read them again"));
}

#[tokio::test]
async fn conflicts_lists_the_notes_with_copies_and_skips_the_archive_and_hidden_folders() {
    let app = with_conflicts();
    app.fakes.vault.put("Plan.md", "Plan.", "2026-11-01T00:00:00Z");
    app.fakes.vault.put("Plan.sync-conflict-20261121-095422-Y5QQ2OF.md", "Plan b.", "2026-11-01T00:00:00Z");
    app.fakes.vault.put("Assistant/Sync conflicts/Old.md", "old", "2026-11-01T00:00:00Z");
    app.fakes.vault.put(
        "Assistant/Sync conflicts/Old.sync-conflict-20261121-095422-Y5QQ2OF.md",
        "old b",
        "2026-11-01T00:00:00Z",
    );
    app.fakes.vault.put(".trash/x.md", "x", "2026-11-01T00:00:00Z");
    app.fakes.vault.put(".trash/x.sync-conflict-20261121-095422-Y5QQ2OF.md", "x b", "2026-11-01T00:00:00Z");
    app.fakes.model.call("vault_conflicts", "{}");

    app.send(None, "fix my sync conflicts").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    let told = app.fakes.model.last_told();
    assert!(told.contains(&format!(
        "2 notes have sync conflict copies; showing 2:\n{DAY} (2 copies)\nPlan.md (1 copy)"
    )));
    assert!(!told.contains("Old.md") && !told.contains("x.md"));
}

#[tokio::test]
async fn conflicts_without_any_says_so() {
    let app = app();
    app.fakes.model.call("vault_conflicts", "{}");

    app.send(None, "fix my sync conflicts").await;

    assert!(app.fakes.model.last_told().contains("No note has sync conflict copies."));
}

#[tokio::test]
async fn conflicts_of_a_note_returns_its_text_and_every_copy_in_one_result() {
    let app = with_conflicts();
    app.fakes.model.call("vault_conflicts", &serde_json::json!({ "path": DAY }).to_string());

    app.send(None, "show the conflict").await;

    let told = app.fakes.model.last_told();
    let note = told.find(&format!("Note {DAY}:\nRan 5 km.")).unwrap();
    let a = told.find(&format!("Copy 1 of 2, {CONFLICT_A}:\nRan 5 km. Called mum.")).unwrap();
    let b = told.find(&format!("Copy 2 of 2, {CONFLICT_B}:\nBought bread.")).unwrap();
    assert!(note < a && a < b);
}

#[tokio::test]
async fn conflicts_of_a_note_too_long_to_merge_at_once_is_refused_with_the_reason() {
    let app = with_conflicts();
    app.fakes.vault.put(CONFLICT_A, &"a".repeat(30_000), "2026-11-20T08:00:00Z");
    app.fakes.vault.put(CONFLICT_B, &"b".repeat(30_000), "2026-11-21T09:00:00Z");
    app.fakes.model.call("vault_conflicts", &serde_json::json!({ "path": DAY }).to_string());

    app.send(None, "show the conflict").await;

    assert_eq!(
        app.fakes.model.last_told(),
        "The call failed: The note and its copies are longer than 48 kB together; merge them by hand."
    );
}

#[tokio::test]
async fn fix_my_sync_conflicts_lists_gets_one_note_and_asks_to_resolve_it_in_one_turn() {
    let app = with_conflicts();
    app.fakes.model.call("vault_conflicts", "{}");
    app.fakes.model.call("vault_conflicts", &serde_json::json!({ "path": DAY }).to_string());
    app.fakes.model.call("vault_resolve_conflict", &merge("Ran 5 km. Called mum. Bought bread."));

    app.send(None, "fix my sync conflicts").await;

    let exchanges = app.fakes.model.last_turn().exchanges;
    assert_eq!(exchanges.len(), 2);
    assert!(exchanges[0].result.contains(&format!("{DAY} (2 copies)")));
    assert!(exchanges[1].result.contains("Bought bread."));
    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!(request.tool, "resolve_conflict");

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get(DAY).as_deref(), Some("Ran 5 km. Called mum. Bought bread."));
    assert_eq!(app.fakes.vault.get(CONFLICT_A), None);
}

#[tokio::test]
async fn the_notes_changed_last_lead_the_current_message_after_the_time_line_and_are_not_stored() {
    let app = app();

    let id = app.send(None, "morning").await;

    let current = app.last_input();
    let block = current.split("\n\n").nth(1).unwrap();
    assert!(block.starts_with("Notes the user changed most recently in their vault"));
    let house = block.find("Projects/House.md · Offer on the flat").unwrap();
    let journal = block.find("Journal/2026-09-20.md").unwrap();
    assert!(house < journal);
    let stored: Vec<String> =
        app.session(&id).await.session.user_messages().map(|m| m.text.clone()).collect();
    assert_eq!(stored, ["morning"]);

    let without = App::on(fakes(), settings());
    without.send(None, "morning").await;
    assert!(!without.last_input().contains("<vault>"));
}

#[tokio::test]
async fn a_vault_saved_in_the_client_takes_the_place_of_the_configured_one_until_it_is_forgotten() {
    let fakes = fakes();
    fakes.vault.folder("/home/me/other");
    let app = App::on(fakes, configured());
    let view = |path: Option<&str>, source, available| VaultView {
        path: path.map(String::from),
        writable_folder: "Assistant".into(),
        source,
        available,
    };
    assert_eq!(app.vault.vault().await.unwrap(), view(Some(VAULT), VaultSource::Configuration, true));

    let changed = app.vault.choose("/home/me/other", None).await.unwrap();
    assert_eq!(changed, VaultChange::Changed(view(Some("/home/me/other"), VaultSource::Saved, true)));
    assert_eq!(
        app.fakes.store.saved_vault().unwrap(),
        Some(VaultChoice { path: "/home/me/other".into(), writable_folder: "Assistant".into() })
    );
    let restarted = app.restarted();
    assert_eq!(restarted.vault.vault().await.unwrap().source, VaultSource::Saved);

    let off = app.vault.choose("", None).await.unwrap();
    assert_eq!(off, VaultChange::Changed(view(None, VaultSource::Saved, false)));
    app.send(None, "hello").await;
    assert!(offered(&app).is_empty());

    let forgotten = app.vault.forget().await.unwrap();
    assert_eq!(forgotten, view(Some(VAULT), VaultSource::Configuration, true));
}

#[tokio::test]
async fn a_folder_that_does_not_exist_or_a_writable_folder_outside_the_vault_is_not_saved() {
    let app = app();

    assert_eq!(
        app.vault.choose("/nowhere", None).await.unwrap(),
        VaultChange::Refused(VaultRefusal::NotAFolder)
    );
    assert!(matches!(
        app.vault.choose(VAULT, Some("../out")).await.unwrap(),
        VaultChange::Refused(VaultRefusal::WritableFolder(_))
    ));
    assert_eq!(app.fakes.store.saved_vault().unwrap(), None);
}

#[tokio::test]
async fn a_vault_folder_that_disappears_is_shown_unavailable_and_its_tools_are_withdrawn() {
    let app = app();
    app.fakes.vault.remove_folder(VAULT);

    app.send(None, "hello").await;

    assert!(offered(&app).is_empty());
    assert!(!app.vault.vault().await.unwrap().available);
}

#[tokio::test]
async fn past_the_call_limit_the_tools_stay_on_offer_and_a_further_call_is_told_not_run() {
    let app = app();
    for _ in 0..5 {
        app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    }
    app.fakes.model.reply(Ok("You made an offer."));

    let id = app.send(None, "what about the house?").await;

    assert!(offered(&app).contains(&"vault_read".to_string()));
    assert!(app.fakes.model.last_told().starts_with("That is more calls than one turn allows."));
    assert_eq!(app.session(&id).await.session.messages[1].text(), "You made an offer.");
}

#[tokio::test]
async fn a_model_that_keeps_calling_past_the_limit_gets_no_reply() {
    let app = app();
    for _ in 0..7 {
        app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    }

    let id = app.send(None, "what about the house?").await;

    assert_eq!(app.session(&id).await.session.messages.len(), 1);
    assert_eq!(app.fakes.model.remaining(), 0);
}
