use chrono::{DateTime, Utc};
use pa_domain::model::{Message, MessageId, Session, SessionId, UserMessage};
use pa_domain::modes::{InvalidMode, Mode, ModeCatalog, ModeDefinition, ModeId};

fn at() -> DateTime<Utc> {
    "2026-09-24T10:00:00Z".parse().unwrap()
}

fn said(mode: ModeId) -> Message {
    Message::User(UserMessage { mode, ..UserMessage::new(MessageId::mint(), at(), "x") })
}

fn session(messages: Vec<Message>) -> Session {
    Session { messages, ..Session::new(SessionId::mint(), at(), None) }
}

fn custom(id: &str, command: &str) -> ModeDefinition {
    ModeDefinition {
        id: ModeId(id.into()),
        name: format!("Mode {command}"),
        symbol: "!".into(),
        description: "Mine".into(),
        command: command.into(),
        prompt: "You coach.".into(),
        retired: false,
    }
}

fn all_on() -> ModeCatalog {
    let mut catalog = ModeCatalog::default();
    catalog.modes.iter_mut().for_each(|mode| mode.retired = false);
    catalog
}

fn refused(catalog: &ModeCatalog, previous: &ModeCatalog) -> String {
    catalog.validate(previous).unwrap_err().field
}

#[test]
fn the_assistant_comes_with_six_modes_new_sessions_in_sparring_and_voice_notes_in_braindump() {
    let catalog = ModeCatalog::default();

    assert_eq!(catalog.modes.len(), 6);
    assert_eq!(catalog.session_default().id, Mode::Sparring.id());
    assert_eq!(catalog.voice_note_default, Mode::Braindump.id());
    assert_eq!(catalog.validate(&catalog), Ok(()));
}

#[test]
fn only_sparring_and_braindump_are_in_the_menu_until_the_user_switches_another_built_in_on() {
    let catalog = ModeCatalog::default();
    let menu: Vec<ModeId> =
        catalog.modes.iter().filter(|mode| !mode.retired).map(|mode| mode.id.clone()).collect();
    assert_eq!(menu, [Mode::Sparring.id(), Mode::Braindump.id()]);

    let missing =
        ModeCatalog { modes: vec![Mode::Sparring.definition()], ..ModeCatalog::default() }.with_built_ins();
    assert!(missing.find(&Mode::Plan.id()).unwrap().retired);
    assert!(!missing.find(&Mode::Braindump.id()).unwrap().retired);
}

#[test]
fn a_session_is_in_the_mode_of_its_last_message_and_a_new_one_in_the_chosen_default() {
    let catalog = ModeCatalog { session_default: Mode::Answer.id(), ..all_on() };

    assert_eq!(catalog.of_session(&session(vec![])).id, Mode::Answer.id());
    assert_eq!(
        catalog.of_session(&session(vec![said(Mode::Plan.id()), said(Mode::Reflect.id())])).id,
        Mode::Reflect.id()
    );
}

#[test]
fn a_session_in_a_retired_mode_continues_in_the_default_and_its_messages_keep_the_mode() {
    let mut catalog = all_on();
    catalog.modes.iter_mut().find(|mode| mode.id == Mode::Plan.id()).unwrap().retired = true;

    assert_eq!(catalog.of_session(&session(vec![said(Mode::Plan.id())])).id, Mode::Sparring.id());
    assert_eq!(catalog.received(&Mode::Plan.id()), Mode::Plan.id());
}

#[test]
fn a_message_in_an_unknown_mode_or_none_is_stored_in_the_default_never_refused() {
    let catalog = ModeCatalog { session_default: Mode::Decide.id(), ..all_on() };

    assert_eq!(catalog.received(&ModeId("gone".into())), Mode::Decide.id());
    assert_eq!(catalog.received(&ModeId::unspecified()), Mode::Decide.id());
}

