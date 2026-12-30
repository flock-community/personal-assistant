use chrono::{DateTime, Utc};
use pa_domain::context::SessionState;
use pa_domain::extraction::{Correction, ExtractedConstraint, ExtractedStatement, ExtractionReply};
use pa_domain::model::{Fact, FactId, MessageId, Mode, Provenance, Subject, UserMessage};

fn at() -> DateTime<Utc> {
    "2026-09-25T08:00:00Z".parse().unwrap()
}

fn message(text: &str) -> UserMessage {
    UserMessage {
        id: MessageId::mint(),
        authored_at: at(),
        text: text.into(),
        mode: Mode::Sparring.id(),
        attachments: Vec::new(),
    }
}

fn fact(statement: &str) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: DateTime::UNIX_EPOCH,
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part: None,
        linked_to: None,
    }
}

fn reply() -> ExtractionReply {
    ExtractionReply { thread: "thread".into(), intent: "intent".into(), ..ExtractionReply::default() }
}

mod extraction_plan {
    use super::*;

    #[test]
    fn a_statement_is_paired_with_the_message_its_number_names_trimmed() {
        let (first, second) = (message("one"), message("two"));
        let plan = ExtractionReply {
            statements: vec![ExtractedStatement::new(1, " I bought a canoe. ")],
            ..reply()
        }
        .plan(&[first, second.clone()], &[fact("I bike to work."), fact("I work at Akme.")]);

        assert_eq!(plan.save, vec![(second, ExtractedStatement::new(1, "I bought a canoe."))]);
    }

    #[test]
    fn a_statement_keeps_its_preference_mark() {
        let first = message("one");
        let statement =
            ExtractedStatement { preference: true, ..ExtractedStatement::new(0, "I usually speak Dutch.") };
        let plan = ExtractionReply { statements: vec![statement.clone()], ..reply() }
            .plan(std::slice::from_ref(&first), &[]);

        assert_eq!(plan.save, vec![(first, statement)]);
    }

    #[test]
    fn a_statements_text_passes_through_in_the_language_it_was_written_never_translated() {
        let plan = ExtractionReply {
            statements: vec![
                ExtractedStatement {
                    preference: true,
                    ..ExtractedStatement::new(0, "Ik wil voortaan Jules genoemd worden.")
                },
                ExtractedStatement::new(1, "I bike to work."),
            ],
            ..reply()
        }
        .plan(&[message("one"), message("two")], &[]);

        let texts: Vec<&str> = plan.save.iter().map(|(_, statement)| statement.text.as_str()).collect();
        assert_eq!(texts, ["Ik wil voortaan Jules genoemd worden.", "I bike to work."]);
    }

    #[test]
    fn a_statement_with_a_blank_text_or_a_number_outside_the_batch_is_dropped() {
        let plan = ExtractionReply {
            statements: vec![
                ExtractedStatement::new(0, " "),
                ExtractedStatement::new(2, "I bought a canoe."),
            ],
            ..reply()
        }
        .plan(&[message("one"), message("two")], &[]);

        assert!(plan.save.is_empty());
    }

    #[test]
    fn supersedes_and_corrects_name_known_facts_by_number_unknown_numbers_and_blank_corrections_are_dropped()
    {
        let known = [fact("I bike to work."), fact("I work at Akme.")];
        let plan = ExtractionReply {
            supersedes: vec![0, 0, 5],
            corrects: vec![
                Correction { fact: 1, statement: "I work at Acme.".into() },
                Correction { fact: 7, statement: "x".into() },
                Correction { fact: 0, statement: " ".into() },
            ],
            ..reply()
        }
        .plan(&[message("one")], &known);

        assert_eq!(plan.supersede, vec![known[0].clone()]);
        assert_eq!(plan.correct, vec![(known[1].clone(), "I work at Acme.".to_string())]);
    }

    #[test]
    fn a_fact_both_corrected_and_superseded_is_only_corrected_so_a_current_fact_remains() {
        let known = [fact("I bike to work."), fact("I work at Akme.")];
        let plan = ExtractionReply {
            supersedes: vec![1],
            corrects: vec![Correction { fact: 1, statement: "I work at Acme.".into() }],
            ..reply()
        }
        .plan(&[message("one")], &known);

        assert!(plan.supersede.is_empty());
        assert_eq!(plan.correct, vec![(known[1].clone(), "I work at Acme.".to_string())]);
    }
}

mod next_session_state {
    use super::*;

    fn bike_message() -> UserMessage {
        message("Help me find a bike. It must cost  less than 800 euros, and no e-bikes.")
    }

    fn previous() -> SessionState {
        SessionState {
            intent: Some("Find a bike".into()),
            language: Some("English".into()),
            constraints: vec!["no racing bikes".into(), "before May".into()],
            decisions: vec!["A used bike is fine.".into()],
            open_questions: vec!["Which size?".into()],
            removed_constraints: vec![],
        }
    }

    fn constraint(message: usize, text: &str) -> ExtractedConstraint {
        ExtractedConstraint { message, text: text.into() }
    }

