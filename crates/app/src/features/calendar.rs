//! The calendar as a Feature (ADR 0023, ADR 0069, ADR 0076): the Calendars, and the ICS addresses the user adds.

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
        summary: "Your calendars, and the calendars read from secret ICS addresses, for the Agenda and each conversation."
            .into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("calendar/overview.md").into(),
        surfaces: vec![
            "The Agenda".into(),
            "The coming days in each conversation".into(),
            "The next day in Latest developments".into(),
        ],
        menu: Vec::new(),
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
    HarnessFeature::new(description, harness, "calendar.enabled").setting(
        Setting::new("calendar.days", "Days ahead")
            .unit("days")
            .note("How far ahead each conversation sees."),
    )
}
