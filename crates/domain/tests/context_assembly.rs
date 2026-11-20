use std::collections::HashMap;

use chrono::{DateTime, TimeZone, Utc};
use pa_domain::context::{
    Budget, BudgetError, Context, ContextAssembler, FramingOverCap, MatchingThreads, SessionState,
    TokenCounter, Turn,
};
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, Mode, Provenance, Subject, Thread, ThreadId,
    UserMessage,
};

// One character is one token, so budgets can be read off the test data.
fn chars(text: &str) -> usize {
    text.chars().count()
}

const CHARS: &dyn TokenCounter = &chars;

// Caps and reply sum to 130; part 5 gets window - 130 - tokens(part 7). The Backstory has no room unless a test gives it some.
fn budget_with(window: usize, chunk: usize) -> Budget {
    Budget {
        window,
        reply: 10,
        framing: 20,
        preferences: 20,
        backstory: 0,
        thread: 20,
        recalled: 30,
        session_state: 30,
        min_turns: 2,
        drop_block: 4,
        part5_floor: 10,
        chunk,
        connector_result: 1_500,
        calendar: 0,
        vault: 0,
    }
}

fn budget() -> Budget {
    budget_with(1_000, 10)
}

fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 24, 10, 0, 0).unwrap()
}

fn user(text: &str) -> UserMessage {
    UserMessage {
        id: MessageId::mint(),
        authored_at: at(),
        text: text.into(),
        mode: Mode::Sparring.id(),
        attachments: Vec::new(),
    }
}

fn thread(name: &str) -> Thread {
    Thread { id: ThreadId::mint(), name: name.into() }
}

fn fact_on(statement: &str, day: &str, provenance: Provenance) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance,
        valid_from: format!("{day}T09:00:00Z").parse().unwrap(),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part: None,
        linked_to: None,
    }
}

fn fact(statement: &str) -> Fact {
    fact_on(statement, "2026-08-14", Provenance::Asserted)
}

// Ten characters each: "m0        ", "m1        ", ...
fn turns(count: usize) -> Vec<Message> {
    (0..count).map(|i| Message::User(user(&format!("{:<10}", format!("m{i}"))))).collect()
}

struct Assembly {
    history: Vec<Message>,
    current: Vec<UserMessage>,
    framing: String,
    preferences: Vec<Fact>,
    backstory: Vec<Fact>,
    threads: MatchingThreads,
    recalled: Vec<Fact>,
    session_state: Option<SessionState>,
    budget: Budget,
    time: Option<String>,
    calendar: Option<String>,
    vault: Option<String>,
}

impl Default for Assembly {
    fn default() -> Self {
        Self {
            history: vec![],
            current: vec![user("now")],
            framing: "Be direct.".into(),
            preferences: vec![],
            backstory: vec![],
            threads: MatchingThreads::default(),
            recalled: vec![],
            session_state: None,
            budget: budget(),
            time: None,
            calendar: None,
            vault: None,
        }
    }
}

impl Assembly {
    fn try_assemble(&self) -> Result<Context, FramingOverCap> {
        ContextAssembler::new(self.budget, CHARS).assemble(&Turn {
            framing: &self.framing,
            preferences: &self.preferences,
            backstory: &self.backstory,
            threads: &self.threads,
            recalled: &self.recalled,
            history: &self.history,
            session_state: self.session_state.as_ref(),
            current: &self.current,
            time: self.time.as_deref(),
            calendar: self.calendar.as_deref(),
            vault: self.vault.as_deref(),
            read_back: &[],
        })
    }

    fn assemble(&self) -> Context {
        self.try_assemble().unwrap()
    }
}

fn texts(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(Message::text).collect()
}

fn single_text(context: &Context) -> &str {
    assert_eq!(context.messages.len(), 1);
    context.messages[0].text()
}

mod the_budget {
    use super::*;

