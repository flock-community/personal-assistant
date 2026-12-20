//! A Feature whose switch and settings are Harness Settings (ADR 0036, ADR 0069), such as a Connector or a background
//! task of the backend. Its secrets come from the environment: the view says whether each is set and where it comes
//! from, never its value. A Feature with more to show, such as when it last ran, wraps this one.

use std::sync::Arc;

use async_trait::async_trait;

use super::{
    Action, ActionPlace, Feature, FeatureDescription, FeatureDetail, FeatureState, Field, FieldInput,
    FieldKind, Outcome, Refusal, SecretSource, Stage,
};
use crate::harness::{Kind, spec_of};
use crate::port::inbound::{HarnessSave, HarnessSettings, HarnessView};
use crate::port::outbound::StoreError;

/// A Harness Setting shown as a field of the Feature, under its key in `config.toml`.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: Option<&'static str>,
    pub note: Option<&'static str>,
}

impl Setting {
    pub const fn new(key: &'static str, label: &'static str) -> Self {
        Self { key, label, unit: None, note: None }
    }

    #[must_use]
    pub const fn unit(mut self, unit: &'static str) -> Self {
        self.unit = Some(unit);
        self
    }

    #[must_use]
    pub const fn note(mut self, note: &'static str) -> Self {
        self.note = Some(note);
        self
    }
}

/// A secret the Feature needs before it is set up, by the name the Harness view gives it (`SecretStatus::name`).
#[derive(Clone, Copy, Debug)]
pub struct Secret {
    pub key: &'static str,
    pub label: &'static str,
    pub name: &'static str,
}

pub struct HarnessFeature {
    description: FeatureDescription,
    harness: Arc<dyn HarnessSettings>,
    switch: &'static str,
    settings: Vec<Setting>,
    secrets: Vec<Secret>,
    fixed: Vec<(&'static str, &'static str)>,
    /// The start of the line the Harness view gives when the Feature's service does not answer, such as `SearXNG`.
    unreachable: Option<&'static str>,
}

impl HarnessFeature {
    /// # Panics
    /// When `switch` is not a switch of the Harness: a mistake of the build.
    pub fn new(
        description: FeatureDescription,
        harness: Arc<dyn HarnessSettings>,
        switch: &'static str,
    ) -> Self {
        assert!(
            spec_of(switch).is_some_and(|spec| spec.kind == Kind::Switch),
            "{switch} is not a switch of the Harness"
        );
        Self {
            description,
            harness,
            switch,
            settings: Vec::new(),
            secrets: Vec::new(),
            fixed: Vec::new(),
            unreachable: None,
        }
    }

    /// # Panics
    /// When `setting.key` is not a Harness Setting.
    #[must_use]
    pub fn setting(mut self, setting: Setting) -> Self {
        assert!(spec_of(setting.key).is_some(), "{} is not a Harness Setting", setting.key);
        self.settings.push(setting);
        self
    }

    #[must_use]
    pub fn secret(mut self, key: &'static str, label: &'static str, name: &'static str) -> Self {
        self.secrets.push(Secret { key, label, name });
        self
    }

    /// A value of the configuration the client shows and does not change, by its key in the Harness view's `fixed`.
    #[must_use]
    pub fn fixed(mut self, key: &'static str, label: &'static str) -> Self {
        self.fixed.push((key, label));
        self
    }

    #[must_use]
    pub fn unreachable_when(mut self, prefix: &'static str) -> Self {
        self.unreachable = Some(prefix);
        self
    }

    fn on(&self, view: &HarnessView) -> bool {
        view.saved.get(self.switch).as_deref() == Some("true")
    }

