//! The routes of the Features page (ADR 0069) over the services and the in-memory ports: a task Extension as a Feature.

use std::sync::Arc;

use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_application::feature::{FeatureRegistry, Media, TaskSyncFeature};
use pa_application::port::inbound::TaskSync;
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use serde_json::{Value, json};
use topcoat::router::{Body, Router};

const ICON: Media = Media { name: "icon.svg", content_type: "image/svg+xml", bytes: b"<svg/>", caption: "" };

struct Api {
    router: Router,
    id: String,
}

async fn api() -> Api {
    let fakes = Fakes::new().with_task_extension();
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4)).unwrap();
    let extension = services.sync.list().await.unwrap().remove(0).extension;
    let features = FeatureRegistry::new(vec![Arc::new(TaskSyncFeature::new(
        services.sync.clone(),
        &extension,
        Some(ICON),
        Vec::new(),
    ))]);
    let router = http::routes(Router::builder())
        .app_context(Inbound::over(&services, streams).with_features(Arc::new(features)))
        .build();
    Api { router, id: extension.id }
}

impl Api {
    async fn raw(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Option<String>, Vec<u8>) {
        let request = topcoat::router::request::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let content_type =
            response.headers().get("content-type").map(|value| value.to_str().unwrap().to_string());
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, content_type, bytes.to_vec())
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let (status, _, bytes) = self.raw(method, path, body).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    fn path(&self, rest: &str) -> String {
        format!("/features/{}{rest}", self.id)
    }
}

#[tokio::test]
async fn the_list_shows_each_feature_with_its_stage_its_reach_and_its_fields() {
    let api = api().await;
    let (status, _) = api.call("DELETE", &api.path("/secrets/token"), None).await;
    assert_eq!(status, 200);

    let (status, list) = api.call("GET", "/features", None).await;

    assert_eq!(status, 200);
    let feature = &list[0];
    assert_eq!(feature["id"], api.id.as_str());
    assert_eq!(feature["group"], "CONNECTORS");
    assert_eq!(feature["stage"], "NOT_SET_UP");
    assert_eq!(feature["crosses"], true);
    assert_eq!(feature["icon"], "icon.svg");
    assert_eq!(feature["fields"][0]["kind"], "SECRET");
    assert_eq!(feature["fields"][0]["secretSource"], Value::Null);
    assert!(!feature["reach"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_secret_is_stored_but_never_sent_back_and_switching_on_first_asks_for_the_confirmation() {
    let api = api().await;

    let (status, stored) =
        api.call("PUT", &api.path("/secrets/token"), Some(json!({ "value": "very-secret" }))).await;
    assert_eq!(status, 200, "{stored}");
    assert_eq!(stored["stage"], "READY");
    assert_eq!(stored["fields"][0]["secretSource"], "STORED");
    assert!(!stored.to_string().contains("very-secret"));

    let (status, refused) = api.call("POST", &api.path("/switch"), Some(json!({ "on": true }))).await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("confirm-needed")));

    let (status, on) =
        api.call("POST", &api.path("/switch"), Some(json!({ "on": true, "confirmed": true }))).await;
    assert_eq!(status, 200, "{on}");
    assert_eq!((on["on"].as_bool(), on["confirmed"].as_bool()), (Some(true), Some(true)));

    let (status, refused) =
        api.call("PUT", &api.path("/secrets/token"), Some(json!({ "value": "another" }))).await;
    assert_eq!((status, refused["code"].as_str()), (409, Some("connected")));
}

#[tokio::test]
async fn a_secret_that_is_not_a_string_is_refused_by_its_field_and_another_field_is_ignored() {
    let api = api().await;
    api.call("DELETE", &api.path("/secrets/token"), None).await;

    for body in [json!({ "value": 5 }), json!({ "value": null }), json!({})] {
        let (status, problem) = api.call("PUT", &api.path("/secrets/token"), Some(body.clone())).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")), "{body}");
    }
    let (status, problem) = api.call("PUT", &api.path("/secrets/token"), Some(json!({ "value": 5 }))).await;
    assert_eq!((status, problem["description"].as_str()), (400, Some("value")));
    let (status, stored) = api
        .call("PUT", &api.path("/secrets/token"), Some(json!({ "value": "very-secret", "extra": 1 })))
        .await;
    assert_eq!((status, stored["stage"].as_str()), (200, Some("READY")));
    assert!(!stored.to_string().contains("very-secret"));
}

#[tokio::test]
async fn an_invalid_value_is_refused_by_its_key_and_an_unknown_feature_or_action_is_404() {
    let api = api().await;
    api.call("PUT", &api.path("/secrets/token"), Some(json!({ "value": "t" }))).await;
    api.call("POST", &api.path("/switch"), Some(json!({ "on": true, "confirmed": true }))).await;

    let (status, refused) = api
        .call(
            "PUT",
            &api.path("/settings"),
            Some(json!({ "values": [{ "key": "interval", "value": "0", "values": [] }] })),
        )
        .await;
    assert_eq!((status, refused["code"].as_str()), (400, Some("invalid-fields")));
    assert!(refused["description"].as_str().unwrap().starts_with("interval: "));
    let (status, refused) = api
        .call("PUT", &api.path("/settings"), Some(json!({ "values": [{ "key": "interval", "value": "0" }] })))
        .await;
    assert_eq!((status, refused["code"].as_str()), (400, Some("invalid-fields")));
    assert!(refused["description"].as_str().unwrap().starts_with("interval: "));

    assert_eq!(api.call("GET", "/features/nope", None).await.0, 404);
    assert_eq!(api.call("POST", &api.path("/actions/nope"), Some(json!({}))).await.0, 404);
}

#[tokio::test]
async fn the_icon_is_served_with_its_type_and_an_unknown_file_is_404() {
    let api = api().await;

    let (status, content_type, bytes) = api.raw("GET", &api.path("/media/icon.svg"), None).await;
    assert_eq!(status, 200);
    assert_eq!(content_type.as_deref(), Some("image/svg+xml"));
    assert_eq!(bytes, b"<svg/>");

    assert_eq!(api.raw("GET", &api.path("/media/other.png"), None).await.0, 404);
}
