//! The routes of the Features page (ADR 0069) and their JSON, as `session.ws` declares them.

use pa_application::feature::{
    Action, ActionPlace, Applies, FeatureChange, FeatureGroup, FeatureView, Field, FieldInput, FieldKind,
    FieldOption, Question, Refusal, SecretSource, Stage,
};
use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::response::Response;
use topcoat::router::{Body, StatusCode, path_param, route};

use super::dto::instant;
use super::{JsonBody, JsonResponse, inbound, ok, params, problem};

fn id(cx: &Cx) -> String {
    path_param::<params::Id>(cx).to_string()
}

fn not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "feature-not-found", None)
}

/// Every Feature of the build, in the order it lists them.
#[route(GET "/features")]
pub(super) async fn get_features(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(Value::Array(inbound(cx).features.list().await?.iter().map(view).collect())))
}

#[route(GET "/features/{id}")]
pub(super) async fn get_feature(cx: &Cx) -> Result<JsonResponse> {
    Ok(inbound(cx).features.get(&id(cx)).await?.map_or_else(not_found, |found| ok(view(&found))))
}

#[derive(Deserialize)]
struct SwitchDto {
    on: bool,
    #[serde(default)]
    confirmed: bool,
}

#[route(POST "/features/{id}/switch")]
pub(super) async fn switch_feature(cx: &Cx, JsonBody(body): JsonBody<SwitchDto>) -> Result<JsonResponse> {
    Ok(changed(inbound(cx).features.switch(&id(cx), body.on, body.confirmed).await?))
}

#[derive(Deserialize)]
struct FieldInputDto {
    key: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    values: Vec<String>,
}

#[derive(Deserialize)]
struct SettingsDto {
    values: Vec<FieldInputDto>,
}

#[route(PUT "/features/{id}/settings")]
pub(super) async fn save_feature_settings(
    cx: &Cx,
    JsonBody(body): JsonBody<SettingsDto>,
) -> Result<JsonResponse> {
    let inputs: Vec<FieldInput> = body
        .values
        .into_iter()
        .map(|input| FieldInput { key: input.key, value: input.value, values: Some(input.values) })
        .collect();
    Ok(changed(inbound(cx).features.save(&id(cx), &inputs).await?))
}

/// A secret the user enters. No Debug: nothing prints it.
#[derive(Deserialize)]
struct SecretDto {
    value: String,
}

#[route(PUT "/features/{id}/secrets/{key}")]
pub(super) async fn set_feature_secret(cx: &Cx, JsonBody(body): JsonBody<SecretDto>) -> Result<JsonResponse> {
    let key = path_param::<params::Key>(cx).to_string();
    Ok(changed(inbound(cx).features.set_secret(&id(cx), &key, &body.value).await?))
}

#[route(DELETE "/features/{id}/secrets/{key}")]
pub(super) async fn remove_feature_secret(cx: &Cx) -> Result<JsonResponse> {
    let key = path_param::<params::Key>(cx).to_string();
    Ok(changed(inbound(cx).features.remove_secret(&id(cx), &key).await?))
}

#[derive(Deserialize)]
struct ActionDto {
    #[serde(default)]
    argument: Option<String>,
}

#[route(POST "/features/{id}/actions/{action}")]
pub(super) async fn run_feature_action(cx: &Cx, JsonBody(body): JsonBody<ActionDto>) -> Result<JsonResponse> {
    let action = path_param::<params::Action>(cx).to_string();
    Ok(changed(inbound(cx).features.act(&id(cx), &action, body.argument.as_deref()).await?))
}

/// The icon or a screenshot the build carries for a Feature.
#[route(GET "/features/{id}/media/{name}")]
pub(super) async fn get_feature_media(cx: &Cx) -> Result<Response> {
    let name = path_param::<params::Name>(cx).to_string();
    let Some(media) = inbound(cx).features.media(&id(cx), &name) else {
        let (status, json) = problem(StatusCode::NOT_FOUND, "not-found", None);
        return Ok(Response::builder()
            .status(status)
            .header("Content-Type", "application/json")
            .body(Body::from(json.0.to_string()))?);
    };
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", media.content_type)
        .header("Cache-Control", "max-age=3600")
        .header("X-Content-Type-Options", "nosniff")
        .body(Body::from(media.bytes.to_vec()))?)
}

fn changed(change: FeatureChange) -> JsonResponse {
    match change {
        FeatureChange::Changed(found) => ok(view(&found)),
        FeatureChange::Unknown => not_found(),
        FeatureChange::Refused(refusal) => refused(refusal),
    }
}

