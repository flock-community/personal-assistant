//! Web search as a Feature (ADR 0054, ADR 0069): the SearXNG Connector, with an Approval for every query. Its switch
//! is a Harness Setting that applies at the next start.

use std::sync::Arc;

use pa_application::feature::{Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "web-search";

pub fn feature(harness: Arc<dyn HarnessSettings>) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Web search".into(),
        summary: "Searches the web through your own SearXNG, after an Approval for every query.".into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("web_search/overview.md").into(),
        surfaces: vec!["Web searches in a conversation, each after an Approval".into()],
        menu: Vec::new(),
        requires: Vec::new(),
        reach: vec![Reach::new(
            "Sends",
            "Each query you approve, to SearXNG, which passes it on to the search engines it uses.",
        )],
        crosses: true,
        applies: Applies::AtRestart,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("web_search/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    HarnessFeature::new(description, harness, "connectors.web_search.enabled")
        .fixed("connectors.web_search.url", "SearXNG address")
        .unreachable_when("SearXNG")
}