    #[test]
    fn a_chunk_larger_than_part_7s_limit_is_a_configuration_error() {
        // Part 7 limit: 200 - 130 - 10 = 60.
        assert_eq!(
            budget_with(200, 61).checked(),
            Err(BudgetError::ChunkOverPart7Limit { chunk: 61, part7_limit: 60 })
        );
    }

    #[test]
    fn a_window_without_room_for_part_7_is_a_configuration_error() {
        assert_eq!(budget_with(140, 1).checked(), Err(BudgetError::NoRoomForCurrentMessage));
    }
}

mod parts_1_and_2_form_the_system_text {
    use super::*;

    #[test]
    fn with_only_framing_the_system_text_is_the_framing() {
        assert_eq!(Assembly::default().assemble().system, "Be direct.");
    }

    #[test]
    fn framing_over_its_cap_is_a_configuration_error() {
        let assembly = Assembly { framing: "x".repeat(21), ..Assembly::default() };
        assert_eq!(assembly.try_assemble(), Err(FramingOverCap { cap: 20 }));
    }

    #[test]
    fn parts_3_and_4_lead_the_first_current_message_as_dated_records_with_provenance() {
        let context = Assembly {
            framing: "F".into(),
            preferences: vec![fact_on("Tea", "2026-08-14", Provenance::Asserted)],
            backstory: vec![fact_on("Nurse", "2026-05-01", Provenance::Asserted)],
            threads: MatchingThreads {
                current: Some(thread("Move")),
                lexicon: vec![fact_on("Spot", "2026-07-01", Provenance::Asserted)],
                others: vec![thread("Job")],
                summaries: HashMap::new(),
            },
            recalled: vec![fact_on("Moving", "2026-06-02", Provenance::Inferred)],
            budget: Budget { preferences: 100, backstory: 200, thread: 300, recalled: 200, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            context.system,
            "F\n\nThe user's preferences, one per line (date · provenance · statement):\n2026-08-14 · asserted · Tea\n\nWhat the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:\n2026-05-01 · asserted · Nurse"
        );
        assert_eq!(
            single_text(&context),
            "The thread of this conversation:\n- Move\n\nLexicon of Move, one term per line (date · provenance · statement):\n2026-07-01 · asserted · Spot\n\nOther threads that match this conversation:\n- Job\n\nFacts the user stated earlier, one per line (date · provenance · statement):\n2026-06-02 · inferred · Moving\n\nnow"
        );
    }

    #[test]
    fn part_3_shows_the_current_threads_summary_after_its_lexicon_and_each_other_threads_summary_under_its_name()
     {
        let (r#move, job) = (thread("Move"), thread("Job"));
        let summaries = HashMap::from([
            (r#move.id, "We move in March.\nIn Utrecht.".to_string()),
            (job.id, "New job in May.".to_string()),
        ]);
        let context = Assembly {
            framing: "F".into(),
            threads: MatchingThreads {
                current: Some(r#move),
                lexicon: vec![fact_on("Spot", "2026-07-01", Provenance::Asserted)],
                others: vec![job],
                summaries,
            },
            budget: Budget { thread: 300, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            single_text(&context),
            "The thread of this conversation:\n- Move\n\nLexicon of Move, one term per line (date · provenance · statement):\n2026-07-01 · asserted · Spot\n\nSummary of Move:\nWe move in March.\nIn Utrecht.\n\nOther threads that match this conversation:\n- Job\n  New job in May.\n\nnow"
        );
    }

    #[test]
    fn the_current_threads_summary_gives_way_before_its_lexicon() {
        // The name and the Lexicon are 137; the summary block does not fit in 157.
        let r#move = thread("Move");
        let context = Assembly {
            framing: "F".into(),
            threads: MatchingThreads {
                current: Some(r#move.clone()),
                lexicon: vec![fact_on("Spot", "2026-07-01", Provenance::Asserted)],
                others: vec![],
                summaries: HashMap::from([(r#move.id, "x".repeat(30))]),
            },
            budget: Budget { thread: 157, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            single_text(&context),
            "The thread of this conversation:\n- Move\n\nLexicon of Move, one term per line (date · provenance · statement):\n2026-07-01 · asserted · Spot\n\nnow"
        );
    }

    #[test]
    fn a_list_part_keeps_records_in_order_until_its_cap_is_reached() {
        // The header is 69, each record line is 1 + 26 = 27; cap 100 holds the header and one record.
        let context = Assembly {
            framing: "F".into(),
            preferences: vec![fact("aa"), fact("bb")],
            budget: Budget { preferences: 100, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            context.system,
            "F\n\nThe user's preferences, one per line (date · provenance · statement):\n2026-08-14 · asserted · aa"
        );
    }

    #[test]
    fn part_2_shows_only_the_preferences_and_backstory_that_fit_their_caps() {
        // The Backstory header is 135, each record line 1 + 26 = 27; cap 189 holds the header and two records.
        let preferences = vec![fact("aa"), fact("bb")];
        let backstory = vec![fact("cc"), fact("dd"), fact("ee")];
        let budget = Budget { preferences: 100, backstory: 189, ..budget() };

        assert_eq!(
            ContextAssembler::new(budget, CHARS).shown_in_part2(&preferences, &backstory),
            vec![preferences[0].clone(), backstory[0].clone(), backstory[1].clone()]
        );
        let context = Assembly { framing: "F".into(), preferences, backstory, budget, ..Assembly::default() }
            .assemble();
        assert_eq!(
            context.system,
            "F\n\nThe user's preferences, one per line (date · provenance · statement):\n2026-08-14 · asserted · aa\n\nWhat the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:\n2026-08-14 · asserted · cc\n2026-08-14 · asserted · dd"
        );
    }
}

mod part_3_holds_the_matching_threads_and_the_lexicon {
    use super::*;

    #[test]
    fn under_the_cap_the_thread_of_the_last_extraction_stays_and_its_lexicon_gives_way() {
        let context = Assembly {
            framing: "F".into(),
            threads: MatchingThreads {
                current: Some(thread("Move")),
                lexicon: vec![fact("aa")],
                ..MatchingThreads::default()
            },
            budget: Budget { thread: 49, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(single_text(&context), "The thread of this conversation:\n- Move\n\nnow");
    }

    #[test]
    fn lines_are_kept_in_order_until_the_first_that_does_not_fit() {
        // The current Thread and the first Term are 135. The second Term adds 75 and does not fit the cap of 195;
        // the other Threads would add only 51, but come after it.
        let context = Assembly {
            framing: "F".into(),
            threads: MatchingThreads {
                current: Some(thread("Move")),
                lexicon: vec![fact("aa"), fact(&"x".repeat(50))],
                others: vec![thread("Job")],
                summaries: HashMap::new(),
            },
            budget: Budget { thread: 195, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            single_text(&context),
            "The thread of this conversation:\n- Move\n\nLexicon of Move, one term per line (date · provenance · statement):\n2026-08-14 · asserted · aa\n\nnow"
        );
    }

    #[test]
    fn before_the_first_extraction_part_3_lists_only_the_threads_of_recalled_facts() {
        let context = Assembly {
            framing: "F".into(),
            threads: MatchingThreads {
                others: vec![thread("Job"), thread("Bikes")],
                ..MatchingThreads::default()
            },
            budget: Budget { thread: 100, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(single_text(&context), "Threads that match this conversation:\n- Job\n- Bikes\n\nnow");
    }
}

#[test]
fn the_first_current_message_starts_with_the_time_line_then_part_3_then_part_4_then_part_6() {
    let context = Assembly {
        framing: "F".into(),
        threads: MatchingThreads { current: Some(thread("Move")), ..MatchingThreads::default() },
        recalled: vec![fact_on("Moving", "2026-06-02", Provenance::Inferred)],
        session_state: Some(SessionState { intent: Some("plan".into()), ..SessionState::default() }),
        time: Some("Current time: 16:40".into()),
        budget: Budget { thread: 100, recalled: 150, session_state: 100, ..budget() },
        ..Assembly::default()
    }
    .assemble();

    assert_eq!(context.system, "F");
    assert_eq!(
        single_text(&context),
        "Current time: 16:40\n\nThe thread of this conversation:\n- Move\n\nFacts the user stated earlier, one per line (date · provenance · statement):\n2026-06-02 · inferred · Moving\n\nSession state:\nIntent: plan\n\nnow"
    );
}

mod part_5_holds_the_verbatim_turns {
    use super::*;

    #[test]
    fn all_history_fits_every_turn_is_kept_in_order_then_the_current_message() {
        let history = turns(3);
        let now = user("now");
        let context =
            Assembly { history: history.clone(), current: vec![now.clone()], ..Assembly::default() }
                .assemble();

        let mut expected = history;
        expected.push(Message::User(now));
        assert_eq!(context.messages, expected);
    }

    #[test]
    fn over_budget_the_oldest_turns_leave_at_a_multiple_of_drop_block() {
        // Part 5 budget: 198 - 130 - 3 = 65. Ten turns (100) do not fit; from index 4 (60) they do.
        let history = turns(10);
        let context =
            Assembly { history: history.clone(), budget: budget_with(198, 10), ..Assembly::default() }
                .assemble();

        assert_eq!(context.messages[..context.messages.len() - 1], history[4..]);
    }

    #[test]
    fn the_start_of_part_5_stays_put_while_the_budget_holds() {
        // Part 5 budget: 208 - 130 - 3 = 75. Ten turns start at 4 (60), eleven still at 4 (70).
        let history = turns(11);
        let ten =
            Assembly { history: history[..10].to_vec(), budget: budget_with(208, 10), ..Assembly::default() };
        let eleven =
            Assembly { history: history.clone(), budget: budget_with(208, 10), ..Assembly::default() };

        assert_eq!(ten.assemble().messages[0], history[4]);
        assert_eq!(eleven.assemble().messages[0], history[4]);
    }

    #[test]
    fn min_turns_keeps_recent_turns_past_the_aligned_cut_when_they_fit() {
        // Part 5 budget: 158 - 130 - 3 = 25. Aligned cut at 8 keeps only one turn; minTurns 2 adds index 7 (20 tokens).
        let history = turns(9);
        let context =
            Assembly { history: history.clone(), budget: budget_with(158, 10), ..Assembly::default() }
                .assemble();

        assert_eq!(context.messages[..context.messages.len() - 1], history[7..]);
    }

    #[test]
    fn min_turns_yields_to_the_budget_a_turn_that_does_not_fit_stays_out() {
        let big = Message::User(user(&"x".repeat(40)));
        let small = Message::User(user(&format!("{:<10}", "m")));
        // Part 5 budget: 158 - 130 - 3 = 25.
        let context = Assembly {
            history: vec![big, small.clone()],
            budget: budget_with(158, 10),
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(context.messages[..context.messages.len() - 1], [small]);
    }

    #[test]
    fn verbatim_turns_gives_the_turns_that_assemble_puts_in_part_5() {
        let history = turns(10);
        let turns = ContextAssembler::new(budget_with(198, 10), CHARS).verbatim_turns(
            &history,
            None,
            &[user("now")],
            &[],
        );

        assert_eq!(turns, history[4..]);
    }
}

mod part_6_goes_before_the_current_message {
    use super::*;

    fn over_cap() -> SessionState {
        SessionState {
            intent: Some("plan".into()),
            language: None,
            constraints: vec!["no cars".into(), "under 800".into()],
            decisions: vec!["train".into()],
            open_questions: vec!["when?".into()],
            removed_constraints: vec![],
        }
    }

    #[test]
    fn the_session_state_is_a_labelled_block_at_the_start_of_the_first_current_message() {
        let state = SessionState {
            intent: Some("plan".into()),
            language: Some("nl".into()),
            constraints: vec!["no cars".into()],
            open_questions: vec!["when?".into()],
            ..SessionState::default()
        };
        let (first, second) = (user("hi"), user("there"));
        let context = Assembly {
            current: vec![first.clone(), second.clone()],
            session_state: Some(state),
            budget: Budget { session_state: 100, ..budget() },
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            texts(&context.messages),
            [
                "Session state:\nIntent: plan\nLanguage: nl\nConstraints:\n- no cars\nOpen questions:\n- when?\n\nhi",
                "there"
            ]
        );
        assert_eq!(context.messages.iter().map(Message::id).collect::<Vec<_>>(), [first.id, second.id]);
    }

    #[test]
    fn over_the_cap_constraints_stay_and_decisions_and_open_questions_give_way() {
        // Cap 30. Intent and constraints take 62; no decision line fits.
        let context = Assembly { session_state: Some(over_cap()), ..Assembly::default() }.assemble();
        assert_eq!(
            single_text(&context),
            "Session state:\nIntent: plan\nConstraints:\n- no cars\n- under 800\n\nnow"
        );
    }

    #[test]
    fn under_the_cap_decisions_and_then_open_questions_fill_what_is_left_in_order() {
        // Cap 80: the 62 of intent and constraints, then "Decisions:" (11) fits and "- train" (8) does not.
        let context = Assembly {
            session_state: Some(over_cap()),
            budget: Budget { session_state: 80, ..budget() },
            ..Assembly::default()
        }
        .assemble();
        assert_eq!(
            single_text(&context),
            "Session state:\nIntent: plan\nConstraints:\n- no cars\n- under 800\nDecisions:\n\nnow"
        );
    }

    #[test]
    fn part_6_over_its_cap_takes_the_excess_from_part_5() {
        // Part 5 budget: 198 - 130 - 3 = 65, less the 32 of part 6 over its cap of 30 is 33. From index 8 (20) the turns fit.
        let history = turns(10);
        let now = user("now");
        let context = Assembly {
            history: history.clone(),
            current: vec![now.clone()],
            session_state: Some(over_cap()),
            budget: budget_with(198, 10),
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(context.messages[..context.messages.len() - 1], history[8..]);
        assert_eq!(
            ContextAssembler::new(budget_with(198, 10), CHARS).verbatim_turns(
                &history,
                Some(&over_cap()),
                &[now],
                &[]
            ),
            history[8..]
        );
    }

    #[test]
    fn a_constraint_the_user_took_back_is_listed_for_the_reply_to_name() {
        let state = SessionState { removed_constraints: vec!["no cars".into()], ..SessionState::default() };
        let context = Assembly {
            session_state: Some(state),
            budget: Budget { session_state: 200, ..budget() },
            ..Assembly::default()
        }
        .assemble();
        assert_eq!(
            single_text(&context),
            "Session state:\nConstraints the user took back. Name each one in your reply, so the user can correct it:\n- no cars\n\nnow"
        );
    }

    #[test]
    fn the_time_line_comes_first_then_the_session_state_then_the_first_current_message() {
        let context = Assembly {
            current: vec![user("hi"), user("there")],
            session_state: Some(SessionState { intent: Some("plan".into()), ..SessionState::default() }),
            time: Some("Current time: 16:40".into()),
            ..Assembly::default()
        }
        .assemble();
        assert_eq!(
            texts(&context.messages),
            ["Current time: 16:40\n\nSession state:\nIntent: plan\n\nhi", "there"]
        );
    }

    #[test]
    fn an_empty_session_state_adds_no_block() {
        let context =
            Assembly { session_state: Some(SessionState::default()), ..Assembly::default() }.assemble();
        assert_eq!(single_text(&context), "now");
    }
}

mod part_7_is_the_current_input_and_is_never_cut {
    use super::*;

    fn paragraphs() -> Vec<String> {
        (1..=5).map(|i| format!("{:.<20}", format!("p{i}"))).collect()
    }

    #[test]
    fn an_input_larger_than_part_7s_limit_is_split_and_the_last_chunks_that_fit_are_part_7() {
        // Part 7 limit: 230 - 130 - 10 = 90. Chunk size 25: five paragraphs of 20 become five chunks.
        let context = Assembly {
            current: vec![user(&paragraphs().join("\n\n"))],
            budget: budget_with(230, 25),
            ..Assembly::default()
        }
        .assemble();

        // Part 7 takes the last four chunks (80 of 90). Part 5 budget 230 - 130 - 80 = 20 holds chunk p1.
        assert_eq!(texts(&context.messages), paragraphs());
    }

    #[test]
    fn the_time_line_leads_the_first_chunk_of_part_7_not_a_chunk_in_part_5() {
        let paragraphs = paragraphs();
        let context = Assembly {
            current: vec![user(&paragraphs.join("\n\n"))],
            budget: budget_with(230, 25),
            time: Some("T".into()),
            ..Assembly::default()
        }
        .assemble();

        let mut expected = vec![paragraphs[0].clone(), format!("T\n\n{}", paragraphs[1])];
        expected.extend(paragraphs[2..].iter().cloned());
        assert_eq!(texts(&context.messages), expected);
    }

    #[test]
    fn the_part_5_floor_goes_to_the_turns_before_a_long_input_and_earlier_chunks_get_the_rest() {
        let paragraphs = paragraphs();
        let before = user(&format!("{:<10}", "m"));
        let context = Assembly {
            history: vec![Message::User(before.clone())],
            current: vec![user(&paragraphs.join("\n\n"))],
            budget: budget_with(230, 25),
            ..Assembly::default()
        }
        .assemble();

        // Part 5 budget 20: the turn before (10) takes the floor of 10; chunk p1 (20) does not fit the remaining 10.
        let mut expected = vec![before.text.clone()];
        expected.extend(paragraphs[1..].iter().cloned());
        assert_eq!(texts(&context.messages), expected);
    }

    #[test]
    fn extraction_reads_a_short_input_whole() {
        let current = vec![user("hi"), user("there")];
        assert_eq!(ContextAssembler::new(budget(), CHARS).extraction_inputs(&current), vec![current]);
    }

    #[test]
    fn extraction_reads_a_long_input_one_chunk_at_a_time_in_order_each_chunk_with_its_messages_id() {
        let long = user(&paragraphs().join("\n\n"));
        let inputs =
            ContextAssembler::new(budget_with(230, 25), CHARS).extraction_inputs(std::slice::from_ref(&long));

        assert_eq!(inputs.iter().map(|input| input[0].text.clone()).collect::<Vec<_>>(), paragraphs());
        assert!(inputs.iter().all(|input| input.len() == 1 && input[0].id == long.id));
    }

    #[test]
    fn an_assistant_turn_in_history_stays_an_assistant_turn() {
        let reply = Message::Assistant(AssistantMessage {
            id: MessageId::mint(),
            authored_at: at(),
            text: "ok".into(),
            answers: vec![],
            recalled: vec![],
        });
        let context = Assembly { history: vec![reply.clone()], ..Assembly::default() }.assemble();
        assert_eq!(context.messages[0], reply);
    }
}

mod connector_exchanges_in_part_5 {
    use pa_domain::connector::{ToolCall, ToolExchange};
    use pa_domain::context::{
        contains_connector_content, contains_connector_content_besides, with_connector_exchanges,
    };
    use pa_domain::model::ConnectorExchange;

    use super::*;

    fn exchange_of(result: &str, connector_content: bool) -> Message {
        Message::Exchange(ConnectorExchange {
            id: MessageId::mint(),
            authored_at: at(),
            exchange: ToolExchange {
                call: ToolCall {
                    id: "call_1".into(),
                    name: "gmail_search_messages".into(),
                    arguments: "{}".into(),
                },
                result: result.into(),
                connector_content,
            },
        })
    }

    fn exchange() -> Message {
        exchange_of(&"r".repeat(10), true)
    }

    fn reply_with(text: &str) -> Message {
        Message::Assistant(AssistantMessage {
            id: MessageId::mint(),
            authored_at: at(),
            text: text.into(),
            answers: vec![],
            recalled: vec![],
        })
    }

    fn reply() -> Message {
        reply_with(&"a".repeat(10))
    }

    fn part5(history: &[Message], window: usize) -> Vec<Message> {
        let mut messages =
            Assembly { history: history.to_vec(), budget: budget_with(window, 10), ..Assembly::default() }
                .assemble()
                .messages;
        messages.pop();
        messages
    }

    fn concat(parts: &[Vec<Message>]) -> Vec<Message> {
        parts.concat()
    }

    #[test]
    fn an_exchange_sits_in_part_5_before_its_reply_as_messages_that_count_against_the_budget() {
        let history = concat(&[turns(2), vec![exchange(), reply()]]);
        assert_eq!(part5(&history, 1_000), history);
    }

    #[test]
    fn part_5_never_starts_on_an_exchange_it_starts_after_the_reply_the_exchange_led_to() {
        let history = concat(&[turns(4), vec![exchange(), reply()], turns(2)]);
        assert_eq!(part5(&history, 198), history[6..]);
    }

    #[test]
    fn min_turns_does_not_pull_part_5_back_onto_a_reply_without_its_exchange() {
        let history = concat(&[turns(6), vec![exchange(), reply(), Message::User(user("last      "))]]);
        assert_eq!(part5(&history, 158), history[8..]);
    }

    #[test]
    fn min_turns_is_kept_past_the_skip_over_an_exchange_when_an_earlier_start_fits() {
        let history =
            concat(&[turns(6), vec![exchange_of("r", true), reply(), Message::User(user("last      "))]]);
        assert_eq!(part5(&history, 168), history[5..]);
    }

    #[test]
    fn a_history_that_begins_with_an_exchange_keeps_it_when_part_5_starts_at_the_beginning() {
        let history = vec![exchange(), reply(), Message::User(user("m0        "))];
        assert_eq!(part5(&history, 1_000), history);
    }

    #[test]
    fn an_exchange_whose_reply_stays_in_part_5_stays_with_it() {
        let history = concat(&[turns(3), vec![exchange(), reply()], turns(1)]);
        assert_eq!(part5(&history, 198), history);
    }

    #[test]
    fn with_connector_exchanges_puts_the_exchanges_of_each_reply_in_front_of_it() {
        let first = reply_with("first");
        let second = reply_with("second");
        let calls = vec![exchange_of("one", true), exchange_of("two", true)];
        let messages =
            vec![Message::User(user("hi")), first.clone(), Message::User(user("again")), second.clone()];
        let by_reply = HashMap::from([(
            first.id(),
            calls.iter().map(|m| m.as_exchange().unwrap().clone()).collect::<Vec<_>>(),
        )]);

        let expected = concat(&[vec![messages[0].clone()], calls, vec![first, messages[2].clone(), second]]);
        assert_eq!(with_connector_exchanges(&messages, &by_reply), expected);
    }

    #[test]
    fn the_context_contains_connector_content_while_a_result_is_in_part_5_and_not_once_it_left() {
        let with_result = concat(&[turns(2), vec![exchange(), reply()]]);
        let assemble = |history: Vec<Message>, window: usize| {
            Assembly { history, budget: budget_with(window, 10), ..Assembly::default() }.assemble()
        };

        assert!(contains_connector_content(&assemble(with_result.clone(), 1_000)));
        assert!(!contains_connector_content(&assemble(concat(&[with_result, turns(4)]), 198)));
    }

    #[test]
    fn a_result_of_the_named_tool_is_not_connector_content_besides_that_tool() {
        let context = |name: &str| {
            let mut result = exchange_of("r", true);
            if let Message::Exchange(e) = &mut result {
                e.exchange.call.name = name.into();
            }
            Assembly { history: concat(&[turns(1), vec![result, reply()]]), ..Assembly::default() }.assemble()
        };

        assert!(!contains_connector_content_besides(&context("list_tasks"), &["list_tasks"]));
        assert!(contains_connector_content_besides(&context("gmail_get_message"), &["list_tasks"]));
        assert!(contains_connector_content(&context("list_tasks")));
    }

    #[test]
    fn a_context_without_exchanges_contains_no_connector_content() {
        let context = Assembly { history: turns(3), ..Assembly::default() }.assemble();
        assert!(!contains_connector_content(&context));
    }

    #[test]
    fn a_blanked_result_or_a_refusal_the_model_was_told_of_is_not_connector_content() {
        let assemble = |history: Vec<Message>| Assembly { history, ..Assembly::default() }.assemble();
        assert!(!contains_connector_content(&assemble(concat(&[
            turns(1),
            vec![exchange_of("", false), reply()]
        ]))));
        assert!(!contains_connector_content(&assemble(concat(&[
            turns(1),
            vec![exchange_of("no", false), reply()]
        ]))));
        assert!(!contains_connector_content(&assemble(turns(3))));
    }
}

mod the_calendar_block_and_braindump {
    use super::*;

    #[test]
    fn the_calendar_cap_comes_out_of_part_5_like_the_other_caps() {
        let history = turns(6);
        let mut budget = budget_with(220, 10);
        budget.drop_block = 2;
        let without = Assembly { history: history.clone(), budget, ..Assembly::default() }.assemble();
        budget.calendar = 30;
        let with = Assembly { history, budget, ..Assembly::default() }.assemble();

        assert_eq!(without.messages.len(), 7);
        assert_eq!(with.messages.len(), 5);
    }

    #[test]
    fn the_calendar_block_follows_the_time_line_and_leads_part_3() {
        let mut budget = budget();
        budget.thread = 100;
        let context = Assembly {
            threads: MatchingThreads { current: Some(thread("Move")), ..MatchingThreads::default() },
            time: Some("Current time: 16:40".into()),
            calendar: Some("Calendar, next 7 days: nothing planned.".into()),
            budget,
            ..Assembly::default()
        }
        .assemble();

        assert_eq!(
            context.messages.last().unwrap().text(),
            "Current time: 16:40\n\nCalendar, next 7 days: nothing planned.\n\nThe thread of this conversation:\n- Move\n\nnow"
        );
    }

    #[test]
    fn the_recent_notes_follow_the_calendar_block_and_their_cap_comes_out_of_part_5() {
        let context = Assembly {
            time: Some("Current time: 16:40".into()),
            calendar: Some("Calendar, next 7 days: nothing planned.".into()),
            vault: Some("Notes the user changed most recently: <vault>\nx.md\n</vault>".into()),
            ..Assembly::default()
        }
        .assemble();
        assert_eq!(
            context.messages.last().unwrap().text(),
            "Current time: 16:40\n\nCalendar, next 7 days: nothing planned.\n\nNotes the user changed most recently: <vault>\nx.md\n</vault>\n\nnow"
        );

        let history = turns(6);
        let mut budget = budget_with(220, 10);
        budget.drop_block = 2;
        let without = Assembly { history: history.clone(), budget, ..Assembly::default() }.assemble();
        budget.vault = 30;
        let with = Assembly { history, budget, ..Assembly::default() }.assemble();
        assert_eq!(without.messages.len(), 7);
        assert_eq!(with.messages.len(), 5);
    }

    #[test]
    fn a_message_carries_no_mode_line_whatever_its_mode_the_stance_is_in_the_framing() {
        let context = Assembly {
            history: vec![Message::User(UserMessage { mode: Mode::Braindump.id(), ..user("old dump") })],
            current: vec![user("first"), UserMessage { mode: Mode::Reflect.id(), ..user("rough day") }],
            ..Assembly::default()
        }
        .assemble();
        let texts: Vec<&str> = context.messages.iter().map(|m| m.text()).collect();

        assert_eq!(texts, ["old dump", "first", "rough day"]);
    }
}
