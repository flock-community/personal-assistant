mod support;

use pa_application::port::inbound::Modes;
use pa_domain::model::UserMessage;
use pa_domain::modes::{InvalidMode, MAX_PROMPT_CHARS, Mode, ModeCatalog, ModeDefinition, ModeId};
use support::{App, settings};

fn coach() -> ModeDefinition {
    ModeDefinition {
        id: ModeId("7c1e4a2b".into()),
        name: "Coach".into(),
        symbol: "!".into(),
        description: "Cheers you on".into(),
        command: "coach".into(),
        prompt: "You coach: cheer the user on and name one next step.".into(),
        retired: false,
    }
}

async fn save(app: &App, catalog: ModeCatalog) -> Result<ModeCatalog, InvalidMode> {
    app.modes.save(catalog).await.unwrap()
}

async fn all_on(app: &App) -> ModeCatalog {
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes.iter_mut().for_each(|mode| mode.retired = false);
    save(app, catalog).await.unwrap()
}

#[tokio::test]
async fn the_framing_holds_the_stance_of_the_mode_the_message_was_sent_in() {
    let app = App::new();
    all_on(&app).await;
    let plan = UserMessage { mode: Mode::Plan.id(), ..app.message("Move house by June") };

    let id = app.send_messages(None, vec![plan]).await;
    assert!(app.last_system().contains(&format!("**Stance.** {}\n", Mode::Plan.default_prompt())));
    assert!(!app.last_system().contains("You spar"));

    app.send(Some(&id), "And the boxes?").await;
    assert!(app.last_system().contains(&format!("**Stance.** {}\n", Mode::Sparring.default_prompt())));
}

#[tokio::test]
async fn an_edited_prompt_is_the_stance_from_the_next_turn() {
    let app = App::new();
    let mut catalog = all_on(&app).await;
    catalog.modes[4].prompt = "  You decide with a coin flip.  ".into();
    let saved = save(&app, catalog).await.unwrap();
    assert_eq!(saved.modes[4].prompt, "You decide with a coin flip.");

    app.send_messages(None, vec![UserMessage { mode: Mode::Decide.id(), ..app.message("Tea or coffee?") }])
        .await;

    assert!(app.last_system().contains("**Stance.** You decide with a coin flip.\n"));
    assert_eq!(
        app.restarted().modes.catalog().await.unwrap().modes[4].prompt,
        "You decide with a coin flip."
    );
}

#[tokio::test]
async fn a_mode_the_user_adds_answers_in_its_own_stance() {
    let app = App::new();
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes.insert(1, coach());
    save(&app, catalog).await.unwrap();

    let id = app.send_messages(None, vec![UserMessage { mode: coach().id, ..app.message("Ran 5k") }]).await;

    assert!(app.last_system().contains("**Stance.** You coach: cheer the user on"));
    assert_eq!(app.session(&id).await.session.user_messages().next().unwrap().mode, coach().id);
    assert_eq!(app.modes.catalog().await.unwrap().modes[1].name, "Coach");
}

#[tokio::test]
async fn a_stance_the_user_wrote_is_repeated_after_the_last_message_and_in_no_other_place() {
    let app = App::new();
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes.push(ModeDefinition { prompt: "Only answer in one haiku.".into(), ..coach() });
    save(&app, catalog).await.unwrap();
    let haiku = |text: &str| UserMessage { mode: coach().id, ..app.message(text) };

    let id = app.send_messages(None, vec![haiku("Tea or coffee?")]).await;
    app.send_messages(Some(&id), vec![haiku("And at night?"), haiku("Or water?")]).await;

    let context = app.fakes.model.last_context();
    let repeats: Vec<bool> =
        context.messages.iter().map(|m| m.text().contains("Only answer in one haiku.")).collect();
    assert_eq!(repeats, [false, false, false, true]);
    assert!(context.messages.last().unwrap().text().ends_with("\nOnly answer in one haiku."));
    let extraction = app.fakes.model.last_extraction_prompt().conversation;
    assert!(extraction.messages.iter().all(|m| !m.text().contains("haiku")));
    let session = app.session(&id).await.session;
    assert!(session.user_messages().all(|m| !m.text.contains("haiku")));

    app.send(Some(&id), "Back to sparring").await;
    assert!(app.fakes.model.last_context().messages.last().unwrap().text().ends_with("Back to sparring"));
}

