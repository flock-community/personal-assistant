//! The routes of the Features page (ADR 0069) and their wire, as `session.ws` declares them.

use pa_application::feature::{
    Action, ActionPlace, Applies, FeatureChange, FeatureGroup, FeatureView, Field, FieldInput, FieldKind,
    FieldOption, Question, Refusal, SecretSource, Stage,
};
use pa_contract::endpoint as api;
use pa_contract::model as wire;
use pa_contract::model::feature_action_place::FeatureActionPlace;
use pa_contract::model::feature_field_kind::FeatureFieldKind;
use pa_contract::model::feature_group::FeatureGroup as WireGroup;
use pa_contract::model::feature_problem::FeatureProblem;
use pa_contract::model::feature_secret::FeatureSecret;
use pa_contract::model::feature_stage::FeatureStage;
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::response::{IntoResponse, Response};
use topcoat::router::{HeaderValue, StatusCode, route};

use super::dto::instant;
use super::inbound;
use super::wire::{Answer, In, Out, problem};

fn not_found<A: Answer>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "feature-not-found", None)
}

/// Every Feature of the build, in the order it lists them.
#[route(GET "/features")]
pub(super) async fn get_features(
    cx: &Cx,
    _: In<api::get_features::Request>,
) -> Result<Out<api::get_features::Response>> {
    let listed = inbound(cx).features.list().await?;
    Ok(Out(api::get_features::Response200::new(listed.iter().map(view).collect()).into()))
}

#[route(GET "/features/{id}")]
pub(super) async fn get_feature(
    cx: &Cx,
    In(request): In<api::get_feature::Request>,
) -> Result<Out<api::get_feature::Response>> {
    Ok(Out(match inbound(cx).features.get(&request.path.id).await? {
        Some(found) => api::get_feature::Response200::new(view(&found)).into(),
        None => not_found()?,
    }))
}

#[route(POST "/features/{id}/switch")]
pub(super) async fn switch_feature(
    cx: &Cx,
    In(request): In<api::switch_feature::Request>,
) -> Result<Out<api::switch_feature::Response>> {
    let body = request.body;
    let switched =
        inbound(cx).features.switch(&request.path.id, body.on, body.confirmed.unwrap_or_default()).await?;
    changed(
        switched,
        |found| api::switch_feature::Response200::new(found).into(),
        |refused| api::switch_feature::Response409::new(refused).into(),
    )
}

#[route(PUT "/features/{id}/settings")]
pub(super) async fn save_feature_settings(
    cx: &Cx,
    In(request): In<api::save_feature_settings::Request>,
) -> Result<Out<api::save_feature_settings::Response>> {
    let inputs: Vec<FieldInput> = request
        .body
        .values
        .into_iter()
        .map(|input| FieldInput {
            key: input.key,
            value: input.value,
            values: Some(input.values.unwrap_or_default()),
        })
        .collect();
    let saved = inbound(cx).features.save(&request.path.id, &inputs).await?;
    changed(
        saved,
        |found| api::save_feature_settings::Response200::new(found).into(),
        |refused| api::save_feature_settings::Response409::new(refused).into(),
    )
}

/// The generated body derives Debug, so it is taken apart where it is read and never held whole.
#[route(PUT "/features/{id}/secrets/{key}")]
pub(super) async fn set_feature_secret(
    cx: &Cx,
    In(api::set_feature_secret::Request { path, body: FeatureSecret { value }, .. }): In<
        api::set_feature_secret::Request,
    >,
) -> Result<Out<api::set_feature_secret::Response>> {
    let set = inbound(cx).features.set_secret(&path.id, &path.key, &value).await?;
    changed(
        set,
        |found| api::set_feature_secret::Response200::new(found).into(),
        |refused| api::set_feature_secret::Response409::new(refused).into(),
    )
}

#[route(DELETE "/features/{id}/secrets/{key}")]
pub(super) async fn remove_feature_secret(
    cx: &Cx,
    In(request): In<api::remove_feature_secret::Request>,
) -> Result<Out<api::remove_feature_secret::Response>> {
    let removed = inbound(cx).features.remove_secret(&request.path.id, &request.path.key).await?;
    changed(
        removed,
        |found| api::remove_feature_secret::Response200::new(found).into(),
        |refused| api::remove_feature_secret::Response409::new(refused).into(),
    )
}

