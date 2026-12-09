//! Erase Everything (ADR 0041): all Personal Data goes, the user's setup stays.

mod support;

use std::time::Duration;

use pa_application::port::inbound::{Approvals, Erase, EverythingErasure, Notebook, Sessions};
use pa_application::port::outbound::{
    ApprovalStore, AssistantNameStore, DisclosureStore, ErasedData, ErasedVaultNotes, HarnessStore,
    RelationStore, SessionRepository, SyncStore, TaskStore, ThreadStore, ThreadSummaryStore,
    VaultSettingStore,
};
use pa_application::settings::Settings;
use pa_application::testing::{Fakes, InMemoryFolder};
use pa_domain::connector::ApprovalChoice;
use pa_domain::connector::Disclosure;
use pa_domain::connector::StandingApproval;
use pa_domain::model::{ApprovalId, DisclosureId};
use pa_domain::vault::VaultChoice;
use support::{App, extraction, says, settings};

fn app() -> App {
    App::on(Fakes::new().with_folder(), settings())
}

impl App {
    fn folder(&self) -> &InMemoryFolder {
        self.fakes.folder.as_ref().unwrap()
    }

    async fn erase_everything(&self) -> EverythingErasure {
        self.erase.erase_everything("ERASE", false).await.unwrap()
    }

    fn sessions_held(&self) -> usize {
        SessionRepository::all(self.fakes.store.as_ref()).unwrap().len()
    }
}

fn standing(tool: &str, session_id: Option<pa_domain::model::SessionId>) -> StandingApproval {
    StandingApproval {
        id: ApprovalId::mint(),
        connector: "gmail".into(),
        tool: tool.into(),
        session_id,
        origin: pa_domain::connector::ApprovalOrigin::Model,
        granted_at: "2026-09-20T08:00:00Z".parse().unwrap(),
    }
}

#[tokio::test]
async fn without_the_typed_confirmation_nothing_is_erased() {
    let app = app();
    app.fakes.model.extraction(Ok(extraction("Family", vec![says(0, "Mary lives in Lisbon.")])));
    app.send(None, "about Mary").await;

    for typed in ["", "erase", "ERASE ", "yes"] {
        assert_eq!(app.erase.erase_everything(typed, false).await.unwrap(), EverythingErasure::NotConfirmed);
    }

    assert_eq!(app.statements(), ["Mary lives in Lisbon."]);
    assert_eq!(app.sessions_held(), 1);
}

#[tokio::test]
async fn everything_the_assistant_holds_goes_and_what_the_user_set_up_stays() {
    let app = app();
    let store = app.fakes.store.as_ref();
    app.fakes
        .model
        .extraction(Ok(extraction("Move", vec![says(0, "We move in March."), says(0, "I bike.")])));
    let session = app.send(None, "we move in march").await;
    app.fakes.model.summary(Ok("The move is in March."));
    app.close(&session).await;
    app.notebook.update().await;
    app.folder().put("my-own-note.md", "Written by the user.");
    let always = store.grant(&standing("search_messages", None)).unwrap();
    store.grant(&standing("modify_labels", Some(session.clone()))).unwrap();
    store.set_assistant_name("Juno").unwrap();
    store.save_vault(&VaultChoice { path: "~/notes".into(), writable_folder: "Assistant".into() }).unwrap();
    store.replace_overrides(&[("recall.limit".into(), "12".into())]).unwrap();
    let thread = ThreadStore::all(store).unwrap()[0].id;
    assert!(ThreadSummaryStore::find(store, thread).unwrap().is_some());
    assert!(app.folder().paths().len() > 1);
    let anna = store.named("Anna").unwrap();
    store.add_address(anna.id, "anna@example.com").unwrap();

    let EverythingErasure::Erased { data, notebook_files, .. } = app.erase_everything().await else {
        panic!("confirmed")
    };

    assert_eq!(
        data,
        ErasedData { sessions: 1, messages: 2, facts: 2, relations: 1, disclosures: 0, attachments: 0 }
    );
    assert!(store.addresses().unwrap().is_empty());
    assert_eq!(notebook_files, app.fakes.model.page_prompts.lock().unwrap().len() + 2);
    assert_eq!(app.sessions_held(), 0);
    assert!(app.statements().is_empty());
    assert!(ThreadStore::all(store).unwrap().is_empty());
    assert!(ThreadSummaryStore::find(store, thread).unwrap().is_none());
    assert!(ThreadSummaryStore::pending(store).unwrap().is_empty());
    assert!(SessionRepository::pending_extractions(store).unwrap().is_empty());
    assert_eq!(app.folder().paths(), ["my-own-note.md"]);
    let audit = app.sessions.audit().await.unwrap();
    assert_eq!(audit.len(), 2, "the index and the user's empty page");
    assert!(audit[0].markdown.contains("## Sessions (0)"));

    assert_eq!(store.standing_always().unwrap(), [always]);
    assert_eq!(store.assistant_name().unwrap().as_deref(), Some("Juno"));
    assert_eq!(store.saved_vault().unwrap().unwrap().path, "~/notes");
    assert_eq!(store.overrides().unwrap(), [("recall.limit".to_string(), "12".to_string())]);
}

