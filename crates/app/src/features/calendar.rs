//! The calendar as a Feature (ADR 0023, ADR 0069, ADR 0077, ADR 0095): the Calendars, and the ICS addresses the user adds.

use std::sync::Arc;

use pa_application::feature::{
    Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach, Setting,
};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "calendar";

pub fn feature(harness: Arc<dyn HarnessSettings>) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Calendar".into(),
        summary: "Your own calendars, and a read-only calendar for each secret ICS address you add.".into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("calendar/overview.md").into(),
        surfaces: vec![
            "The Calendar tab".into(),
            "The Agenda".into(),
            "The coming days in each conversation, and tools to change your own calendars".into(),
            "The next day in Latest developments".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new("Reads", "Your events, from each secret ICS address you add."),
            Reach::new("Changes", "Nothing at an address: an ICS calendar is read only."),
        ],
        crosses: true,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("calendar/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    HarnessFeature::new(description, harness, "calendar.enabled")
        .setting(
            Setting::new("calendar.days", "Days ahead")
                .unit("days")
                .note("How far ahead each conversation sees."),
        )
        .setting(Setting::new("calendar.create_events", "The assistant creates events").note(
            "In your own calendars, when you ask for it. It asks for your approval first while it reads an ICS \
             calendar or other outside content.",
        ))
        .setting(
            Setting::new("calendar.change_events", "The assistant changes events")
                .note("As for creating, for events in your own calendars."),
        )
        .setting(
            Setting::new("calendar.delete_events", "The assistant deletes events")
                .note("As for creating, for events in your own calendars. A deleted event is gone."),
        )
}