#[route(POST "/features/{id}/actions/{action}")]
pub(super) async fn run_feature_action(
    cx: &Cx,
    In(request): In<api::run_feature_action::Request>,
) -> Result<Out<api::run_feature_action::Response>> {
    let path = request.path;
    let acted = inbound(cx).features.act(&path.id, &path.action, request.body.argument.as_deref()).await?;
    changed(
        acted,
        |found| api::run_feature_action::Response200::new(found).into(),
        |refused| api::run_feature_action::Response409::new(refused).into(),
    )
}

/// The icon or a screenshot the build carries for a Feature, with its type. It is cached for an hour and never sniffed.
#[route(GET "/features/{id}/media/{name}")]
pub(super) async fn get_feature_media(
    cx: &Cx,
    In(request): In<api::get_feature_media::Request>,
) -> Result<Response> {
    let answer = match inbound(cx).features.media(&request.path.id, &request.path.name) {
        Some(media) => {
            api::get_feature_media::Response200::new(media.content_type.to_string(), media.bytes.to_vec())
                .into()
        }
        None => problem(StatusCode::NOT_FOUND, "not-found", None)?,
    };
    let mut response = Out::<api::get_feature_media::Response>(answer).into_response(cx)?;
    if response.status() == StatusCode::OK {
        for (name, value) in [("Cache-Control", "max-age=3600"), ("X-Content-Type-Options", "nosniff")] {
            response.headers_mut().insert(name, HeaderValue::from_static(value));
        }
    }
    Ok(response)
}

/// A change's answer: the view, 404 for an unknown Feature, 409 with the FeatureProblem of a refusal, or the Problem of
/// a value the Feature refuses.
fn changed<A: Answer>(
    change: FeatureChange,
    changed: impl FnOnce(wire::feature_view::FeatureView) -> A,
    conflict: impl FnOnce(FeatureProblem) -> A,
) -> Result<Out<A>> {
    let refused = |code: &str, description: Option<String>, question: Option<&Question>| {
        conflict(FeatureProblem {
            code: code.to_string(),
            description,
            question: question.map(|question| wire::feature_question::FeatureQuestion {
                key: question.key.clone(),
                text: question.text.clone(),
                options: question.options.iter().map(option).collect(),
            }),
        })
    };
    Ok(Out(match change {
        FeatureChange::Changed(found) => changed(view(&found)),
        FeatureChange::Unknown => not_found()?,
        FeatureChange::Refused(refusal) => match refusal {
            Refusal::NotReady(why) => refused("not-ready", Some(why), None),
            Refusal::ConfirmNeeded => refused("confirm-needed", None, None),
            Refusal::Requires(names) => refused("requires", Some(names.join(", ")), None),
            Refusal::Conflict { code, reason } => refused(&code, Some(reason), None),
            Refusal::Question(question) => refused("question", Some(question.text.clone()), Some(&question)),
            Refusal::Invalid { key, reason } => {
                problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(format!("{key}: {reason}")))?
            }
            Refusal::UnknownField(key) => {
                problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(format!("{key}: unknown")))?
            }
            Refusal::UnknownAction => problem(StatusCode::NOT_FOUND, "unknown-action", None)?,
        },
    }))
}

fn option(option: &FieldOption) -> wire::feature_field_option::FeatureFieldOption {
    wire::feature_field_option::FeatureFieldOption {
        value: option.value.clone(),
        label: option.label.clone(),
        meta: option.meta.clone(),
        note: option.note.clone(),
    }
}

