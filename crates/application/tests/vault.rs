//! ADR 0037 and ADR 0064: the user's Vault. Its Lookups read on this machine without an Approval or a Disclosure, its
//! write, edit and trash are Outward Acts asked Once, a change is made only to the note as the model read it, the notes
//! the user changed last lead the current Message, and a Vault saved in the client takes the place of the configured
//! one.

mod support;

use pa_application::port::inbound::{
    Approvals, VaultChange, VaultRefusal, VaultSettings, VaultSource, VaultView,
};
use pa_application::port::outbound::VaultSettingStore;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::PendingApproval;
use pa_domain::connector::{ApprovalChoice, ToolKind};
use pa_domain::matter::{ItemKind, Matter, MatterAnswer, MatterSource, MatterState};
use pa_domain::model::MatterId;
use pa_domain::vault::{VaultChoice, note_version};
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
            "vault_edit",
            "vault_trash"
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
    let version = note_version(b"Offer on the flat in Kerkstraat.");
    assert!(told.contains(&format!(
        "<connector-data>\nOffer on the flat in Kerkstraat.\n\n[Version: {version}]\n</connector-data>"
    )));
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
async fn a_write_is_an_outward_act_asked_once_and_lands_where_the_model_named_after_its_disclosure() {
    let app = app();
    app.fakes
        .model
        .call("vault_write", r##"{"path":"Assistant/Research/Heat pumps","content":"# Heat pumps"}"##);

    app.send(None, "write up what we found").await;

    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!((request.connector.as_str(), request.tool.as_str()), ("vault", "write"));
    assert_eq!(request.kind, ToolKind::OutwardAct);
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md"), None);

    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md").as_deref(), Some("# Heat pumps"));
    let disclosure = app.approvals.disclosures().await.unwrap().remove(0);
    assert_eq!(disclosure.connector, "vault");
    assert_eq!(disclosure.destination.as_deref(), Some("Assistant/Research/Heat pumps.md"));
    assert!(app.fakes.model.last_told().contains("Wrote Assistant/Research/Heat pumps.md"));
}

#[tokio::test]
async fn a_write_creates_a_new_note_in_the_users_own_folders_but_not_in_a_hidden_one() {
    let app = app();
    app.fakes.model.call("vault_write", r#"{"path":"Journal/2026-09-25","content":"A new day."}"#);
    let request = asked(&app, "write today's note").await;
    approve(&app, &request).await;
    assert_eq!(app.fakes.vault.get("Journal/2026-09-25.md").as_deref(), Some("A new day."));

    app.fakes.model.call("vault_write", r#"{"path":".obsidian/x","content":"x"}"#);
    let request = asked(&app, "write it").await;
    approve(&app, &request).await;
    assert!(app.fakes.model.last_told().contains("Hidden files and folders"));
}

#[tokio::test]
async fn a_write_over_an_existing_note_is_refused_and_the_model_is_told_why() {
    let app = app();
    app.fakes.vault.put("Assistant/Plan.md", "mine", "2026-09-01T00:00:00Z");
    app.fakes.model.call("vault_write", r#"{"path":"Assistant/Plan.md","content":"theirs"}"#);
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
    let versioned = |text: &str| {
        format!(
            "{text}
[Version: {}]",
            note_version(text.as_bytes())
        )
    };
    let note = told
        .find(&format!(
            "Note {DAY}:
{}",
            versioned("Ran 5 km.")
        ))
        .unwrap();
    let a = told
        .find(&format!(
            "Copy 1 of 2, {CONFLICT_A}:
{}",
            versioned("Ran 5 km. Called mum.")
        ))
        .unwrap();
    let b = told
        .find(&format!(
            "Copy 2 of 2, {CONFLICT_B}:
{}",
            versioned("Bought bread.")
        ))
        .unwrap();
    assert!(note < a && a < b);
}

#[tokio::test]
async fn conflicts_of_a_note_too_long_to_merge_at_once_is_refused_with_the_reason() {
    let app = with_conflicts();
    app.fakes.vault.put(CONFLICT_A, &"a".repeat(23_990), "2026-11-20T08:00:00Z");
    app.fakes.vault.put(CONFLICT_B, &"b".repeat(23_990), "2026-11-21T09:00:00Z");
    app.fakes.model.call("vault_conflicts", &serde_json::json!({ "path": DAY }).to_string());

    app.send(None, "show the conflict").await;

    assert_eq!(
        app.fakes.model.last_told(),
        "The call failed: The note and its copies are longer than 48 kB together; merge them by hand."
    );
}

#[tokio::test]
async fn fix_my_sync_conflicts_merges_with_an_edit_that_trashes_the_first_copy_then_trashes_the_other() {
    let app = with_conflicts();
    app.fakes.model.call("vault_conflicts", "{}");
    app.fakes.model.call("vault_conflicts", &serde_json::json!({ "path": DAY }).to_string());
    let merge = serde_json::json!({
        "path": DAY,
        "version": version("Ran 5 km."),
        "changes": [{ "old": "Ran 5 km.", "new": "Ran 5 km. Called mum. Bought bread." }],
        "trash": { "path": CONFLICT_A, "version": version("Ran 5 km. Called mum.") },
    });
    app.fakes.model.call("vault_edit", &merge.to_string());
    let further = serde_json::json!({ "path": CONFLICT_B, "version": version("Bought bread.") });
    app.fakes.model.call("vault_trash", &further.to_string());

    app.send(None, "fix my sync conflicts").await;

    let exchanges = app.fakes.model.last_turn().exchanges;
    assert_eq!(exchanges.len(), 2);
    assert!(exchanges[0].result.contains(&format!("{DAY} (2 copies)")));
    assert!(exchanges[1].result.contains(&format!(
        "Bought bread.
[Version: {}]",
        version("Bought bread.")
    )));
    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!(request.tool, "edit");
    assert!(request.diff.as_deref().unwrap().ends_with(&format!(
        "
And moves {CONFLICT_A} to .trash"
    )));
    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(DAY).as_deref(), Some("Ran 5 km. Called mum. Bought bread."));
    assert_eq!(app.fakes.vault.get(CONFLICT_A), None);
    let request = app.approvals.pending().await.unwrap().remove(0);
    assert_eq!(request.tool, "trash");
    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(CONFLICT_B), None);
    assert!(app.fakes.vault.get(".trash/2026-11-19.sync-conflict-20261121-095422-Y5QQ2OF.md").is_some());
    assert!(app.fakes.vault.get(".trash/2026-11-19.sync-conflict-20261121-101500-ABCDEFG.md").is_some());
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
async fn with_the_vault_switched_off_its_tools_and_notes_are_gone_and_the_choice_stays() {
    let off = Settings { vault_enabled: false, ..configured() };
    let app = App::on(fakes(), off);

    app.send(None, "morning").await;

    assert!(offered(&app).is_empty());
    assert!(!app.last_input().contains("<vault>"));
    assert_eq!(app.vault.vault().await.unwrap().path.as_deref(), Some(VAULT));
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

const JOURNAL: &str = "Journal/2026-09-20.md";
const JOURNAL_TEXT: &str = "Slept badly before the move.";
const COPY: &str = "Journal/2026-09-20.sync-conflict-20260921-080000-ABCDEFG.md";

fn version(text: &str) -> String {
    note_version(text.as_bytes())
}

/// Sends a Message on which the model makes the call it was given, and returns the request for an Approval.
async fn asked(app: &App, message: &str) -> PendingApproval {
    app.send(None, message).await;
    app.approvals.pending().await.unwrap().pop().expect("a request for an Approval")
}

async fn approve(app: &App, request: &PendingApproval) {
    app.approvals.answer(request.id, ApprovalChoice::Once, None).await.unwrap();
    app.replies.all_idle().await;
}

fn edit(path: &str, version: &str, old: &str, new: &str) -> String {
    serde_json::json!({ "path": path, "version": version, "changes": [{ "old": old, "new": new }] })
        .to_string()
}

#[tokio::test]
async fn an_edit_is_asked_once_with_the_diff_and_changes_only_the_named_text() {
    let app = app();
    app.fakes.model.call("vault_edit", &edit(JOURNAL, &version(JOURNAL_TEXT), "badly", "well"));

    let request = asked(&app, "fix my journal").await;

    assert_eq!((request.tool.as_str(), request.kind), ("edit", ToolKind::OutwardAct));
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    assert_eq!(
        request.diff.as_deref(),
        Some(
            "Changes Journal/2026-09-20.md\n@@ line 1 @@\n-Slept badly before the move.\n+Slept well before the move."
        )
    );
    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some(JOURNAL_TEXT));

    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some("Slept well before the move."));
    assert!(app.fakes.model.last_told().contains("Changed Journal/2026-09-20.md"));
    let disclosure = app.approvals.disclosures().await.unwrap().remove(0);
    assert_eq!((disclosure.tool.as_str(), disclosure.destination), ("edit", None));
    assert!(
        disclosure.arguments.contains("\"old\":\"badly\"")
            && disclosure.arguments.contains(&version(JOURNAL_TEXT))
    );
}

#[tokio::test]
async fn an_edit_against_a_note_that_changed_before_the_ask_is_not_asked_and_the_model_reads_again() {
    let app = app();
    app.fakes.model.call("vault_edit", &edit(JOURNAL, "0123456789abcdef", "badly", "well"));

    app.send(None, "fix my journal").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert_eq!(
        app.fakes.model.last_told(),
        "The call failed: The note changed since you read it, so nothing was changed. Read it again."
    );
}

#[tokio::test]
async fn an_edit_against_a_note_that_changed_after_the_ask_changes_nothing() {
    let app = app();
    app.fakes.model.call("vault_edit", &edit(JOURNAL, &version(JOURNAL_TEXT), "badly", "well"));
    let request = asked(&app, "fix my journal").await;
    app.fakes.vault.put(JOURNAL, "Slept badly. The user wrote more.", "2026-09-24T07:00:00Z");

    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some("Slept badly. The user wrote more."));
    assert!(app.fakes.model.last_told().contains("The note changed since you read it"));
}

#[tokio::test]
async fn an_old_text_that_is_missing_or_occurs_twice_is_refused_before_the_user_is_asked() {
    let app = app();
    app.fakes.vault.put("Twice.md", "a and a", "2026-09-24T07:00:00Z");
    for (call, told) in [
        (edit(JOURNAL, &version(JOURNAL_TEXT), "soundly", "x"), "does not occur in the note"),
        (edit("Twice.md", &version("a and a"), "a", "b"), "occurs more than once"),
        (edit(".obsidian/app.md", "0123456789abcdef", "a", "b"), "Hidden files and folders"),
        (edit("../out.md", "0123456789abcdef", "a", "b"), "may not use '..'"),
    ] {
        app.fakes.model.call("vault_edit", &call);
        app.send(None, "change it").await;
        assert!(app.approvals.pending().await.unwrap().is_empty(), "{call}");
        assert!(app.fakes.model.last_told().contains(told), "{call}");
    }
}

#[tokio::test]
async fn a_note_cut_on_read_has_no_version_and_cannot_be_changed() {
    let app = app();
    let long = "x".repeat(30_000);
    app.fakes.vault.put("Long.md", &long, "2026-09-24T07:00:00Z");
    app.fakes.model.call("vault_read", r#"{"path":"Long.md"}"#);
    app.send(None, "read it").await;
    let told = app.fakes.model.last_told();
    assert!(
        told.contains("It has no version, so it cannot be changed or trashed.")
            && !told.contains("[Version:")
    );

    app.fakes.model.call("vault_edit", &edit("Long.md", &version(&long), "xx", "y"));
    app.send(None, "change it").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert!(app.fakes.model.last_told().contains("cannot be changed or trashed"));
}

#[tokio::test]
async fn a_trash_moves_the_note_to_the_vault_trash_and_its_disclosure_names_both_paths() {
    let app = app();
    app.fakes.vault.put(".trash/2026-09-20.md", "trashed before", "2026-09-01T00:00:00Z");
    let arguments = serde_json::json!({ "path": JOURNAL, "version": version(JOURNAL_TEXT) }).to_string();
    app.fakes.model.call("vault_trash", &arguments);

    let request = asked(&app, "trash it").await;
    assert_eq!(request.diff.as_deref(), Some("Moves Journal/2026-09-20.md to .trash"));
    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(JOURNAL), None);
    assert_eq!(app.fakes.vault.get(".trash/2026-09-20 1.md").as_deref(), Some(JOURNAL_TEXT));
    assert_eq!(app.fakes.vault.get(".trash/2026-09-20.md").as_deref(), Some("trashed before"));
    assert!(app.fakes.model.last_told().contains("Moved Journal/2026-09-20.md to .trash/2026-09-20 1.md"));
    let disclosure = app.approvals.disclosures().await.unwrap().remove(0);
    assert!(disclosure.arguments.contains(JOURNAL));
    assert_eq!(disclosure.destination.as_deref(), Some(".trash/2026-09-20 1.md"));
}

fn merge(copy_version: &str) -> String {
    serde_json::json!({
        "path": JOURNAL,
        "version": version(JOURNAL_TEXT),
        "changes": [{ "old": "move.", "new": "move.\nWoke at six." }],
        "trash": { "path": COPY, "version": copy_version },
    })
    .to_string()
}

#[tokio::test]
async fn a_merge_is_one_approval_for_the_edit_and_the_trash_of_the_merged_note() {
    let app = app();
    app.fakes.vault.put(COPY, "Woke at six.", "2026-09-21T08:00:00Z");
    app.fakes.model.call("vault_edit", &merge(&version("Woke at six.")));

    let request = asked(&app, "merge the conflict").await;
    let diff = request.diff.clone().unwrap();
    assert!(diff.ends_with(&format!("\nAnd moves {COPY} to .trash")), "{diff}");
    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some("Slept badly before the move.\nWoke at six."));
    assert_eq!(app.fakes.vault.get(COPY), None);
    assert!(app.fakes.vault.get(".trash/2026-09-20.sync-conflict-20260921-080000-ABCDEFG.md").is_some());
    let disclosures = app.approvals.disclosures().await.unwrap();
    assert_eq!(disclosures.len(), 1);
    assert_eq!(
        disclosures[0].destination.as_deref(),
        Some(".trash/2026-09-20.sync-conflict-20260921-080000-ABCDEFG.md")
    );
}

