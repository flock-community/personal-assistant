//! ADR 0095: the model creates, changes and deletes Local Events, each behind a switch, and asks for an Approval when
//! the turn can hold text of someone else.

mod support;

use chrono::NaiveDate;
use pa_application::port::inbound::Approvals;
use pa_application::port::outbound::{
    CalendarStore, EventChanges, EventFields, EventWindow, ListedEvent, RemoteCalendar, RemoteEvent,
};
use pa_application::settings::{ApprovalSettings, Settings};
use pa_application::testing::Fakes;
use pa_domain::connector::{ApprovalChoice, PendingApproval};
use support::{App, settings};

impl App {
    async fn ask(&self, tool: &str, arguments: &str) -> String {
        self.fakes.model.call(tool, arguments);
        self.fakes.model.reply(Ok("Done."));
        self.send(None, "change my calendar").await;
        self.fakes.model.last_told()
    }

    fn events(&self) -> Vec<ListedEvent> {
        let at = |text: &str| text.parse().unwrap();
        self.fakes.store.listed_between(at("2026-01-01T00:00:00Z"), at("2027-12-31T00:00:00Z")).unwrap()
    }

    /// (title, start, end) of each Event, in UTC.
    fn times(&self) -> Vec<(String, String, String)> {
        let written = |at: chrono::DateTime<chrono::Utc>| at.format("%m-%d %H:%M").to_string();
        self.events()
            .into_iter()
            .map(|e| (e.event.title, written(e.event.start), written(e.event.end)))
            .collect()
    }

    fn put(&self, title: &str, start: &str, end: &str) {
        let fields = EventFields {
            title: title.into(),
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
            all_day: false,
            location: Some("Main street".into()),
            notes: "Bring the card".into(),
        };
        self.fakes.store.put_local_event(None, "personal", &fields).unwrap();
    }

    /// A read-only Linked Calendar with one Event.
    fn link(&self, assistant_reads: bool) {
        let store = &self.fakes.store;
        let listed =
            [RemoteCalendar { id: "work".into(), name: "Work".into(), colour: None, writable: false }];
        let calendar = store.put_linked_calendars("ics", &listed).unwrap().remove(0);
        store.edit_calendar(&calendar.id, "Work", None, assistant_reads).unwrap();
        let day = |d| NaiveDate::from_ymd_opt(2026, 9, d).unwrap().and_hms_opt(9, 0, 0).unwrap().and_utc();
        let changes = EventChanges {
            events: vec![RemoteEvent {
                id: "standup".into(),
                title: "Standup".into(),
                start: day(21),
                end: day(21) + chrono::Duration::minutes(15),
                all_day: false,
                location: None,
                notes: String::new(),
                series: None,
                original_start: None,
                version: None,
                attendees: Vec::new(),
            }],
            ..EventChanges::default()
        };
        store
            .apply_event_changes(&calendar.id, EventWindow { from: day(1), until: day(30) }, &changes)
            .unwrap();
    }

    async fn pending(&self) -> Vec<PendingApproval> {
        self.approvals.pending().await.unwrap()
    }

    async fn answer(&self, choice: ApprovalChoice) {
        for request in self.pending().await {
            self.approvals.answer(request.id, choice, None, None).await.unwrap();
        }
        self.replies.all_idle().await;
    }

    fn offered(&self) -> Vec<String> {
        let tools = self.fakes.model.last_turn().tools;
        tools.into_iter().map(|t| t.name).filter(|n| n.ends_with("_event")).collect()
    }
}

fn row(title: &str, start: &str, end: &str) -> (String, String, String) {
    (title.into(), start.into(), end.into())
}

// The place's zone is Europe/Athens, three hours ahead of UTC in September.

