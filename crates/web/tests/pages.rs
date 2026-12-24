use std::sync::Arc;

use futures_util::StreamExt;
use pa_adapters::inbound::{Inbound, ReplyStreamHub};
use pa_application::port::inbound::Sessions;
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::{Mode, SessionId};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};

struct Web {
    router: Router,
    services: Services,
    fakes: Fakes,
}

fn web() -> Web {
    web_on(Fakes::new())
}

fn web_on(fakes: Fakes) -> Web {
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4)).unwrap();
    let router = pa_web::pages(Router::builder()).with(Inbound::over(&services, streams)).build();
    Web { router, services, fakes }
}

struct Page {
    status: u16,
    location: Option<String>,
    content_type: String,
    body: String,
}

impl Web {
    async fn request(&self, method: &str, path: &str, form: Option<&str>) -> Page {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form.map_or(Body::empty(), |f| Body::from(f.to_string())))
            .unwrap();
        let response = self.router.handle(request).await;
        let header =
            |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (status, location, content_type) =
            (response.status().as_u16(), header("location"), header("content-type").unwrap_or_default());
        let body = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Page { status, location, content_type, body: String::from_utf8_lossy(&body).into_owned() }
    }

    async fn get(&self, path: &str) -> Page {
        self.request("GET", path, None).await
    }

    async fn post(&self, path: &str, form: &str) -> Page {
        self.request("POST", path, Some(form)).await
    }

    async fn open(&self, onboarding: bool) -> String {
        let page = self.post("/s", &format!("onboarding={onboarding}")).await;
        assert_eq!(page.status, 303);
        page.location.unwrap()
    }

    async fn say(&self, url: &str, text: &str) {
        let page = self.post(&format!("{url}/messages"), &format!("text={text}")).await;
        assert_eq!((page.status, page.location.as_deref()), (303, Some(url)));
        let id = SessionId(url.trim_start_matches("/s/").to_string());
        self.services.replies.idle(&id).await;
    }
}

#[tokio::test]
async fn the_home_page_offers_to_open_a_session_and_lists_the_sessions_the_user_spoke_in() {
    let web = web();
    let empty = web.get("/").await;
    assert_eq!(empty.status, 200);
    assert!(empty.body.starts_with("<!DOCTYPE html>"));
    assert!(empty.body.contains("New session"));
    assert!(empty.body.contains("No sessions yet"));

    web.fakes.model.extraction(Ok(ExtractionReply {
        title: "Choosing a bike".into(),
        thread: "Bikes".into(),
        ..ExtractionReply::default()
    }));
    let url = web.open(false).await;
    web.say(&url, "Help+me+pick+a+bike").await;

    let listed = web.get("/").await.body;
    assert!(listed.contains(&format!("href=\"{url}\"")));
    assert!(listed.contains("Choosing a bike"));
    assert!(listed.contains(" · Bikes"));
}

#[tokio::test]
async fn an_onboarding_session_opens_on_its_conversation_page_with_the_opening_message() {
    let web = web();
    let url = web.open(true).await;

    let page = web.get(&url).await;

    assert_eq!(page.status, 200);
    assert!(page.body.contains("class=\"message assistant\""));
    assert!(page.body.contains("Milo"));
    assert!(page.body.contains("<form class=\"composer\""));
}

#[tokio::test]
async fn a_message_from_the_composer_is_answered_and_the_reply_shows_what_it_recalled() {
    let web = web();
    web.fakes.model.extraction(Ok(ExtractionReply {
        thread: "Boats".into(),
        statements: vec![ExtractedStatement::new(0, "I own a canoe.")],
        ..ExtractionReply::default()
    }));
    let first = web.open(false).await;
    web.say(&first, "I+own+a+canoe").await;
    web.fakes.model.reply(Ok("Paddle on & enjoy <it>"));
    let second = web.open(false).await;
    web.say(&second, "Where+is+my+canoe%3F").await;

    let page = web.get(&second).await.body;

    assert!(page.contains("Where is my canoe?"));
    assert!(page.contains("Paddle on &amp; enjoy &lt;it&gt;"));
    assert!(page.contains("Recalled 1 earlier facts"));
    assert!(page.contains("I own a canoe."));
    assert!(page.contains("data-messages=\"2\""));
}

#[tokio::test]
async fn a_closed_session_shows_no_composer_and_an_unknown_one_is_not_found() {
    let web = web();
    let url = web.open(false).await;
    let closed = web.post(&format!("{url}/close"), "").await;
    assert_eq!(closed.status, 303);

    let page = web.get(&url).await.body;
    assert!(page.contains("This session is closed."));
    assert!(!page.contains("class=\"composer\""));
    assert_eq!(web.get("/s/nope").await.status, 404);
}

