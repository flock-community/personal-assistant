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
    assert_eq!(offered(&app), ["vault_recent", "vault_list", "vault_search", "vault_read", "vault_write"]);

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