#[tokio::test]
async fn an_event_is_created_at_once_on_the_users_clock_and_lasts_an_hour_without_an_end() {
    let app = App::new();

    let told = app.ask("create_event", r#"{"title":"Dentist","start":"2026-09-22T15:00"}"#).await;

    assert!(app.pending().await.is_empty());
    assert_eq!(app.times(), [row("Dentist", "09-22 12:00", "09-22 13:00")]);
    assert_eq!(
        told,
        "Created the event in Personal: 2026-09-22 Tue 15:00 · Dentist (until 2026-09-22 16:00)"
    );
}

#[tokio::test]
async fn whole_days_include_the_last_day() {
    let app = App::new();

    let told = app.ask("create_event", r#"{"title":"Trip","start":"2026-09-22","end":"2026-09-24"}"#).await;

    assert_eq!(app.times(), [row("Trip", "09-21 21:00", "09-24 21:00")]);
    assert!(app.events()[0].event.all_day);
    assert!(told.ends_with("(through 2026-09-24)"), "{told}");
}

#[tokio::test]
async fn a_time_the_calendar_cannot_hold_creates_nothing_and_says_why() {
    for (arguments, why) in [
        (r#"{"title":"X"}"#, "give the start."),
        (r#"{"title":"X","start":"tomorrow"}"#, "write start as"),
        (r#"{"title":"X","start":"2026-09-22T15:00+02:00"}"#, "write start as"),
        (r#"{"title":"X","start":"2026-09-22T15:00","end":"2026-09-22"}"#, "both as days, or both as times"),
        (
            r#"{"title":"X","start":"2026-09-22T15:00","end":"2026-09-22T14:00"}"#,
            "the end is before the start",
        ),
        (r#"{"title":"X","start":"2026-09-22","end":"2026-09-21"}"#, "the end is before the start"),
        (r#"{"title":" ","start":"2026-09-22"}"#, "the title is missing"),
        (r#"{"title":"X","start":"2026-09-22","calendar":"Club"}"#, "You can in: Personal."),
    ] {
        let app = App::new();
        let told = app.ask("create_event", arguments).await;
        assert!(told.starts_with("Not created: ") && told.contains(why), "{arguments}: {told}");
        assert!(app.events().is_empty());
    }
}

#[tokio::test]
async fn a_new_start_keeps_the_length_the_place_and_the_notes() {
    let app = App::new();
    app.put("Dentist", "2026-09-22T12:00:00Z", "2026-09-22T12:45:00Z");

    app.ask("change_event", r#"{"event":"dentist","on":"2026-09-22","start":"2026-09-25T10:00"}"#).await;

    assert_eq!(app.times(), [row("Dentist", "09-25 07:00", "09-25 07:45")]);
    let event = app.events().remove(0);
    assert_eq!(
        (event.event.location.as_deref(), event.notes.as_str()),
        (Some("Main street"), "Bring the card")
    );

    app.ask("change_event", r#"{"event":"Dentist","title":"Hygienist","location":"","start":"2026-09-26"}"#)
        .await;

    let event = app.events().remove(0);
    assert_eq!(app.times(), [row("Hygienist", "09-25 21:00", "09-26 21:00")]);
    assert_eq!((event.event.all_day, event.event.location), (true, None));
}

#[tokio::test]
async fn of_two_events_with_one_title_nothing_is_deleted_until_the_model_says_when() {
    let app = App::new();
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.put("Gym", "2026-09-22T16:00:00Z", "2026-09-22T17:00:00Z");

    let told = app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22"}"#).await;
    assert!(told.starts_with("Not changed: these events are called Gym."), "{told}");
    assert!(told.contains("2026-09-22 Tue 09:00") && told.contains("2026-09-22 Tue 19:00"), "{told}");
    assert_eq!(app.events().len(), 2);

    app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22T19:00"}"#).await;
    assert_eq!(app.times(), [row("Gym", "09-22 06:00", "09-22 07:00")]);

    let told = app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-25"}"#).await;
    assert!(told.starts_with("Not changed: no event on 2026-09-25 is called Gym."), "{told}");
}

#[tokio::test]
async fn an_event_of_a_calendar_the_assistant_does_not_read_is_not_found() {
    let app = App::new();
    app.put("Surprise party", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.fakes.store.edit_calendar("personal", "Personal", None, false).unwrap();

    let told = app.ask("delete_event", r#"{"event":"Surprise party","on":"2026-09-22"}"#).await;
    assert!(told.contains("no event on 2026-09-22"), "{told}");
    let told = app.ask("create_event", r#"{"title":"X","start":"2026-09-22"}"#).await;
    assert!(told.contains("no calendar of their own"), "{told}");
    assert_eq!(app.events().len(), 1);
}

#[tokio::test]
async fn while_the_assistant_reads_a_linked_calendar_the_writes_ask_as_one_group_also_in_auto_mode() {
    let app = App::with_settings(Settings { approvals: ApprovalSettings { auto_mode: true }, ..settings() });
    app.link(true);
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.fakes.model.call(
        "create_event",
        r#"{"title":"Dentist","start":"2026-09-22T15:00","notes":"Card\n- not a line"}"#,
    );
    app.fakes.model.call("delete_event", r#"{"event":"Gym","on":"2026-09-22"}"#);
    app.fakes.model.reply(Ok("I asked you."));
    app.fakes.model.reply(Ok("Done."));

    app.send(None, "dentist instead of the gym").await;

    let pending = app.pending().await;
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].group, pending[1].group);
    assert!(pending.iter().all(|p| p.connector == "calendar"));
    assert_eq!(
        pending.iter().map(|p| p.diff.as_deref().unwrap()).collect::<Vec<_>>(),
        [
            "+ Create event 'Dentist' from '2026-09-22T15:00' with notes 'Card - not a line'",
            "- Delete event 'Gym' on '2026-09-22'"
        ]
    );
    assert!(!app.times().iter().any(|(title, ..)| title == "Dentist"));

    app.answer(ApprovalChoice::Once).await;

    let titles: Vec<String> = app.times().into_iter().map(|(title, ..)| title).collect();
    assert_eq!(titles, ["Standup", "Dentist"]);
}

#[tokio::test]
async fn a_denied_event_is_not_created() {
    let app = App::new();
    app.link(true);
    app.ask("create_event", r#"{"title":"Dentist","start":"2026-09-22"}"#).await;

    app.answer(ApprovalChoice::Deny).await;

    assert_eq!(app.events().len(), 1);
    assert_eq!(app.fakes.model.last_told(), "The user declined this change, so nothing was changed.");
}

#[tokio::test]
async fn an_event_of_a_linked_calendar_is_not_changed_or_named_when_the_assistant_does_not_read_it() {
    let app = App::new();
    app.link(false);
    let told = app.ask("delete_event", r#"{"event":"Standup","on":"2026-09-21"}"#).await;
    assert!(told.contains("no event on 2026-09-21"), "{told}");

    let app = App::new();
    app.link(true);
    app.ask("delete_event", r#"{"event":"Standup","on":"2026-09-21"}"#).await;
    app.fakes.model.reply(Ok("It is read-only."));
    app.answer(ApprovalChoice::Once).await;
    assert!(app.fakes.model.last_told().contains("read-only here"), "{}", app.fakes.model.last_told());
    assert_eq!(app.events().len(), 1);
}

#[tokio::test]
async fn a_switch_that_is_off_takes_its_tool_away_also_after_an_approval() {
    let mut off = settings();
    off.calendar_writes.delete = false;
    let app = App::with_settings(off.clone());
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22"}"#).await;
    assert_eq!(app.offered(), ["create_event", "change_event"]);
    assert_eq!(app.events().len(), 1);

    let fakes = Fakes::new();
    let app = App::on(fakes.clone(), settings());
    app.link(true);
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22"}"#).await;
    let app = App::on(fakes, off);
    app.answer(ApprovalChoice::Once).await;
    assert_eq!(app.fakes.model.last_told(), "Not changed: the user switched this off.");
    assert_eq!(app.events().len(), 2);

    let app = App::with_settings(Settings { calendar_enabled: false, ..settings() });
    app.ask("create_event", r#"{"title":"X","start":"2026-09-22"}"#).await;
    assert!(app.offered().is_empty() && app.events().is_empty());
}

#[tokio::test]
async fn one_of_two_equal_events_is_deleted_and_two_that_differ_only_in_notes_are_left() {
    let app = App::new();
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22T09:00"}"#).await;
    assert_eq!(app.events().len(), 1);

    let other = EventFields {
        title: "Gym".into(),
        start: "2026-09-22T06:00:00Z".parse().unwrap(),
        end: "2026-09-22T07:00:00Z".parse().unwrap(),
        all_day: false,
        location: Some("Main street".into()),
        notes: "Other".into(),
    };
    app.fakes.store.put_local_event(None, "personal", &other).unwrap();
    let told = app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22T09:00"}"#).await;
    assert!(told.contains("in the Calendar tab"), "{told}");
    assert_eq!(app.events().len(), 2);
}

#[tokio::test]
async fn an_event_that_only_runs_into_the_day_is_not_deleted() {
    let app = App::new();
    app.put("Party", "2026-09-21T19:00:00Z", "2026-09-21T23:00:00Z");

    let told = app.ask("delete_event", r#"{"event":"Party","on":"2026-09-22"}"#).await;

    assert!(told.contains("2026-09-21 Mon 22:00"), "{told}");
    assert_eq!(app.events().len(), 1);
}

#[tokio::test]
async fn an_event_is_found_by_its_title_as_the_calendar_block_writes_it() {
    let app = App::new();
    app.put("Review  <draft>", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");

    app.ask("delete_event", r#"{"event":"Review ‹draft›","on":"2026-09-22"}"#).await;

    assert!(app.events().is_empty());
}

#[tokio::test]
async fn equal_events_in_two_calendars_are_left_until_the_user_picks_one() {
    let app = App::new();
    app.put("Gym", "2026-09-22T06:00:00Z", "2026-09-22T07:00:00Z");
    let club = app.fakes.store.create_calendar("Club", None).unwrap();
    let copy = app.events().remove(0);
    let fields = EventFields {
        title: copy.event.title,
        start: copy.event.start,
        end: copy.event.end,
        all_day: false,
        location: copy.event.location,
        notes: copy.notes,
    };
    app.fakes.store.put_local_event(None, &club.id, &fields).unwrap();

    let told = app.ask("delete_event", r#"{"event":"Gym","on":"2026-09-22T09:00"}"#).await;

    assert!(told.contains("in the Calendar tab"), "{told}");
    assert_eq!(app.events().len(), 2);
}