fn field(field: &Field) -> wire::feature_field::FeatureField {
    let (kind, min, max, unit, secret) = match &field.kind {
        FieldKind::Switch => (FeatureFieldKind::SWITCH, None, None, None, None),
        FieldKind::Number { min, max, unit } => {
            (FeatureFieldKind::NUMBER, Some(*min), Some(*max), unit.clone(), None)
        }
        FieldKind::Choice => (FeatureFieldKind::CHOICE, None, None, None, None),
        FieldKind::Multi => (FeatureFieldKind::MULTI, None, None, None, None),
        FieldKind::Text => (FeatureFieldKind::TEXT, None, None, None, None),
        FieldKind::LongText => (FeatureFieldKind::LONGTEXT, None, None, None, None),
        FieldKind::Path => (FeatureFieldKind::PATH, None, None, None, None),
        FieldKind::Secret(source) => (
            FeatureFieldKind::SECRET,
            None,
            None,
            None,
            source.map(|source| match source {
                SecretSource::Stored => "STORED".to_string(),
                SecretSource::Environment => "ENVIRONMENT".to_string(),
            }),
        ),
        FieldKind::Fixed => (FeatureFieldKind::FIXED, None, None, None, None),
        FieldKind::Prose => (FeatureFieldKind::PROSE, None, None, None, None),
        FieldKind::Link => (FeatureFieldKind::LINK, None, None, None, None),
    };
    // A secret's value never leaves the backend, whatever a Feature put in its field.
    let value = if matches!(field.kind, FieldKind::Secret(_)) { None } else { field.value.clone() };
    wire::feature_field::FeatureField {
        key: field.key.clone(),
        label: field.label.clone(),
        kind,
        value,
        values: field.values.clone(),
        options: field.options.iter().map(option).collect(),
        min,
        max,
        unit,
        secret_source: secret,
        note: field.note.clone(),
        locked: field.locked.clone(),
        section: field.section.clone(),
        shown_when: field.shown_when.as_ref().map(|(key, values)| {
            wire::feature_field_condition::FeatureFieldCondition { key: key.clone(), values: values.clone() }
        }),
    }
}

fn action(action: &Action) -> wire::feature_action::FeatureAction {
    wire::feature_action::FeatureAction {
        id: action.id.clone(),
        argument: action.argument.clone(),
        label: action.label.clone(),
        note: action.note.clone(),
        place: match action.place {
            ActionPlace::Settings => FeatureActionPlace::SETTINGS,
            ActionPlace::Remove => FeatureActionPlace::REMOVE,
        },
        primary: action.primary,
        enabled: action.enabled,
        confirm: action.confirm.clone(),
        section: action.section.clone(),
    }
}

pub(super) fn view(view: &FeatureView) -> wire::feature_view::FeatureView {
    let description = &view.description;
    let state = &view.detail.state;
    wire::feature_view::FeatureView {
        id: description.id.clone(),
        name: description.name.clone(),
        summary: description.summary.clone(),
        group: match description.group {
            FeatureGroup::Connectors => WireGroup::CONNECTORS,
            FeatureGroup::Voice => WireGroup::VOICE,
            FeatureGroup::Local => WireGroup::LOCAL,
        },
        overview: description.overview.clone(),
        icon: description.icon.as_ref().map(|icon| icon.name.to_string()),
        screenshots: description
            .screenshots
            .iter()
            .map(|shot| wire::feature_media::FeatureMedia {
                name: shot.name.to_string(),
                caption: shot.caption.to_string(),
            })
            .collect(),
        surfaces: description.surfaces.clone(),
        requires: description.requires.clone(),
        waiting_for: view.waiting_for.clone(),
        reach: description
            .reach
            .iter()
            .map(|reach| wire::feature_reach::FeatureReach {
                kind: reach.kind.to_string(),
                text: reach.text.to_string(),
            })
            .collect(),
        crosses: description.crosses,
        applies_at_restart: description.applies == Applies::AtRestart,
        stage: match state.stage {
            Stage::NotInstalled => FeatureStage::NOTINSTALLED,
            Stage::Installing => FeatureStage::INSTALLING,
            Stage::NotSetUp => FeatureStage::NOTSETUP,
            Stage::Ready => FeatureStage::READY,
        },
        on: state.on,
        confirmed: state.confirmed,
        waits_for_restart: state.waits_for_restart,
        busy: state.busy,
        status: state.status.clone(),
        status_at: state.status_at.map(|at| wire::instant::Instant { value: instant(at) }),
        problem: state.problem.clone(),
        fields: view.detail.fields.iter().map(field).collect(),
        actions: view.detail.actions.iter().map(action).collect(),
    }
}