    #[test]
    fn a_new_constraint_is_kept_when_its_message_holds_its_words_ignoring_case_spacing_and_a_final_stop() {
        let state = ExtractionReply {
            constraints: vec![constraint(0, " It must cost less than 800 Euros. ")],
            ..ExtractionReply::default()
        }
        .next_session_state(&previous(), &[bike_message()], &[]);

        assert_eq!(state.constraints, ["no racing bikes", "before May", "It must cost less than 800 Euros."]);
    }

    #[test]
    fn a_constraint_that_is_not_in_its_message_or_names_no_message_of_the_batch_is_dropped() {
        let state = ExtractionReply {
            constraints: vec![
                constraint(0, "Budget under 800 euros"),
                constraint(1, "no e-bikes"),
                constraint(0, " "),
            ],
            ..ExtractionReply::default()
        }
        .next_session_state(&previous(), &[bike_message()], &[]);

        assert_eq!(state.constraints, previous().constraints);
    }

    #[test]
    fn a_curly_apostrophe_matches_a_straight_one_both_ways() {
        let typed = message("I don't fly anymore, so no flights. It can\u{2019}t take more than a day.");
        let state = ExtractionReply {
            constraints: vec![
                constraint(0, "I don\u{2019}t fly anymore"),
                constraint(0, "It can't take more than a day"),
            ],
            ..ExtractionReply::default()
        }
        .next_session_state(&SessionState { constraints: vec![], ..previous() }, &[typed], &[]);

        assert_eq!(state.constraints, ["I don\u{2019}t fly anymore", "It can't take more than a day"]);
    }

    #[test]
    fn a_constraint_already_current_is_not_added_twice() {
        let state = ExtractionReply {
            constraints: vec![constraint(0, "no e-bikes"), constraint(0, "No e-bikes")],
            ..ExtractionReply::default()
        }
        .next_session_state(
            &SessionState { constraints: vec!["No E-bikes".into()], ..previous() },
            &[bike_message()],
            &[],
        );

        assert_eq!(state.constraints, ["No E-bikes"]);
    }

    #[test]
    fn a_retracted_constraint_leaves_and_is_listed_as_removed_a_number_that_names_none_is_ignored() {
        let state = ExtractionReply { retracted: vec![0, 7], ..ExtractionReply::default() }
            .next_session_state(&previous(), &[bike_message()], &[]);

        assert_eq!(state.constraints, ["before May"]);
        assert_eq!(state.removed_constraints, ["no racing bikes"]);
    }

    #[test]
    fn the_removals_of_earlier_chunks_come_first_without_them_the_last_removals_are_gone() {
        let carried = ExtractionReply { retracted: vec![1], ..ExtractionReply::default() }
            .next_session_state(&previous(), &[bike_message()], &["no cars".to_string()]);
        assert_eq!(carried.removed_constraints, ["no cars", "before May"]);

        let fresh = ExtractionReply::default().next_session_state(
            &SessionState { removed_constraints: vec!["no cars".into()], ..previous() },
            &[bike_message()],
            &[],
        );
        assert!(fresh.removed_constraints.is_empty());
    }

    #[test]
    fn a_blank_intent_or_language_keeps_the_previous_one_decisions_and_open_questions_are_replaced_without_blanks()
     {
        let state = ExtractionReply {
            decisions: vec![" I buy a used bike. ".into(), String::new()],
            ..ExtractionReply::default()
        }
        .next_session_state(&previous(), &[bike_message()], &[]);

        assert_eq!(state.intent.as_deref(), Some("Find a bike"));
        assert_eq!(state.language.as_deref(), Some("English"));
        assert_eq!(state.decisions, ["I buy a used bike."]);
        assert!(state.open_questions.is_empty());
    }

    #[test]
    fn a_new_intent_and_language_replace_the_previous_ones() {
        let state = ExtractionReply {
            intent: " Pick a bike ".into(),
            language: "Dutch".into(),
            ..ExtractionReply::default()
        }
        .next_session_state(&previous(), &[bike_message()], &[]);

        assert_eq!(state.intent.as_deref(), Some("Pick a bike"));
        assert_eq!(state.language.as_deref(), Some("Dutch"));
    }
}

mod session_title {
    use super::*;

    fn titled(title: &str) -> ExtractionReply {
        ExtractionReply { title: title.into(), ..reply() }
    }

    #[test]
    fn the_first_extraction_names_the_session() {
        assert_eq!(titled("  Choosing a bike ").next_title(None).as_deref(), Some("Choosing a bike"));
    }

    #[test]
    fn a_later_extraction_does_not_rename_it() {
        assert_eq!(
            titled("Bike insurance").next_title(Some("Choosing a bike")).as_deref(),
            Some("Choosing a bike")
        );
    }

    #[test]
    fn a_blank_title_leaves_the_session_unnamed_so_the_next_extraction_can_name_it() {
        assert_eq!(titled(" ").next_title(None), None);
    }
}