#[tokio::test]
async fn when_the_merged_note_changed_neither_the_edit_nor_the_trash_happens() {
    let app = app();
    app.fakes.vault.put(COPY, "Woke at six.", "2026-09-21T08:00:00Z");
    app.fakes.model.call("vault_edit", &merge(&version("Woke at six.")));
    let request = asked(&app, "merge the conflict").await;
    app.fakes.vault.put(COPY, "Woke at six. And at seven.", "2026-09-21T09:00:00Z");

    approve(&app, &request).await;

    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some(JOURNAL_TEXT));
    assert_eq!(app.fakes.vault.get(COPY).as_deref(), Some("Woke at six. And at seven."));
    assert!(app.fakes.model.last_told().contains("The note changed since you read it"));
}

#[tokio::test]
async fn a_merge_whose_trash_cannot_be_made_is_refused_before_the_user_is_asked_and_changes_nothing() {
    let app = app();
    app.fakes.vault.put(COPY, "Woke at six.", "2026-09-21T08:00:00Z");
    app.fakes.vault.put(".trash", "a file, not a folder", "2026-09-01T00:00:00Z");
    app.fakes.model.call("vault_edit", &merge(&version("Woke at six.")));

    app.send(None, "merge the conflict").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert_eq!(app.fakes.vault.get(JOURNAL).as_deref(), Some(JOURNAL_TEXT));
    assert!(app.fakes.model.last_told().contains("The vault's .trash is not a folder."));
}

