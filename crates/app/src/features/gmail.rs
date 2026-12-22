//! Gmail as a Feature (ADR 0022, ADR 0069): the read-only mail Connector. Its switch is a Harness Setting that applies
//! at the next start. The user pastes their Google client and signs in on the page (ADR 0088), or enters an app password
//! (ADR 0089); a client in the environment wins.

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
const ADDRESS: &str = "address";
const APP_PASSWORD: &str = "app_password";

/// The two ways in, each a part of the settings. The user uses one of them.
const GOOGLE_SIGN_IN: &str = "Google sign-in";
const WITH_APP_PASSWORD: &str = "App password";

/// Without a `sign_in`, as in demo mode, the page only shows whether each credential is set. `encrypted`: the database
/// that keeps the credentials is.
pub fn feature(
    harness: Arc<dyn HarnessSettings>,
    sign_in: Option<Arc<dyn ConnectorSignIn>>,
    encrypted: bool,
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
            Reach::new(
                "Access",
                "Google gives more than the assistant uses. The sign-in also allows sending. An app password allows \
                 everything, also sending and deleting for good. The assistant has no tool for either.",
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
        Some(sign_in) => Arc::new(GmailFeature { switch, sign_in, encrypted }),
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
    encrypted: bool,
}

impl GmailFeature {
    async fn on(&self) -> bool {
        self.switch.state(&self.switch.view().await).on
    }

    /// Why the credential cannot be replaced, or removed, now.
    async fn refusal(&self, key: &str, remove: bool) -> Result<Option<Refusal>, StoreError> {
        let (sign_in, on) = (self.sign_in.state()?, self.on().await);
        let mut why = locked(key, &sign_in, on);
        if remove && key == APP_PASSWORD && on && sign_in.app_password {
            why = Some("Switch Gmail off to remove its app password.".into());
        }
        Ok(why.map(|reason| Refusal::Conflict { code: "client-in-use".into(), reason }))
    }
}

fn connected(sign_in: &SignInState) -> bool {
    sign_in.token.is_some() || sign_in.app_password
}

/// Why the credential cannot be entered now. The app password in use can: a new one repairs a refused one.
fn locked(key: &str, sign_in: &SignInState, on: bool) -> Option<String> {
    if sign_in.client == Some(SecretSource::Environment) {
        return Some(
            "Gmail uses GMAIL_CLIENT_ID and GMAIL_CLIENT_SECRET in the environment of the backend. Remove them there to \
             use this."
                .into(),
        );
    }
    let in_use = on && connected(sign_in) && !(key == APP_PASSWORD && sign_in.app_password);
    in_use.then(|| "Switch Gmail off to change this.".into())
}

fn state(mut state: FeatureState, sign_in: &SignInState) -> FeatureState {
    if !connected(sign_in) {
        state.stage = Stage::NotSetUp;
        state.status = Some(match (sign_in.client, sign_in.address) {
            (Some(_), _) => "Needs your permission: connect Gmail.".into(),
            (None, true) => "Needs the app password for your address.".into(),
            (None, false) => {
                "Needs a Google client or an app password. The Overview says how to get one.".into()
            }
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
        } else if sign_in.app_password {
            "Google no longer accepts the app password. Make a new one and enter it under Settings.".into()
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

fn fields(sign_in: &SignInState, on: bool, encrypted: bool) -> Vec<Field> {
    let stored = |set: bool| FieldKind::Secret(set.then_some(SecretSource::Stored));
    let kept = |note: &str| match encrypted {
        true => note.to_string(),
        false => format!("{note} The database is not encrypted, so it is kept there as plain text."),
    };
    let field = |key: &str, label: &str, kind: FieldKind, section: &str| {
        Field::new(key, label, kind).locked(locked(key, sign_in, on)).section(section)
    };
    let mut fields =
        vec![field(CLIENT, "Google client", FieldKind::Secret(sign_in.client), GOOGLE_SIGN_IN).note(kept(
            "Paste the content of the JSON file Google gives you for a \"Desktop app\" client. It takes the place of an \
             app password.",
        ))];
    if let Some(url) = &sign_in.waiting {
        fields.push(
            Field::new("consent", "Give access at Google", FieldKind::Link)
                .value(url.clone())
                .note(
                    "Open it in a browser on the computer that runs the backend. The link works for 5 minutes.",
                )
                .section(GOOGLE_SIGN_IN),
        );
    }
    fields.push(
        field(ADDRESS, "Gmail address", stored(sign_in.address), WITH_APP_PASSWORD)
            .note("Enter it first. A new address needs its own app password."),
    );
    fields.push(field(APP_PASSWORD, "App password", stored(sign_in.app_password), WITH_APP_PASSWORD).note(kept(
        "It is tried with Google before it is kept, and takes the place of a Google client. Whoever has it can read, \
         send and delete all your mail; it cannot be limited. The assistant has no tool to send or delete.",
    )));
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
        let connect = Action::new("connect", label, ActionPlace::Settings).section(GOOGLE_SIGN_IN);
        let next_step = sign_in.waiting.is_none() && (sign_in.token.is_none() || sign_in.refused);
        actions.push(if next_step { connect.primary() } else { connect });
    }
    if sign_in.address || [sign_in.client, sign_in.token].contains(&Some(SecretSource::Stored)) {
        actions.push(
            Action::new("forget", "Forget setup", ActionPlace::Remove)
                .note("Switches it off and removes the credentials from this machine.")
                .confirm(
                    "Forget the setup of Gmail? It is switched off, and its credentials are removed from this machine. To \
                     withdraw the access at Google too, go to myaccount.google.com/permissions, or to \
                     myaccount.google.com/apppasswords for an app password.",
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
            fields: fields(&sign_in, on, self.encrypted),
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
        if ![CLIENT, ADDRESS, APP_PASSWORD].contains(&key) {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if let Some(refusal) = self.refusal(key, false).await? {
            return Ok(Err(refusal));
        }
        let set = match key {
            CLIENT => self.sign_in.set_client(value).await?,
            ADDRESS => self.sign_in.set_address(value).await?,
            _ => self.sign_in.set_app_password(value).await?,
        };
        Ok(set.map_err(|reason| Refusal::Invalid { key: key.into(), reason }))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        if ![CLIENT, ADDRESS, APP_PASSWORD].contains(&key) {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        if let Some(refusal) = self.refusal(key, true).await? {
            return Ok(Err(refusal));
        }
        match key {
            CLIENT => self.sign_in.forget().await?,
            _ => self.sign_in.remove_app_password(key == ADDRESS).await?,
        }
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