#[tokio::test]
async fn the_notebook_and_the_audit_export_render_as_pages() {
    use pa_application::port::inbound::Notebook;
    let web = web_on(Fakes::new().with_folder());
    web.fakes.model.extraction(Ok(ExtractionReply {
        thread: "Boats".into(),
        statements: vec![ExtractedStatement::new(0, "I own a canoe.")],
        ..ExtractionReply::default()
    }));
    let url = web.open(false).await;
    web.say(&url, "canoe").await;

    let log = web.get("/log").await.body;
    assert!(log.contains("# Notebook"));
    web.services.notebook.update().await;
    let log = web.get("/log").await.body;
    assert!(log.contains("I own a canoe."));
    let export = web.get("/export").await.body;
    assert!(export.contains("Index.md"));
}

#[tokio::test]
async fn the_reply_events_start_with_the_number_of_stored_messages() {
    let web = web();
    let session = web.services.sessions.open(true).await.unwrap().session.id;

    let request = Request::builder().uri(format!("/s/{}/events", session.0)).body(Body::empty()).unwrap();
    let response = web.router.handle(request).await;
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let first = response.into_body().into_data_stream().next().await.unwrap().unwrap();

    assert_eq!(String::from_utf8_lossy(&first), "event: state\ndata: {\"messages\":1,\"approvals\":0}\n\n");
}

#[tokio::test]
async fn the_stylesheet_and_the_script_are_served_with_their_types() {
    let web = web();
    assert!(web.get("/assets/app.css").await.content_type.starts_with("text/css"));
    assert!(web.get("/assets/app.js").await.content_type.contains("javascript"));
}

mod connectors_and_settings {
    use pa_application::port::inbound::Approvals;
    use pa_application::port::outbound::ServedModels;
    use pa_application::testing::StubConnector;

    use super::*;

    fn id_of(url: &str) -> SessionId {
        SessionId(url.trim_start_matches("/s/").to_string())
    }