#[tokio::test]
async fn the_assistant_starts_again_after_it() {
    let app = app();
    app.fakes.model.extraction(Ok(extraction("Move", vec![says(0, "We move in March.")])));
    app.send(None, "we move in march").await;
    app.erase_everything().await;

    app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Acme.")])));
    app.send(None, "I work at Acme").await;

    assert_eq!(app.statements(), ["I work at Acme."]);
    assert!(!app.last_system().contains("March"));
}

#[tokio::test]
async fn a_thread_summary_being_written_is_waited_for_and_erased_with_the_rest() {
    let app = app();
    app.fakes.model.extraction(Ok(extraction("Move", vec![says(0, "We move in March.")])));
    let session = app.send(None, "we move in march").await;
    app.fakes.model.summaries_take(Duration::from_millis(200));
    app.fakes.model.summary(Ok("The move is in March."));
    let thread = ThreadStore::all(app.fakes.store.as_ref()).unwrap()[0].id;
    app.sessions.close(&session).await.unwrap();
    while app.fakes.model.summary_prompts.lock().unwrap().is_empty() {
        tokio::task::yield_now().await;
    }

    app.erase_everything().await;
    app.consolidation_idle().await;

    assert!(ThreadSummaryStore::find(app.fakes.store.as_ref(), thread).unwrap().is_none());
}

