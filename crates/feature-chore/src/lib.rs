//! Look into this as a Feature (ADR 0084, ADR 0100): the user gives a question and the assistant searches the notes and
//! mail for it in the background. The work itself is `ChoreService` in the application crate.

use std::sync::Arc;

use pa_application::feature::{Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "look-into-this";

pub fn feature(harness: Arc<dyn HarnessSettings>) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Look into this".into(),
        summary: "Searches your notes and mail for the answer to a question, and answers with quotes.".into(),
        group: FeatureGroup::Local,
        overview: include_str!("../feature/overview.md").into(),
        surfaces: vec!["Look into this, next to Send in a conversation".into()],
        requires: Vec::new(),
        reach: vec![
            Reach::new(
                "Sends",
                "Its searches, to the mail accounts you tick for that question. Each one is a Disclosure.",
            ),
            Reach::new("Background", "It works on until it has an answer, also after a restart."),
        ],
        crosses: true,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("../feature/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    HarnessFeature::new(description, harness, "chore.enabled")
}