    #[tokio::test]
    async fn a_request_for_an_approval_shows_in_full_with_its_choices_and_an_answer_continues_the_turn() {
        let web = web_on(Fakes::new().with_connector(StubConnector::new()));
        let url = web.open(false).await;
        web.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
        web.fakes.model.reply(Ok("Your visa mail says to apply."));
        web.say(&url, "find my visa mail").await;

        let page = web.get(&url).await.body;
        assert!(page.contains("The assistant asks to read from stub."));
        assert!(
            page.contains("{&quot;query&quot;:&quot;visa&quot;}") || page.contains(r#"{"query":"visa"}"#)
        );
        for choice in ["Allow once", "Allow for this session", "Always allow", "Refuse"] {
            assert!(page.contains(choice), "{choice}");
        }
        let approval = web.services.approvals.pending().await.unwrap().remove(0).id;
        let answered = web.post(&format!("{url}/approvals/{approval}"), "choice=ONCE&reason=").await;
        assert_eq!((answered.status, answered.location.as_deref()), (303, Some(url.as_str())));
        web.services.replies.idle(&id_of(&url)).await;

        let page = web.get(&url).await.body;
        assert!(!page.contains("The assistant asks to"));
        assert!(page.contains("Your visa mail says to apply."));
        assert!(page.contains("Sent out 1 time(s)"));
        assert!(page.contains("stub search · once"));
    }

    #[tokio::test]
    async fn the_reply_events_are_named_by_their_kind() {
        let web = web_on(Fakes::new().with_connector(StubConnector::new()));
        let url = web.open(false).await;
        let request = Request::builder().uri(format!("{url}/events")).body(Body::empty()).unwrap();
        let mut events = web.router.handle(request).await.into_body().into_data_stream();
        events.next().await.unwrap().unwrap();
        web.fakes.model.call("stub_search", r#"{"query":"visa"}"#);

        web.say(&url, "find my visa mail").await;

        let next = String::from_utf8_lossy(&events.next().await.unwrap().unwrap()).into_owned();
        assert!(next.starts_with("event: approval_needed\ndata: {"), "{next}");
        assert!(next.contains("\"kind\":\"APPROVAL_NEEDED\""), "{next}");
    }

    #[tokio::test]
    async fn a_disclosure_is_erased_from_under_its_reply() {
        let web = web_on(Fakes::new().with_connector(StubConnector::new()));
        let url = web.open(false).await;
        web.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
        web.say(&url, "find my visa mail").await;
        let approval = web.services.approvals.pending().await.unwrap().remove(0).id;
        web.post(&format!("{url}/approvals/{approval}"), "choice=ONCE").await;
        web.services.replies.idle(&id_of(&url)).await;
        let disclosure = web.services.approvals.disclosures().await.unwrap().remove(0).id;

        let erased = web.post(&format!("/disclosures/{disclosure}/erase?back={url}"), "").await;

        assert_eq!((erased.status, erased.location.as_deref()), (303, Some(url.as_str())));
        assert!(web.services.approvals.disclosures().await.unwrap().is_empty());
        assert!(!web.get(&url).await.body.contains("Sent out"));
        let outside =
            web.post(&format!("/disclosures/{disclosure}/erase?back=https://evil.example"), "").await;
        assert_eq!(outside.location.as_deref(), Some("/settings"));
    }

    #[tokio::test]
    async fn the_composer_sends_a_message_in_the_chosen_mode_and_then_offers_that_mode_first() {
        let web = web();
        let url = web.open(false).await;

        let page = web.get(&url).await.body;
        assert!(page.contains(r#"name="mode""#));
        assert!(page.contains(r#"<option value="SPARRING" selected="">"#));
        let sent = web.post(&format!("{url}/messages"), "text=groceries&mode=BRAINDUMP").await;
        assert_eq!(sent.status, 303);
        web.services.replies.idle(&id_of(&url)).await;

        let session = web.services.sessions.get(&id_of(&url)).await.unwrap().unwrap().session;
        assert!(session.user_messages().next().is_some_and(|m| m.mode == Mode::Braindump.id()));
        let page = web.get(&url).await.body;
        assert!(page.contains(" · braindump"));
        assert!(page.contains(r#"<option value="BRAINDUMP" selected="">"#));
    }

    #[tokio::test]
    async fn the_settings_switch_the_model_list_always_approvals_to_revoke_and_every_disclosure() {
        let web = web();
        web.fakes.model.serve(
            Ok(ServedModels { current: Some("qwen".into()), available: vec!["qwen".into(), "gemma".into()] }),
            true,
        );

        let page = web.get("/settings").await.body;
        assert!(page.contains("Use this model"));
        assert!(page.contains("No tool is always allowed."));
        assert!(page.contains("Nothing has left this machine."));

        let switched = web.post("/settings/model", "name=gemma").await;
        assert_eq!(switched.location.as_deref(), Some("/settings"));
        assert_eq!(web.fakes.model.models_now().current.as_deref(), Some("gemma"));
        let refused = web.post("/settings/model", "name=embedder").await;
        assert_eq!(refused.location.as_deref(), Some("/settings?problem=model-not-served"));
        assert!(
            web.get("/settings?problem=model-not-served").await.body.contains("serves no model by that name")
        );
    }

    /// ADR 0066: an Always given to the Mail tab button and one given to the assistant are told apart.
    #[tokio::test]
    async fn the_settings_say_which_always_is_for_the_mail_tab_button_and_which_for_the_assistant() {
        use pa_domain::connector::{ApprovalOrigin, StandingApproval};
        let web = web();
        for (tool, origin) in [
            ("archive_message", ApprovalOrigin::Button),
            ("label", ApprovalOrigin::Model),
            ("label_assistant", ApprovalOrigin::Button),
        ] {
            pa_application::port::outbound::ApprovalStore::grant(
                &*web.fakes.store,
                &StandingApproval {
                    id: pa_domain::model::ApprovalId::mint(),
                    connector: "gmail".into(),
                    tool: tool.into(),
                    session_id: None,
                    origin,
                    granted_at: chrono::Utc::now(),
                },
            )
            .unwrap();
        }

        let page = web.get("/settings").await.body;

        assert!(page.contains("gmail archive_message · Mail tab button · since"), "{page}");
        assert!(page.contains("gmail label · Assistant · since"), "{page}");
        assert!(page.contains("gmail label_assistant · Mail inbox run · since"), "{page}");
    }

    #[tokio::test]
    async fn the_settings_rename_the_assistant_and_every_page_shows_the_name() {
        let web = web();

        let renamed = web.post("/settings/name", "name=Sam").await;
        assert_eq!(renamed.location.as_deref(), Some("/settings"));
        let page = web.get("/").await.body;
        assert!(page.contains("<title>Sam</title>"));
        assert!(!page.contains("Milo"));

        let refused = web.post("/settings/name", "name=+").await;
        assert_eq!(refused.location.as_deref(), Some("/settings?problem=invalid-name"));
        assert!(web.get("/settings").await.body.contains("value=\"Sam\""));
    }
}