#[tokio::test]
async fn a_notebook_page_being_written_is_waited_for_and_deleted_with_the_rest() {
    let app = app();
    // The Extraction starts the Notebook update in the background; its first page waits.
    let hold = app.fakes.model.hold_next_page();
    app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Acme.")])));
    app.send(None, "I work at Acme").await;
    hold.started.notified().await;

    let erase = app.erase.clone();
    let erasing = tokio::spawn(async move { erase.erase_everything("ERASE", false).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!erasing.is_finished(), "the erase waits for the page");
    hold.released.notify_one();
    erasing.await.unwrap();

    assert!(app.folder().paths().is_empty(), "left: {:?}", app.folder().paths());
    assert!(app.statements().is_empty());
}

#[tokio::test]
async fn a_notebook_file_that_cannot_be_deleted_does_not_keep_the_others_and_a_second_erase_deletes_it() {
    let app = app();
    let page = "---\nowned-by: personal-assistant\n---\n# Move\n";
    app.folder().put("A.md", page);
    app.folder().put("B.md", page);
    app.folder().put("C.md", page);
    app.folder().refuse_delete(Some("B.md"));

    assert!(app.erase.erase_everything("ERASE", false).await.is_err(), "the erase says it did not finish");
    assert_eq!(app.folder().paths(), ["B.md"], "every other file is deleted");

    app.folder().refuse_delete(None);
    let EverythingErasure::Erased { notebook_files, .. } = app.erase_everything().await else {
        panic!("erased")
    };

    assert_eq!(notebook_files, 1);
    assert!(app.folder().paths().is_empty());
}

const VAULT: &str = "/home/me/vault";

/// An app with a Vault in which the assistant wrote `notes`, each approved Once, as paths relative to the Vault.
async fn wrote_in_the_vault(notes: &[(&str, &str)]) -> App {
    let fakes = Fakes::new();
    fakes.vault.folder(VAULT);
    fakes.vault.put("Journal/2026-09-20.md", "Written by the user.", "2026-09-20T21:00:00Z");
    let app = App::on(fakes, Settings { vault: Some(VaultChoice::new(VAULT, None)), ..settings() });
    for (path, content) in notes {
        let arguments = serde_json::json!({ "path": path, "content": content }).to_string();
        app.fakes.model.call("vault_write", &arguments);
        app.send(None, "write it down").await;
        let request = app.approvals.pending().await.unwrap().remove(0);
        app.approvals.answer(request.id, ApprovalChoice::Once, None, None).await.unwrap();
        app.replies.all_idle().await;
    }
    app
}

#[tokio::test]
async fn the_vault_notes_the_assistant_wrote_stay_unless_the_user_asks_for_them_too() {
    let app = wrote_in_the_vault(&[("Assistant/Research/Heat pumps", "# Heat pumps")]).await;

    let EverythingErasure::Erased { vault_notes, .. } = app.erase_everything().await else {
        panic!("confirmed")
    };

    assert_eq!(vault_notes, ErasedVaultNotes::default());
    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md").as_deref(), Some("# Heat pumps"));
}

#[tokio::test]
async fn asked_for_the_vault_notes_too_it_erases_those_the_user_left_as_written_and_keeps_the_changed_ones() {
    let app =
        wrote_in_the_vault(&[("Assistant/Research/Heat pumps", "# Heat pumps"), ("Journal/Plan", "# Plan")])
            .await;
    app.fakes.vault.put("Journal/Plan.md", "# Plan\n\nMy own edit.", "2026-09-25T09:00:00Z");

    let EverythingErasure::Erased { data, vault_notes, .. } =
        app.erase.erase_everything("ERASE", true).await.unwrap()
    else {
        panic!("confirmed")
    };

    assert_eq!(data.disclosures, 2);
    assert_eq!(vault_notes, ErasedVaultNotes { erased: 1, kept: 1 });
    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md"), None);
    assert_eq!(app.fakes.vault.get("Journal/Plan.md").as_deref(), Some("# Plan\n\nMy own edit."));
    assert_eq!(app.fakes.vault.get("Journal/2026-09-20.md").as_deref(), Some("Written by the user."));
}

#[tokio::test]
async fn a_note_written_before_writes_named_the_vault_path_is_found_in_the_writable_folder() {
    let app = wrote_in_the_vault(&[]).await;
    app.fakes.vault.put("Assistant/Old/Plan.md", "# Old", "2026-09-01T00:00:00Z");
    DisclosureStore::save(
        app.fakes.store.as_ref(),
        &Disclosure {
            id: DisclosureId::mint(),
            session_id: None,
            reply_id: None,
            connector: "vault".into(),
            tool: "write".into(),
            arguments: r##"{"content":"# Old","path":"Old/Plan"}"##.into(),
            destination: None,
            approval_id: ApprovalId::mint(),
            choice: ApprovalChoice::Once,
            disclosed_at: "2026-09-01T00:00:00Z".parse().unwrap(),
        },
    )
    .unwrap();

    let EverythingErasure::Erased { vault_notes, .. } =
        app.erase.erase_everything("ERASE", true).await.unwrap()
    else {
        panic!("confirmed")
    };

    assert_eq!(vault_notes, ErasedVaultNotes { erased: 1, kept: 0 });
    assert_eq!(app.fakes.vault.get("Assistant/Old/Plan.md"), None);
}

#[tokio::test]
async fn without_the_typed_confirmation_no_vault_note_is_erased() {
    let app = wrote_in_the_vault(&[("Assistant/Research/Heat pumps", "# Heat pumps")]).await;

    assert_eq!(app.erase.erase_everything("erase", true).await.unwrap(), EverythingErasure::NotConfirmed);

    assert_eq!(app.fakes.vault.get("Assistant/Research/Heat pumps.md").as_deref(), Some("# Heat pumps"));
}

#[tokio::test]
async fn a_sync_under_way_is_waited_for_and_the_next_sync_brings_the_linked_tasks_back() {
    use pa_domain::tasks::{ExtensionSettings, Kept, RemoteProject, RemoteTask, TaskChanges};
    let app = App::on(Fakes::new().with_folder().with_task_extension(), settings());
    let fake = app.fakes.task_extension.clone().unwrap();
    let settings = ExtensionSettings {
        connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
        consent: None,
        kept: Kept::Some(vec!["p1".into()]),
        interval_minutes: 15,
    };
    app.fakes.store.save_extension_settings("acme", &settings).unwrap();
    let everything = || TaskChanges {
        everything: true,
        projects: vec![RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false }],
        tasks: vec![RemoteTask {
            id: "t1".into(),
            project_id: "p1".into(),
            parent: None,
            title: "Buy milk".into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        }],
        next: "token-1".into(),
        ..TaskChanges::default()
    };
    fake.read(everything());
    app.sync.run().await;
    assert_eq!(app.fakes.store.all_tasks().unwrap().len(), 1);
    fake.read(everything());
    let hold = fake.hold_next_read();
    let syncing = app.sync.clone();
    let sync = tokio::spawn(async move { syncing.run().await });
    hold.started.notified().await;

    let erase = app.erase.clone();
    let erasing = tokio::spawn(async move { erase.erase_everything("ERASE", false).await.unwrap() });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!erasing.is_finished(), "the erase waits for the Sync");
    hold.released.notify_one();
    sync.await.unwrap();
    erasing.await.unwrap();

    // The Sync that was under way finished first, and the erase then removed what it wrote.
    assert!(app.fakes.store.all_tasks().unwrap().is_empty());
    assert!(app.fakes.store.projects().unwrap().is_empty());
    assert_eq!(app.fakes.store.sync_point("acme").unwrap(), None);
    assert_eq!(app.fakes.store.extension_settings("acme").unwrap(), settings);
    // The token is setup, like the chosen projects, and stays (ADR 0041, ADR 0051).
    assert_eq!(
        pa_application::port::outbound::ExtensionStore::get(&*app.fakes.store, "acme", "token")
            .unwrap()
            .as_deref(),
        Some("acme-token")
    );
    fake.read(everything());
    app.sync.run().await;
    assert_eq!(fake.asked_since().last(), Some(&None));
    assert_eq!(app.fakes.store.all_tasks().unwrap()[0].title, "Buy milk");
}

