//! Mail assist as a Feature (ADR 0038, ADR 0069): summaries, phishing checks and drafts by the local model, kept with
//! a cap and a lifetime. It needs a mailbox: Gmail, or a mail account at another service.

use std::sync::Arc;

use pa_application::feature::{
    Applies, FeatureDescription, FeatureGroup, HarnessFeature, Media, Reach, Setting,
};
use pa_application::port::inbound::HarnessSettings;

pub const ID: &str = "mail-assist";

/// `without_gmail`: another mail account is there, so it works without Gmail.
pub fn feature(harness: Arc<dyn HarnessSettings>, without_gmail: bool) -> HarnessFeature {
    let description = FeatureDescription {
        id: ID.into(),
        name: "Mail assist".into(),
        summary:
            "Summarises a mail, checks it for phishing and drafts a reply, with the model on this laptop."
                .into(),
        group: FeatureGroup::Local,
        overview: include_str!("mail_assist/overview.md").into(),
        surfaces: vec!["Summary, check and draft in the Mail tab".into()],
        requires: if without_gmail { Vec::new() } else { vec![super::gmail::ID.into()] },
        reach: vec![
            Reach::new(
                "Local only",
                "A mail goes to the model on this laptop. Results are kept here, with a cap and a lifetime.",
            ),
            Reach::new(
                "Background",
                "With the prefetch on, new inbox mail is summarised and checked before you open it.",
            ),
        ],
        crosses: false,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("mail_assist/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    };
    HarnessFeature::new(description, harness, "mail_assist.enabled")
        .setting(
            Setting::new("mail_assist.summarize_on_open", "Summarise and check on open")
                .note("Summarise and check a mail when you open it. Off: press the button in the mail."),
        )
        .setting(
            Setting::new("mail_assist.prefetch", "Prefetch")
                .note("Summarise and check new mail in the background, before you open it."),
        )
        .setting(Setting::new("mail_assist.prefetch_every_hours", "Prefetch every").unit("hours"))
        .setting(Setting::new("mail_assist.prefetch_max_mails", "Mails per prefetch").unit("mails"))
        .setting(Setting::new("mail_assist.summary.cap", "Summaries kept").unit("mails"))
        .setting(Setting::new("mail_assist.summary.ttl_days", "Summary lifetime").unit("days"))
        .setting(Setting::new("mail_assist.verdict.cap", "Checks kept").unit("mails"))
        .setting(Setting::new("mail_assist.verdict.ttl_days", "Check lifetime").unit("days"))
        .setting(
            Setting::new("mail_assist.draft.cap", "Drafts kept")
                .unit("mails")
                .note("A new draft over this is refused. No draft is deleted to make room."),
        )
        .setting(Setting::new("mail_assist.draft.ttl_days", "Draft lifetime").unit("days"))
        .setting(Setting::new("mail_assist.wake_minutes", "Wake every").unit("minutes"))
        .setting(Setting::new("mail_assist.sweep_every_hours", "Delete old results every").unit("hours"))
}
