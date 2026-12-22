//! Gmail as a Feature (ADR 0022, ADR 0069): the read-only mail Connector. Its switch is a Harness Setting that applies
//! at the next start. The user pastes their Google client and signs in on the page (ADR 0088); credentials in the
//! environment win.

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, HarnessFeature, Media, Outcome, Reach, Refusal, SecretSource, Stage,
};
use pa_application::port::inbound::HarnessSettings;
use pa_application::port::outbound::{ConnectorSignIn, SignInState, StoreError};

pub const ID: &str = "gmail";

const CLIENT: &str = "client";

/// Without a `sign_in`, as in demo mode, the page only shows whether each credential is set.
pub fn feature(
    harness: Arc<dyn HarnessSettings>,
    sign_in: Option<Arc<dyn ConnectorSignIn>>,
) -> Arc<dyn Feature> {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Gmail".into(),
        summary: "Your mailbox: the Mail tab, and a mail the assistant looks up when you ask.".into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("gmail/overview.md").into(),
        surfaces: vec![
            "The Mail tab".into(),
            "Mail lookups in a conversation, each after an Approval".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new(
                "Reads",
                "Your mailbox at Google: the inbox list, and a mail you open or the assistant looks up.",
            ),
            Reach::new(
                "Changes",
                "Labels, archive and spam of a mail, each with your Approval. It cannot send or delete a mail.",
            ),
        ],
        crosses: true,
        applies: Applies::AtRestart,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("gmail/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    let switch = HarnessFeature::new(description, harness, "connectors.gmail.enabled");
    match sign_in {
        Some(sign_in) => Arc::new(GmailFeature { switch, sign_in }),
        None => Arc::new(
            switch
                .secret("client_id", "Client id", "Gmail client id")
                .secret("client_secret", "Client secret", "Gmail client secret")
                .secret("refresh_token", "Refresh token", "Gmail refresh token"),
        ),
    }
}

struct GmailFeature {
    switch: HarnessFeature,
    sign_in: Arc<dyn ConnectorSignIn>,
}

impl GmailFeature {
    async fn on(&self) -> bool {
        self.switch.state(&self.switch.view().await).on
    }

    /// Why the client cannot be replaced or removed now.
    async fn client_refusal(&self) -> Result<Option<Refusal>, StoreError> {
        let locked = client_locked(&self.sign_in.state()?, self.on().await);
        Ok(locked.map(|reason| Refusal::Conflict { code: "client-in-use".into(), reason }))
    }
}

fn client_locked(sign_in: &SignInState, on: bool) -> Option<String> {
    match sign_in.client {
        Some(SecretSource::Environment) => Some(
            "Comes from GMAIL_CLIENT_ID and GMAIL_CLIENT_SECRET in the environment of the backend.".into(),
        ),
        Some(SecretSource::Stored) if on && sign_in.token.is_some() => {
            Some("Switch Gmail off to use another client.".into())
        }
        _ => None,
    }
}

fn state(mut state: FeatureState, sign_in: &SignInState) -> FeatureState {
    if sign_in.client.is_none() || sign_in.token.is_none() {
        state.stage = Stage::NotSetUp;
        state.status = Some(match sign_in.client {
            None => "Needs your Google client. The Overview says how to get one.".into(),
            Some(_) => "Needs your permission: connect Gmail.".into(),
        });
    }
    if sign_in.waiting.is_some() {
        state.busy = true;
        state.status = Some("Waits for you to give access at Google. The link is under Settings.".into());
    }
    if sign_in.refused {
        state.problem = Some(if sign_in.token == Some(SecretSource::Environment) {
            "Google no longer accepts the refresh token. It comes from GMAIL_REFRESH_TOKEN in the environment of the \
             backend: remove it there, start the backend again, and connect Gmail here."
                .into()
        } else {
            "Google no longer accepts the sign-in. Connect Gmail again.".into()
        });
    }
    if let Some(why) = &sign_in.problem {
        if sign_in.token.is_some() && !sign_in.refused {
            state.status =
                Some(format!("The last try to connect again stopped: {why}. The earlier sign-in stays."));
        } else {
            state.problem = Some(format!("Gmail was not connected: {why}."));
        }
    }
    state
}

fn fields(sign_in: &SignInState, on: bool) -> Vec<Field> {
    let mut fields = vec![
        Field::new(CLIENT, "Google client", FieldKind::Secret(sign_in.client))
            .note("Paste the content of the JSON file Google gives you for a \"Desktop app\" client.")
            .locked(client_locked(sign_in, on)),
    ];
    if let Some(url) = &sign_in.waiting {
        fields.push(Field::new("consent", "Give access at Google", FieldKind::Link).value(url.clone()).note(
            "Open it in a browser on the computer that runs the backend. The link works for 5 minutes.",
        ));
    }
    fields
}

fn actions(sign_in: &SignInState) -> Vec<Action> {
    let mut actions = Vec::new();
    if sign_in.client.is_some() && sign_in.token != Some(SecretSource::Environment) {
        let label = match (&sign_in.waiting, sign_in.token) {
            (Some(_), _) => "Get a new link",
            (None, Some(_)) => "Connect again",
            (None, None) => "Connect Gmail",
        };
        let connect = Action::new("connect", label, ActionPlace::Settings);
        let next_step = sign_in.waiting.is_none() && (sign_in.token.is_none() || sign_in.refused);
        actions.push(if next_step { connect.primary() } else { connect });
    }
    if [sign_in.client, sign_in.token].contains(&Some(SecretSource::Stored)) {
        actions.push(
            Action::new("forget", "Forget setup", ActionPlace::Remove)
                .note("Switches it off and removes the Google client and the sign-in from this machine.")
                .confirm(
                    "Forget the setup of Gmail? It is switched off, and the Google client and the sign-in are removed \
                     from this machine. To withdraw the access at Google too, go to myaccount.google.com/permissions.",
                ),
        );
    }
    actions
}

#[async_trait]
impl Feature for GmailFeature {
    fn description(&self) -> &FeatureDescription {
        self.switch.description()
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let switch = self.switch.state(&self.switch.view().await);
        let sign_in = self.sign_in.state()?;
        let on = switch.on;
        Ok(FeatureDetail {
            state: state(switch, &sign_in),
            fields: fields(&sign_in, on),
            actions: actions(&sign_in),
        })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.switch.switch(on).await
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        self.switch.save(inputs).await
    }

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError> {
        if key != CLIENT {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if let Some(refusal) = self.client_refusal().await? {
            return Ok(Err(refusal));
        }
        let set = self.sign_in.set_client(value).await?;
        Ok(set.map_err(|reason| Refusal::Invalid { key: key.into(), reason }))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        if key != CLIENT {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if let Some(refusal) = self.client_refusal().await? {
            return Ok(Err(refusal));
        }
        self.sign_in.forget().await?;
        Ok(Ok(()))
    }

    async fn act(&self, action: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            "connect" => {
                let offered = actions(&self.sign_in.state()?).iter().any(|offered| offered.id == action);
                if !offered {
                    return Ok(Err(Refusal::NotReady("Enter your Google client first.".into())));
                }
                Ok(self.sign_in.start().await.map_err(|e| Refusal::Conflict {
                    code: "sign-in-failed".into(),
                    reason: format!("{}.", e.0),
                }))
            }
            "forget" => {
                let switched = self.switch.switch(false).await?;
                if switched.is_ok() {
                    self.sign_in.forget().await?;
                }
                Ok(switched)
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}