#[test]
fn a_mode_the_user_adds_is_saved_and_a_mode_may_be_retired_but_never_dropped() {
    let previous = all_on();
    let mut added = previous.clone();
    added.modes.push(custom("5f0c2a9e-1d", "coach"));
    assert_eq!(added.validate(&previous), Ok(()));

    let mut retired = added.clone();
    retired.modes.last_mut().unwrap().retired = true;
    assert_eq!(retired.validate(&added), Ok(()));

    let mut dropped = added.clone();
    dropped.modes.pop();
    assert_eq!(refused(&dropped, &added), "modes[6].id");

    let mut no_built_in = previous.clone();
    no_built_in.modes.remove(1);
    assert_eq!(
        no_built_in.validate(&ModeCatalog { modes: vec![], ..previous.clone() }),
        Err(InvalidMode { field: "modes".into() })
    );
}

#[test]
fn each_field_out_of_range_is_refused_by_name() {
    let previous = all_on();
    let with = |edit: &dyn Fn(&mut ModeDefinition)| {
        let mut catalog = previous.clone();
        edit(&mut catalog.modes[2]);
        catalog
    };

    assert_eq!(refused(&with(&|m| m.name = " ".into()), &previous), "modes[2].name");
    assert_eq!(refused(&with(&|m| m.name = "sparring".into()), &previous), "modes[2].name");
    assert_eq!(refused(&with(&|m| m.symbol = "abc".into()), &previous), "modes[2].symbol");
    assert_eq!(refused(&with(&|m| m.description = "a\nb".into()), &previous), "modes[2].description");
    assert_eq!(refused(&with(&|m| m.command = "Plan".into()), &previous), "modes[2].command");
    assert_eq!(refused(&with(&|m| m.command = "spar".into()), &previous), "modes[2].command");
    assert_eq!(refused(&with(&|m| m.command = "erase".into()), &previous), "modes[2].command");
    assert_eq!(refused(&with(&|m| m.prompt = "  ".into()), &previous), "modes[2].prompt");
    assert_eq!(refused(&with(&|m| m.prompt = "x".repeat(2001)), &previous), "modes[2].prompt");
    assert_eq!(refused(&with(&|m| m.id = ModeId("Not An Id".into())), &previous), "modes[2].id");
    assert_eq!(refused(&with(&|m| m.prompt = "A bell\u{7}".into()), &previous), "modes[2].prompt");
    assert_eq!(with(&|m| m.prompt = "Two\nlines".into()).validate(&previous), Ok(()));
    assert_eq!(
        with(&|m| m.prompt = "A list:\r\n\t1. pasted\r\n\t2. indented".into()).validate(&previous),
        Ok(())
    );
}

#[test]
fn a_retired_mode_frees_its_command_and_cannot_be_a_default() {
    let previous = all_on();
    let mut catalog = previous.clone();
    catalog.modes[3].retired = true;
    catalog.modes.push(custom("a1", "plan"));
    assert_eq!(catalog.validate(&previous), Ok(()));

    catalog.session_default = Mode::Plan.id();
    assert_eq!(refused(&catalog, &previous), "sessionDefault");
    catalog.session_default = Mode::Sparring.id();
    catalog.voice_note_default = Mode::Plan.id();
    assert_eq!(refused(&catalog, &previous), "voiceNoteDefault");
}

#[test]
fn every_built_in_may_leave_the_menu_while_one_mode_stays_in_it() {
    let previous = ModeCatalog::default();
    let mut catalog = previous.clone();
    catalog.modes.iter_mut().for_each(|mode| mode.retired = mode.id != Mode::Answer.id());
    catalog.session_default = Mode::Answer.id();
    catalog.voice_note_default = Mode::Answer.id();
    assert_eq!(catalog.validate(&previous), Ok(()));

    catalog.modes.iter_mut().for_each(|mode| mode.retired = true);
    assert_eq!(refused(&catalog, &previous), "sessionDefault");
}

#[test]
fn a_stored_catalog_gains_a_built_in_it_lacks() {
    let mut stored = all_on();
    stored.modes.retain(|mode| mode.id != Mode::Reflect.id());

    assert!(stored.with_built_ins().find(&Mode::Reflect.id()).is_some());
}