#[tokio::test]
async fn after_erase_everything_the_extension_is_still_connected_and_the_next_sync_brings_the_kept_projects_back()
 {
    use pa_domain::tasks::{Kept, RemoteProject, RemoteTask, TaskChanges};
    let app = App::on(Fakes::new().with_folder().with_task_extension(), settings());
    let fake = app.fakes.task_extension.clone().unwrap();
    let everything = || TaskChanges {
        everything: true,
        projects: vec![RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false }],
        tasks: vec![RemoteTask {
            id: "t1".into(),
            project_id: "p1".into(),
            parent: None,
            title: "Buy milk".into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        }],
        next: "token-1".into(),
        ..TaskChanges::default()
    };
    fake.read(everything());
    app.sync.connect().await.unwrap();
    app.sync.run().await;
    fake.read(everything());
    app.sync.save(Kept::Some(vec!["p1".into()]), 15, None).await.unwrap();
    app.sync.run().await;
    assert_eq!(app.fakes.store.all_tasks().unwrap().len(), 1);

    app.erase_everything().await;

    let view = app.sync.view().await.unwrap();
    assert!(view.settings.connected_at.is_some());
    assert_eq!((view.settings.kept, view.settings.interval_minutes), (Kept::Some(vec!["p1".into()]), 15));
    assert!(app.fakes.store.all_tasks().unwrap().is_empty());
    fake.read(everything());
    app.sync.run().await;
    assert_eq!(app.fakes.store.all_tasks().unwrap()[0].title, "Buy milk");
}

