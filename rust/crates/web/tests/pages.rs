use std::sync::Arc;

use futures_util::StreamExt;
use pa_adapters::inbound::{Inbound, ReplyStreamHub};
use pa_application::port::inbound::Sessions;
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::SessionId;
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};

struct Web {
    router: Router,
    services: Services,
    fakes: Fakes,
}

fn web() -> Web {
    let fakes = Fakes::new();
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4));
    let router = pa_web::pages(Router::builder())
        .app_context(Inbound { sessions: services.sessions.clone(), streams })
        .build();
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
    let web = web();
    web.fakes.model.extraction(Ok(ExtractionReply {
        thread: "Boats".into(),
        statements: vec![ExtractedStatement::new(0, "I own a canoe.")],
        ..ExtractionReply::default()
    }));
    let url = web.open(false).await;
    web.say(&url, "canoe").await;

    let log = web.get("/log").await.body;
    assert!(log.contains("# Session log"));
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

    assert_eq!(String::from_utf8_lossy(&first), "event: state\ndata: {\"messages\":1}\n\n");
}

#[tokio::test]
async fn the_stylesheet_and_the_script_are_served_with_their_types() {
    let web = web();
    assert!(web.get("/assets/app.css").await.content_type.starts_with("text/css"));
    assert!(web.get("/assets/app.js").await.content_type.contains("javascript"));
}
