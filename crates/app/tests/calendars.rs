//! The Calendars over HTTP (ADR 0076), in the composed backend in demo mode: its fixture calendar is a read-only
//! Linked Calendar, next to the Local Calendar Personal.

use std::path::PathBuf;

use pa_app::config::{Config, Environment};
use serde_json::{Value, json};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};

struct Nothing;

impl Environment for Nothing {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

async fn call(router: &Router, method: &str, uri: &str, body: Option<Value>) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let response = router.handle(request).await;
    let status = response.status().as_u16();
    let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn app(dir: &tempfile::TempDir) -> pa_app::App {
    let text = format!(
        "[demo]\nenabled = true\nfixtures = {:?}\nfolder = {:?}\n\n[place]\nlocation = \"Utrecht\"\nzone = \"Europe/Amsterdam\"\n",
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo"),
        dir.path().join("run"),
    );
    let config = Config::parse(&text).unwrap().with_demo();
    let app = pa_app::compose(&config, &Nothing).unwrap();
    app.calendar_sync.run().await;
    app
}

fn id_of(calendars: &Value, name: &str) -> String {
    calendars.as_array().unwrap().iter().find(|c| c["name"] == name).unwrap()["id"].as_str().unwrap().into()
}

#[tokio::test]
async fn the_local_calendar_comes_first_and_the_linked_one_names_its_extension_and_is_read_only() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;

    let (_, calendars) = call(&app.router, "GET", "/calendars", None).await;

    let listed: Vec<(&str, bool, &Value)> = calendars
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].as_str().unwrap(), c["writable"].as_bool().unwrap(), &c["extension"]))
        .collect();
    assert_eq!(listed, [("Personal", true, &Value::Null), ("Calendar", false, &json!("ics"))]);
}

#[tokio::test]
async fn an_event_is_created_moved_and_deleted_in_a_local_calendar_in_the_places_wall_time() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;
    let (_, calendars) = call(&app.router, "GET", "/calendars", None).await;
    let personal = id_of(&calendars, "Personal");
    let draft = |start: &str, end: &str| {
        json!({ "calendarId": personal, "title": " Dentist ", "start": start, "end": end, "allDay": false,
                "location": "Utrecht", "notes": "Bring the card" })
    };

    let (status, created) =
        call(&app.router, "POST", "/calendar/events", Some(draft("2026-12-08T09:00", "2026-12-08T10:00")))
            .await;
    assert_eq!(status, 200, "{created}");
    assert_eq!(created["title"], "Dentist");
    assert_eq!(created["start"], "2026-12-08T09:00:00+01:00");
    assert_eq!(
        (created["writable"].as_bool(), created["calendarId"].as_str()),
        (Some(true), Some(&*personal))
    );
    let id = created["id"].as_str().unwrap().to_string();

    let (status, moved) = call(
        &app.router,
        "PUT",
        &format!("/calendar/events/{id}"),
        Some(draft("2026-12-09T14:30", "2026-12-09T15:00")),
    )
    .await;
    assert_eq!(status, 200, "{moved}");
    let (_, week) = call(&app.router, "GET", "/calendar?from=2026-12-07&to=2026-12-14", None).await;
    let mine: Vec<&Value> =
        week["events"].as_array().unwrap().iter().filter(|e| e["id"] == id.as_str()).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0]["start"], "2026-12-09T14:30:00+01:00");
    assert_eq!(mine[0]["notes"], "Bring the card");

    let (status, _) = call(&app.router, "DELETE", &format!("/calendar/events/{id}"), None).await;
    assert_eq!(status, 200);
    let (status, _) = call(&app.router, "DELETE", &format!("/calendar/events/{id}"), None).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn an_event_with_no_title_or_an_end_before_its_start_is_refused() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;
    let (_, calendars) = call(&app.router, "GET", "/calendars", None).await;
    let personal = id_of(&calendars, "Personal");

    let (status, blank) = call(
        &app.router,
        "POST",
        "/calendar/events",
        Some(json!({ "calendarId": personal, "title": " ", "start": "2026-12-08", "end": "2026-12-09", "allDay": true })),
    )
    .await;
    assert_eq!((status, blank["code"].as_str()), (400, Some("invalid-fields")));
    let (status, _) = call(
        &app.router,
        "POST",
        "/calendar/events",
        Some(json!({ "calendarId": personal, "title": "x", "start": "2026-12-08T10:00", "end": "2026-12-08T09:00", "allDay": false })),
    )
    .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn a_linked_calendar_is_read_only_keeps_its_name_and_cannot_be_deleted_here() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;
    let (_, calendars) = call(&app.router, "GET", "/calendars", None).await;
    let linked = id_of(&calendars, "Calendar");

    let (status, refused) = call(
        &app.router,
        "POST",
        "/calendar/events",
        Some(json!({ "calendarId": linked, "title": "x", "start": "2026-12-08", "end": "2026-12-09", "allDay": true })),
    )
    .await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("read-only-calendar")));
    let (_, week) = call(&app.router, "GET", "/calendar", None).await;
    let fixture =
        week["events"].as_array().unwrap().iter().find(|e| e["calendarId"] == linked.as_str()).unwrap();
    assert_eq!(fixture["writable"], false);
    let (status, _) =
        call(&app.router, "DELETE", &format!("/calendar/events/{}", fixture["id"].as_str().unwrap()), None)
            .await;
    assert_eq!(status, 409);

    let rename = json!({ "name": "Other", "colour": "#336699" });
    let (status, refused) = call(&app.router, "PUT", &format!("/calendars/{linked}"), Some(rename)).await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("linked-calendar")));
    let recolour = json!({ "name": "Calendar", "colour": "#336699", "assistantReads": false });
    let (status, edited) = call(&app.router, "PUT", &format!("/calendars/{linked}"), Some(recolour)).await;
    assert_eq!(status, 200, "{edited}");
    assert_eq!(
        (edited["colour"].as_str(), edited["assistantReads"].as_bool()),
        (Some("#336699"), Some(false))
    );
    let (status, refused) = call(&app.router, "DELETE", &format!("/calendars/{linked}"), None).await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("linked-calendar")));
}