    /// The secrets the view says are not set, by their label.
    fn missing<'a>(&'a self, view: &HarnessView) -> Vec<&'a Secret> {
        self.secrets
            .iter()
            .filter(|secret| !view.secrets.iter().any(|status| status.name == secret.name && status.set))
            .collect()
    }

    /// The state from a Harness view: the stage from the secrets, the switch as saved, and whether it waits for a
    /// start of the backend.
    pub fn state(&self, view: &HarnessView) -> FeatureState {
        let missing = self.missing(view);
        let stage = if missing.is_empty() { Stage::Ready } else { Stage::NotSetUp };
        let on = self.on(view);
        let mut state = FeatureState::new(stage, on);
        state.waits_for_restart = view.restart_pending.contains(&self.switch);
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|secret| secret.label).collect();
            state.status = Some(format!("Needs {} in the environment of the backend.", names.join(", ")));
        } else if state.waits_for_restart {
            state.status = Some(if on {
                "Turns on at the next start of the backend.".into()
            } else {
                "Turns off at the next start of the backend.".into()
            });
        }
        if let Some(prefix) = self.unreachable {
            state.problem = view.unreachable.iter().find(|line| line.starts_with(prefix)).cloned();
        }
        state
    }

    /// The fields from a Harness view: the secrets first, then the settings, then the fixed values.
    pub fn fields(&self, view: &HarnessView) -> Vec<Field> {
        let mut fields = Vec::new();
        for secret in &self.secrets {
            let status = view.secrets.iter().find(|status| status.name == secret.name);
            let set = status.is_some_and(|status| status.set);
            let source = status.map_or(secret.name, |status| status.source.as_str());
            fields.push(
                Field::new(secret.key, secret.label, FieldKind::Secret(set.then_some(SecretSource::Environment)))
                    .locked(Some(format!(
                        "Comes from {source} in the environment of the backend. Set it there and start the backend \
                         again."
                    ))),
            );
        }
        for setting in &self.settings {
            let spec = spec_of(setting.key).expect("a Harness Setting");
            let kind = match spec.kind {
                Kind::Switch => FieldKind::Switch,
                Kind::Count | Kind::Number => {
                    #[allow(clippy::cast_possible_truncation)]
                    let (min, max) = (spec.min as i64, spec.max as i64);
                    FieldKind::Number { min, max, unit: setting.unit.map(Into::into) }
                }
                Kind::Text | Kind::Zone | Kind::Choice => FieldKind::Text,
            };
            let mut field = Field::new(setting.key, setting.label, kind)
                .value(view.saved.get(setting.key).unwrap_or_default());
            if let Some(note) = setting.note {
                field = field.note(note);
            }
            fields.push(field);
        }
        for (key, label) in &self.fixed {
            if let Some((_, value)) = view.fixed.iter().find(|(fixed, _)| fixed == key) {
                fields
                    .push(Field::new(key, label, FieldKind::Fixed).value(value.clone().unwrap_or_default()));
            }
        }
        fields
    }

    pub fn actions(&self) -> Vec<Action> {
        if self.settings.is_empty() {
            return Vec::new();
        }
        let name = &self.description.name;
        vec![
            Action::new("forget", "Forget setup", ActionPlace::Remove)
                .note("Switches it off and puts its settings back to the configuration.")
                .confirm(format!(
                    "Forget the setup of {name}? It is switched off and its settings go back to the configuration."
                )),
        ]
    }

    async fn save_harness(&self, values: Vec<(String, String)>) -> Result<Outcome, StoreError> {
        Ok(match self.harness.save(&values).await? {
            HarnessSave::Saved(_) => Ok(()),
            HarnessSave::Invalid(invalid) => {
                Err(Refusal::Invalid { key: invalid.key, reason: invalid.reason })
            }
        })
    }

    /// The Harness view this Feature needs: asks the service whether it answers only when it can be unreachable and
    /// is on, so a page that polls does not wait on a service that is off.
    pub async fn view(&self) -> HarnessView {
        let view = self.harness.settings_view().await;
        if self.unreachable.is_some() && self.on(&view) { self.harness.view().await } else { view }
    }
}