#[tokio::test]
async fn a_session_in_a_retired_mode_continues_in_the_default_and_keeps_the_mode_on_its_messages() {
    let app = App::new();
    let id = app
        .send_messages(None, vec![UserMessage { mode: Mode::Reflect.id(), ..app.message("Long day") }])
        .await;
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes.iter_mut().find(|mode| mode.id == Mode::Reflect.id()).unwrap().retired = true;
    save(&app, catalog).await.unwrap();

    app.send_messages(
        Some(&id),
        vec![UserMessage { mode: Mode::Reflect.id(), ..app.message("Still tired") }],
    )
    .await;

    assert!(app.last_system().contains(&format!("**Stance.** {}\n", Mode::Sparring.default_prompt())));
    let session = app.session(&id).await.session;
    assert!(session.user_messages().all(|message| message.mode == Mode::Reflect.id()));
}

#[tokio::test]
async fn a_message_without_a_mode_or_in_an_unknown_one_is_stored_in_the_chosen_default() {
    let app = App::new();
    let catalog = ModeCatalog { session_default: Mode::Answer.id(), ..all_on(&app).await };
    save(&app, catalog).await.unwrap();

    let id = app
        .send_messages(
            None,
            vec![
                UserMessage { mode: ModeId::unspecified(), ..app.message("What is 2+2?") },
                UserMessage { mode: ModeId("deleted-long-ago".into()), ..app.message("And 3+3?") },
            ],
        )
        .await;

    let session = app.session(&id).await.session;
    assert!(session.user_messages().all(|message| message.mode == Mode::Answer.id()));
    assert!(app.last_system().contains(&format!("**Stance.** {}\n", Mode::Answer.default_prompt())));
}

#[tokio::test]
async fn a_catalog_that_drops_a_mode_or_names_a_retired_default_is_refused_and_nothing_changes() {
    let app = App::new();
    let mut with_coach = app.modes.catalog().await.unwrap();
    with_coach.modes.push(coach());
    save(&app, with_coach.clone()).await.unwrap();

    let mut dropped = with_coach.clone();
    dropped.modes.pop();
    assert_eq!(save(&app, dropped).await, Err(InvalidMode { field: "modes[6].id".into() }));

    let mut retired_default = with_coach.clone();
    retired_default.modes[0].retired = true;
    assert_eq!(save(&app, retired_default).await, Err(InvalidMode { field: "sessionDefault".into() }));

    assert_eq!(app.modes.catalog().await.unwrap(), with_coach);
}

#[tokio::test]
async fn a_prompt_that_takes_the_framing_over_its_cap_is_refused() {
    let mut tight = settings();
    tight.budget.framing = 900;
    let app = App::with_settings(tight);
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes[2].prompt = "Answer. ".repeat(240);
    catalog.modes[2].retired = false;

    assert_eq!(save(&app, catalog).await, Err(InvalidMode { field: "modes[2].prompt".into() }));
}

#[tokio::test]
async fn the_prompt_limit_is_the_longest_prompt_the_framing_cap_still_holds() {
    let app = App::new();
    let limit = app.modes.prompt_limit().await.unwrap();
    assert!(limit < MAX_PROMPT_CHARS, "the framing cap leaves less room than {MAX_PROMPT_CHARS} characters");
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes.push(ModeDefinition { prompt: "x".repeat(limit), ..coach() });
    assert!(save(&app, catalog.clone()).await.is_ok());

    catalog.modes[6].prompt = "x".repeat(limit + 1);
    assert_eq!(save(&app, catalog).await, Err(InvalidMode { field: "modes[6].prompt".into() }));
}

#[tokio::test]
async fn a_retired_mode_whose_prompt_no_longer_fits_does_not_block_saving_the_others() {
    let mut tight = settings();
    tight.budget.framing = 900;
    let app = App::with_settings(tight);
    let mut catalog = app.modes.catalog().await.unwrap();
    catalog.modes[2].prompt = "Answer. ".repeat(240);
    catalog.modes.push(coach());

    let saved = save(&app, catalog).await.unwrap();
    assert_eq!(saved.modes[6].name, "Coach");
}