#[tokio::test]
async fn a_local_calendar_is_added_renamed_and_removed_and_the_last_one_stays() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;

    let (status, refused) =
        call(&app.router, "POST", "/calendars", Some(json!({ "name": "Sport", "colour": "red" }))).await;
    assert_eq!((status, refused["description"].as_str()), (400, Some("colour")));
    let (_, sport) =
        call(&app.router, "POST", "/calendars", Some(json!({ "name": "Sport", "colour": "#22aa55" }))).await;
    let id = sport["id"].as_str().unwrap();
    let (_, renamed) =
        call(&app.router, "PUT", &format!("/calendars/{id}"), Some(json!({ "name": "Running" }))).await;
    assert_eq!(
        (renamed["name"].as_str(), renamed["assistantReads"].as_bool()),
        (Some("Running"), Some(true))
    );
    let (status, _) = call(&app.router, "DELETE", &format!("/calendars/{id}"), None).await;
    assert_eq!(status, 200);

    let (_, calendars) = call(&app.router, "GET", "/calendars", None).await;
    let personal = id_of(&calendars, "Personal");
    let (status, refused) = call(&app.router, "DELETE", &format!("/calendars/{personal}"), None).await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("last-calendar")));
}

#[tokio::test]
async fn an_ics_address_that_is_not_https_is_refused_without_naming_it_and_no_answer_shows_an_address() {
    let dir = tempfile::TempDir::new().unwrap();
    let app = app(&dir).await;
    let address = "http://calendar.example.com/secret-token/basic.ics";

    let (status, refused) =
        call(&app.router, "POST", "/calendars/ics", Some(json!({ "name": "Work", "address": address })))
            .await;
    assert_eq!((status, refused["description"].as_str()), (400, Some("address")));

    let https = "https://calendar.example.com/secret-token/basic.ics";
    let (status, added) =
        call(&app.router, "POST", "/calendars/ics", Some(json!({ "name": "Work", "address": https }))).await;
    assert_eq!(status, 200);
    let (_, listed) = call(&app.router, "GET", "/calendars/ics", None).await;
    assert!(!listed.to_string().contains("secret-token") && !added.to_string().contains("secret-token"));
    assert_eq!(listed[0]["name"], "Work");
    let (status, _) =
        call(&app.router, "DELETE", &format!("/calendars/ics/{}", added["id"].as_str().unwrap()), None).await;
    assert_eq!(status, 200);
    let (_, listed) = call(&app.router, "GET", "/calendars/ics", None).await;
    assert_eq!(listed, json!([]));
}