#[async_trait]
impl Feature for HarnessFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let view = self.view().await;
        Ok(FeatureDetail { state: self.state(&view), fields: self.fields(&view), actions: self.actions() })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.save_harness(vec![(self.switch.into(), on.to_string())]).await
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let mut values = Vec::new();
        for input in inputs {
            if !self.settings.iter().any(|setting| setting.key == input.key) {
                return Ok(Err(Refusal::UnknownField(input.key.clone())));
            }
            values.push((input.key.clone(), input.value.clone().unwrap_or_default().trim().to_string()));
        }
        if values.is_empty() {
            return Ok(Ok(()));
        }
        self.save_harness(values).await
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(self.secret_refusal(key)))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(self.secret_refusal(key)))
    }

    async fn act(&self, action: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            "forget" if !self.settings.is_empty() => {
                let defaults = self.harness.settings_view().await.defaults;
                let mut values = vec![(self.switch.to_string(), "false".to_string())];
                for setting in &self.settings {
                    values.push((setting.key.into(), defaults.get(setting.key).unwrap_or_default()));
                }
                self.save_harness(values).await
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

impl HarnessFeature {
    fn secret_refusal(&self, key: &str) -> Refusal {
        match self.secrets.iter().find(|secret| secret.key == key) {
            Some(secret) => Refusal::Conflict {
                code: "secret-from-environment".into(),
                reason: format!("{} comes from the environment of the backend; set it there.", secret.label),
            },
            None => Refusal::UnknownField(key.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::feature::{FeatureGroup, Reach};
    use crate::harness::{Applies, Harness};
    use crate::port::inbound::SecretStatus;
    use crate::settings::Settings;

    struct FakeHarness {
        saved: Mutex<Harness>,
        secrets: Vec<SecretStatus>,
        probed: Mutex<usize>,
    }

    impl FakeHarness {
        fn new(secret_set: bool) -> Arc<Self> {
            Arc::new(Self {
                saved: Mutex::new(Harness::over(Settings::default())),
                secrets: vec![SecretStatus {
                    name: "Calendar address".into(),
                    source: "CALENDAR_ICS_URL".into(),
                    set: secret_set,
                }],
                probed: Mutex::new(0),
            })
        }
    }

    #[async_trait]
    impl HarnessSettings for FakeHarness {
        async fn view(&self) -> HarnessView {
            *self.probed.lock().unwrap() += 1;
            let mut view = self.settings_view().await;
            view.unreachable = vec!["Calendar is not reachable.".into()];
            view
        }

        async fn settings_view(&self) -> HarnessView {
            let saved = self.saved.lock().unwrap().clone();
            HarnessView {
                saved,
                defaults: Harness::over(Settings::default()),
                overridden: Vec::new(),
                restart_pending: Vec::new(),
                fixed: vec![("calendar.where", Some("here".into()))],
                secrets: self.secrets.clone(),
                unreachable: Vec::new(),
            }
        }

        async fn save(&self, values: &[(String, String)]) -> Result<HarnessSave, StoreError> {
            let mut next = self.saved.lock().unwrap().clone();
            for (key, value) in values {
                if let Err(invalid) = next.set(key, value) {
                    return Ok(HarnessSave::Invalid(invalid));
                }
            }
            *self.saved.lock().unwrap() = next;
            Ok(HarnessSave::Saved(Box::new(self.settings_view().await)))
        }

        async fn reset(&self) -> Result<HarnessView, StoreError> {
            Ok(self.settings_view().await)
        }
    }

    fn calendar(harness: &Arc<FakeHarness>) -> HarnessFeature {
        let description = FeatureDescription {
            id: "calendar".into(),
            name: "Calendar".into(),
            summary: String::new(),
            group: FeatureGroup::Connectors,
            overview: String::new(),
            surfaces: Vec::new(),
            menu: Vec::new(),
            requires: Vec::new(),
            reach: vec![Reach::new("Reads", "the calendar")],
            crosses: true,
            applies: Applies::Live,
            icon: None,
            screenshots: Vec::new(),
        };
        HarnessFeature::new(description, harness.clone(), "calendar.enabled")
            .setting(Setting::new("calendar.days", "Days ahead").unit("days"))
            .secret("address", "The calendar address", "Calendar address")
            .fixed("calendar.where", "Where")
            .unreachable_when("Calendar")
    }

    #[tokio::test]
    async fn a_missing_secret_leaves_it_not_set_up_and_says_where_the_secret_comes_from() {
        let harness = FakeHarness::new(false);
        let detail = calendar(&harness).detail().await.unwrap();
        assert_eq!(detail.state.stage, Stage::NotSetUp);
        assert_eq!(
            detail.state.status.as_deref(),
            Some("Needs The calendar address in the environment of the backend.")
        );
        let secret = &detail.fields[0];
        assert_eq!(secret.kind, FieldKind::Secret(None));
        assert!(secret.locked.as_deref().unwrap().contains("CALENDAR_ICS_URL"));
        assert_eq!(secret.value, None);
    }

    #[tokio::test]
    async fn its_fields_are_the_harness_settings_with_their_range_and_the_fixed_values() {
        let harness = FakeHarness::new(true);
        let detail = calendar(&harness).detail().await.unwrap();
        assert_eq!(detail.state.stage, Stage::Ready);
        assert!(detail.state.on);
        assert_eq!(detail.fields[0].kind, FieldKind::Secret(Some(SecretSource::Environment)));
        assert_eq!(detail.fields[1].kind, FieldKind::Number { min: 1, max: 60, unit: Some("days".into()) });
        assert_eq!(detail.fields[1].value.as_deref(), Some("7"));
        assert_eq!(
            (detail.fields[2].kind.clone(), detail.fields[2].value.as_deref()),
            (FieldKind::Fixed, Some("here"))
        );
    }

    #[tokio::test]
    async fn the_switch_and_a_save_set_the_harness_settings_and_a_bad_value_is_refused_by_its_key() {
        let harness = FakeHarness::new(true);
        let feature = calendar(&harness);
        feature.switch(false).await.unwrap().unwrap();
        assert_eq!(harness.saved.lock().unwrap().get("calendar.enabled").as_deref(), Some("false"));

        let input =
            |value: &str| FieldInput { key: "calendar.days".into(), value: Some(value.into()), values: None };
        feature.save(&[input("14")]).await.unwrap().unwrap();
        assert_eq!(harness.saved.lock().unwrap().get("calendar.days").as_deref(), Some("14"));
        assert!(
            matches!(feature.save(&[input("99")]).await.unwrap(), Err(Refusal::Invalid { key, .. }) if key == "calendar.days")
        );
        assert_eq!(
            feature
                .save(&[FieldInput { key: "place.zone".into(), value: Some("UTC".into()), values: None }])
                .await
                .unwrap(),
            Err(Refusal::UnknownField("place.zone".into()))
        );
    }

    #[tokio::test]
    async fn forget_switches_it_off_and_puts_the_settings_back_to_the_configuration() {
        let harness = FakeHarness::new(true);
        let feature = calendar(&harness);
        feature
            .save(&[FieldInput { key: "calendar.days".into(), value: Some("30".into()), values: None }])
            .await
            .unwrap()
            .unwrap();
        feature.act("forget", None).await.unwrap().unwrap();
        let saved = harness.saved.lock().unwrap().clone();
        assert_eq!(
            (saved.get("calendar.enabled").as_deref(), saved.get("calendar.days").as_deref()),
            (Some("false"), Some("7"))
        );
    }

    #[tokio::test]
    async fn a_secret_from_the_environment_is_not_entered_here() {
        let harness = FakeHarness::new(false);
        let refusal = calendar(&harness).set_secret("address", "https://x").await.unwrap().unwrap_err();
        assert!(matches!(refusal, Refusal::Conflict { code, .. } if code == "secret-from-environment"));
    }

    #[tokio::test]
    async fn its_service_is_asked_whether_it_answers_only_while_the_feature_is_on() {
        let harness = FakeHarness::new(true);
        let feature = calendar(&harness);
        assert_eq!(
            feature.detail().await.unwrap().state.problem.as_deref(),
            Some("Calendar is not reachable.")
        );
        assert_eq!(*harness.probed.lock().unwrap(), 1);
        feature.switch(false).await.unwrap().unwrap();
        assert_eq!(feature.detail().await.unwrap().state.problem, None);
        assert_eq!(*harness.probed.lock().unwrap(), 1);
    }
}