#[tokio::test]
async fn erase_everything_sends_no_delete_and_removes_a_task_that_is_being_deleted() {
    use pa_application::port::inbound::Tasks;
    use pa_domain::tasks::{
        CONSENT_VERSION, Consent, ExtensionSettings, Kept, RemoteProject, RemoteTask, TaskChanges,
    };
    let app = App::on(Fakes::new().with_folder().with_task_extension(), settings());
    let fake = app.fakes.task_extension.clone().unwrap();
    app.fakes
        .store
        .save_extension_settings(
            "acme",
            &ExtensionSettings {
                connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
                consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
                kept: Kept::All,
                interval_minutes: 5,
            },
        )
        .unwrap();
    let milk = RemoteTask {
        id: "t1".into(),
        project_id: "p1".into(),
        parent: None,
        title: "Buy milk".into(),
        description: String::new(),
        done: false,
        due: None,
        repeats: None,
    };
    fake.read(TaskChanges {
        everything: true,
        projects: vec![RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false }],
        tasks: vec![milk.clone()],
        next: "token-1".into(),
        ..TaskChanges::default()
    });
    app.sync.run().await;
    let id = app.fakes.store.all_tasks().unwrap()[0].id;
    app.tasks.delete_task(id).await.unwrap();
    assert_eq!(app.fakes.store.pending_changes().unwrap().len(), 1);
    assert!(app.fakes.store.all_tasks().unwrap().len() == 1, "kept, hidden, until the Connector answers");

    app.erase_everything().await;

    assert!(app.fakes.store.all_tasks().unwrap().is_empty());
    assert!(app.fakes.store.pending_changes().unwrap().is_empty());
    fake.read(TaskChanges { next: "token-2".into(), ..TaskChanges::default() });
    fake.answer_task("t1", Ok(Some(milk)));
    app.sync.run().await;
    assert!(fake.deleted().is_empty(), "nothing is deleted at the Connector");
}

#[tokio::test]
async fn a_write_that_failed_over_the_users_own_note_leaves_no_destination_and_the_note_stays() {
    let app = wrote_in_the_vault(&[]).await;
    app.fakes.vault.put("Journal/Plan.md", "# Plan", "2026-09-01T00:00:00Z");
    app.fakes.model.call("vault_write", r##"{"path":"Journal/Plan","content":"# Plan"}"##);
    app.send(None, "write it down").await;
    let request = app.approvals.pending().await.unwrap().remove(0);
    app.approvals.answer(request.id, ApprovalChoice::Once, None, None).await.unwrap();
    app.replies.all_idle().await;
    assert_eq!(DisclosureStore::all(app.fakes.store.as_ref()).unwrap()[0].destination, None);

    let EverythingErasure::Erased { vault_notes, .. } =
        app.erase.erase_everything("ERASE", true).await.unwrap()
    else {
        panic!("confirmed")
    };

    assert_eq!(vault_notes, ErasedVaultNotes::default());
    assert_eq!(app.fakes.vault.get("Journal/Plan.md").as_deref(), Some("# Plan"));
}