fn conflict(code: &str, description: Option<String>, question: Option<&Question>) -> JsonResponse {
    (
        StatusCode::CONFLICT,
        topcoat::router::content::Json(json!({
            "code": code,
            "description": description,
            "question": question.map(|question| json!({
                "key": question.key,
                "text": question.text,
                "options": question.options.iter().map(option).collect::<Vec<_>>(),
            })),
        })),
    )
}

fn refused(refusal: Refusal) -> JsonResponse {
    match refusal {
        Refusal::NotReady(why) => conflict("not-ready", Some(why), None),
        Refusal::ConfirmNeeded => conflict("confirm-needed", None, None),
        Refusal::Requires(names) => conflict("requires", Some(names.join(", ")), None),
        Refusal::Conflict { code, reason } => conflict(&code, Some(reason), None),
        Refusal::Question(question) => conflict("question", Some(question.text.clone()), Some(&question)),
        Refusal::Invalid { key, reason } => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(format!("{key}: {reason}")))
        }
        Refusal::UnknownField(key) => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(format!("{key}: unknown")))
        }
        Refusal::UnknownAction => problem(StatusCode::NOT_FOUND, "unknown-action", None),
    }
}

fn option(option: &FieldOption) -> Value {
    json!({ "value": option.value, "label": option.label, "meta": option.meta, "note": option.note })
}

fn field(field: &Field) -> Value {
    let (kind, min, max, unit, secret) = match &field.kind {
        FieldKind::Switch => ("SWITCH", None, None, None, None),
        FieldKind::Number { min, max, unit } => ("NUMBER", Some(*min), Some(*max), unit.clone(), None),
        FieldKind::Choice => ("CHOICE", None, None, None, None),
        FieldKind::Multi => ("MULTI", None, None, None, None),
        FieldKind::Text => ("TEXT", None, None, None, None),
        FieldKind::Path => ("PATH", None, None, None, None),
        FieldKind::Secret(source) => (
            "SECRET",
            None,
            None,
            None,
            source.map(|source| match source {
                SecretSource::Stored => "STORED",
                SecretSource::Environment => "ENVIRONMENT",
            }),
        ),
        FieldKind::Fixed => ("FIXED", None, None, None, None),
    };
    // A secret's value never leaves the backend, whatever a Feature put in its field.
    let value = if matches!(field.kind, FieldKind::Secret(_)) { None } else { field.value.clone() };
    json!({
        "key": field.key,
        "label": field.label,
        "kind": kind,
        "value": value,
        "values": field.values,
        "options": field.options.iter().map(option).collect::<Vec<_>>(),
        "min": min,
        "max": max,
        "unit": unit,
        "secretSource": secret,
        "note": field.note,
        "locked": field.locked,
    })
}

fn action(action: &Action) -> Value {
    json!({
        "id": action.id,
        "argument": action.argument,
        "label": action.label,
        "note": action.note,
        "place": match action.place {
            ActionPlace::Settings => "SETTINGS",
            ActionPlace::Remove => "REMOVE",
        },
        "primary": action.primary,
        "enabled": action.enabled,
        "confirm": action.confirm,
    })
}

pub(super) fn view(view: &FeatureView) -> Value {
    let description = &view.description;
    let state = &view.detail.state;
    json!({
        "id": description.id,
        "name": description.name,
        "summary": description.summary,
        "group": match description.group {
            FeatureGroup::Connectors => "CONNECTORS",
            FeatureGroup::Voice => "VOICE",
            FeatureGroup::Local => "LOCAL",
        },
        "overview": description.overview,
        "icon": description.icon.map(|icon| icon.name),
        "screenshots": description
            .screenshots
            .iter()
            .map(|shot| json!({ "name": shot.name, "caption": shot.caption }))
            .collect::<Vec<_>>(),
        "surfaces": description.surfaces,
        "requires": description.requires,
        "waitingFor": view.waiting_for,
        "reach": description
            .reach
            .iter()
            .map(|reach| json!({ "kind": reach.kind, "text": reach.text }))
            .collect::<Vec<_>>(),
        "crosses": description.crosses,
        "appliesAtRestart": description.applies == Applies::AtRestart,
        "stage": match state.stage {
            Stage::NotInstalled => "NOT_INSTALLED",
            Stage::Installing => "INSTALLING",
            Stage::NotSetUp => "NOT_SET_UP",
            Stage::Ready => "READY",
        },
        "on": state.on,
        "confirmed": state.confirmed,
        "waitsForRestart": state.waits_for_restart,
        "busy": state.busy,
        "status": state.status,
        "statusAt": state.status_at.map(instant),
        "problem": state.problem,
        "fields": view.detail.fields.iter().map(field).collect::<Vec<_>>(),
        "actions": view.detail.actions.iter().map(action).collect::<Vec<_>>(),
    })
}
