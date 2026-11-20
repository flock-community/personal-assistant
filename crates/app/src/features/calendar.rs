//! The calendar as a Feature (ADR 0023, ADR 0062): read from its secret ICS address, which comes from the environment.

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
        summary: "Reads your coming events from the calendar's secret address, for the Agenda and each conversation."
            .into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("calendar/overview.md").into(),
        surfaces: vec![
            "The Agenda".into(),
            "The coming days in each conversation".into(),
            "The next day in a Round".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new("Reads", "Your events, from the calendar's secret ICS address."),
            Reach::new("Changes", "Nothing."),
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
        .secret("address", "Calendar address", "Calendar address")
        .setting(
            Setting::new("calendar.days", "Days ahead")
                .unit("days")
                .note("How far ahead each conversation sees."),
        )
}