#[tokio::test]
async fn a_merge_into_the_note_itself_by_another_spelling_is_refused() {
    let app = app();
    let mut call: serde_json::Value = serde_json::from_str(&merge(&version(JOURNAL_TEXT))).unwrap();
    call["trash"]["path"] = format!("./{JOURNAL}").into();
    app.fakes.model.call("vault_edit", &call.to_string());

    app.send(None, "merge it").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert!(app.fakes.model.last_told().contains("A pair trashes another note than the one it changes."));
}

#[tokio::test]
async fn an_edit_that_changes_nothing_is_refused_before_the_user_is_asked() {
    let app = app();
    app.fakes.model.call("vault_edit", &edit(JOURNAL, &version(JOURNAL_TEXT), "badly", "badly"));

    app.send(None, "fix my journal").await;

    assert!(app.approvals.pending().await.unwrap().is_empty());
    assert!(app.fakes.model.last_told().contains("The edit changes nothing"));
}

#[tokio::test]
async fn an_ampersand_read_escaped_is_changed_and_written_as_the_raw_character() {
    let app = app();
    let text = "Tom & Jerry <3";
    app.fakes.vault.put("Friends.md", text, "2026-09-24T07:00:00Z");
    app.fakes.model.call("vault_read", r#"{"path":"Friends.md"}"#);
    app.send(None, "read it").await;
    assert!(app.fakes.model.last_told().contains("Tom &amp; Jerry &lt;3"));

    app.fakes
        .model
        .call("vault_edit", &edit("Friends.md", &version(text), "Tom &amp; Jerry", "Tom &amp; Anouk"));
    let request = asked(&app, "change it").await;
    approve(&app, &request).await;
    assert_eq!(app.fakes.vault.get("Friends.md").as_deref(), Some("Tom & Anouk <3"));

    app.fakes.model.call("vault_write", r#"{"path":"Pairs","content":"Salt &amp; pepper"}"#);
    let request = asked(&app, "write it").await;
    approve(&app, &request).await;
    assert_eq!(app.fakes.vault.get("Pairs.md").as_deref(), Some("Salt & pepper"));
}

/// A question the user answered, whose title does not say what it is about: the note does.
fn kept_the_offer() -> Matter {
    let at = "2026-09-23T12:00:00Z".parse().unwrap();
    let note = MatterSource {
        kind: ItemKind::Note,
        key: "note:Projects/House.md".into(),
        label: "House".into(),
        target: Some("Projects/House.md".into()),
    };
    Matter {
        id: MatterId::mint(),
        title: "Raise the offer on the flat?".into(),
        context: String::new(),
        sources: vec![note],
        waiting_for: None,
        options: Vec::new(),
        recommended: None,
        reason: String::new(),
        due: None,
        ends: None,
        state: MatterState::Answered,
        opened_at: at,
        closed_at: Some(at),
        answer: Some(MatterAnswer { option: None, text: Some("Keep it as it is".into()), message: None }),
        outcome: None,
    }
}

#[tokio::test]
async fn a_message_comes_with_the_decisions_that_share_a_word_with_it() {
    let mut on = settings();
    on.chief_of_staff.enabled = true;
    let line = "- 2026-09-23: Raise the offer on the flat? The user chose: Keep it as it is.";
    for (settings, asked, shown) in [
        (on.clone(), "Are the houses still open?", true),
        (on, "Shall I bake bread?", false),
        (settings(), "Are the houses still open?", false),
    ] {
        let app = App::on(fakes(), settings);
        app.fakes.ports().matters.save_matter(&kept_the_offer(), 10).unwrap();

        app.send(None, asked).await;

        let context = format!("{:?}", app.fakes.model.last_turn().context);
        assert_eq!(context.contains(line), shown, "{asked}: {context}");
        assert_eq!(context.contains("<decisions>"), shown);
        let extraction = format!("{:?}", app.fakes.model.last_extraction_prompt());
        assert!(!extraction.contains("Raise the offer"), "a mail's text would become a Fact: {extraction}");
    }
}

/// A decision can hold what a mail says, like what `decisions_search` returns.
#[tokio::test]
async fn a_task_change_asks_first_in_a_turn_that_a_decision_came_with() {
    let mut on = settings();
    on.chief_of_staff.enabled = true;
    on.approvals.auto_mode = false;
    for (asked, asks) in [("Are the houses still open?", true), ("Shall I bake bread?", false)] {
        let app = App::on(fakes(), on.clone());
        app.fakes.ports().matters.save_matter(&kept_the_offer(), 10).unwrap();
        app.fakes.model.call("create_task", r#"{"title":"Call the bank"}"#);

        app.send(None, asked).await;

        assert_eq!(app.approvals.pending().await.unwrap().len(), usize::from(asks), "{asked}");
    }
}

#[tokio::test]
async fn a_note_comes_with_what_the_user_decided_about_it_while_the_chief_of_staff_is_on() {
    let mut on = configured();
    on.chief_of_staff.enabled = true;
    for (settings, shown) in [(on, true), (configured(), false)] {
        let app = App::on(fakes(), settings);
        app.fakes.ports().matters.save_matter(&kept_the_offer(), 10).unwrap();
        app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
        app.fakes.model.reply(Ok("You keep the offer."));

        app.send(None, "what did I choose for the flat?").await;

        let line = "[The user decided on 2026-09-23: Raise the offer on the flat? Keep it as it is]";
        let turn = app.fakes.model.last_turn();
        assert_eq!(turn.exchanges[0].result.contains(line), shown, "{}", turn.exchanges[0].result);
    }
}
