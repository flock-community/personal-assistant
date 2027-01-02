//! The chief of staff as a Feature (ADR 0084, ADR 0102): it finds what is stuck on a decision of the user and keeps the
//! list of it. The work itself is `MatterService` in the application crate.

use std::sync::Arc;

use pa_application::feature::{
    Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach, Setting,
};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "chief-of-staff";

pub fn feature(harness: Arc<dyn HarnessSettings>) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Chief of staff".into(),
        summary: "Finds what is stuck on a decision of yours and puts it on one list, with options and a \
                  recommendation."
            .into(),
        group: FeatureGroup::Local,
        overview: include_str!("../feature/overview.md").into(),
        surfaces: vec![
            "Decisions in the menu, while it is on".into(),
            "Chat can look up what you decided, while it is on".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new(
                "Local only",
                "Your Tasks, changed Vault notes, their open checkboxes and the next day's calendar go to the model on \
                 this laptop, in the background. What you decided goes to it too, also when you chat.",
            ),
            Reach::new(
                "Reads mail",
                "Only with Read the newest inbox mails on: it asks Gmail for the inbox, and only the sender, subject \
                 and snippet or stored summary reach the model. The whole mail is read when it raises a decision, to check it \
                 for spam and hidden instructions.",
            ),
            Reach::new(
                "Your tasks",
                "An option you pick can change a Task. For a Linked Task that change goes to its Connector, as when \
                 you change it yourself.",
            ),
            Reach::new(
                "Your calendar and draft replies",
                "An option you pick can put an event in a local calendar or save a draft reply. The model on this laptop \
                 writes the message, from the decision or the whole mail. Nothing is sent.",
            ),
        ],
        crosses: false,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("../feature/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    HarnessFeature::new(description, harness, "chief_of_staff.enabled")
        .setting(Setting::new("chief_of_staff.interval_minutes", "Look every").unit("minutes"))
        .setting(
            Setting::new("chief_of_staff.max_open", "Open decisions at most")
                .note("It stops looking for more until you answered one."),
        )
        .setting(
            Setting::new("chief_of_staff.mail", "Read the newest inbox mails")
                .note("Asks Gmail for the inbox in the background."),
        )
}
