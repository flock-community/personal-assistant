//! Gmail as a Feature (ADR 0022, ADR 0069): the read-only mail Connector. Its switch is a Harness Setting that applies
//! at the next start; its credentials come from the environment.

use std::sync::Arc;

use pa_application::feature::{Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "gmail";

pub fn feature(harness: Arc<dyn HarnessSettings>) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Gmail".into(),
        summary:
            "Reads your mailbox, read-only: the Mail tab, and a mail the assistant looks up when you ask."
                .into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("gmail/overview.md").into(),
        surfaces: vec![
            "The Mail tab".into(),
            "Mail lookups in a conversation, each after an Approval".into(),
        ],
        menu: Vec::new(),
        requires: Vec::new(),
        reach: vec![
            Reach::new(
                "Reads",
                "Your mailbox at Google: the inbox list, and a mail you open or the assistant looks up.",
            ),
            Reach::new("Changes", "Nothing. It cannot send, delete or change a mail."),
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
    HarnessFeature::new(description, harness, "connectors.gmail.enabled")
        .secret("client_id", "Client id", "Gmail client id")
        .secret("client_secret", "Client secret", "Gmail client secret")
        .secret("refresh_token", "Refresh token", "Gmail refresh token")
}
