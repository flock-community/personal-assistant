mod support;

use pa_application::port::inbound::{SendMessages, SendOutcome, Sessions};
use pa_application::port::outbound::{FactStore, ModelError, ReplyFailure, SessionRepository};
use pa_application::settings::Settings;
use pa_application::testing::StreamEvent;
use pa_domain::context::check_in_message;
use pa_domain::extraction::{Correction, ExtractedConstraint, ExtractedStatement, ExtractionReply};
use pa_domain::model::{ClientGroupRef, Fact, FactId, Message, MessageId, ModelPart, SessionId};
use support::{App, extraction, replies, says};

#[tokio::test]
async fn a_batch_without_session_opens_one_and_is_answered_by_the_model() {
    let app = App::new();
    app.fakes.model.reply(Ok("Hello there"));
    let message = app.message("hi");

    let id = app.send_messages(None, vec![message.clone()]).await;

    let view = app.session(&id).await;
    assert_eq!(view.session.messages[0], Message::User(message.clone()));
    let reply = &replies(&view)[0];
    assert_eq!(reply.text, "Hello there");
    assert_eq!(reply.answers, [message.id]);
    assert!(app.last_input().ends_with("hi"));
    assert!(app.last_input().starts_with("Current time: "));
}

#[tokio::test]
async fn a_later_batch_is_answered_with_the_earlier_turns_of_the_session() {
    let app = App::new();
    app.fakes.model.reply(Ok("first answer"));
    let id = app.send(None, "first").await;
    app.send(Some(&id), "second").await;

    let texts: Vec<String> =
        app.fakes.model.last_context().messages.iter().map(|m| m.text().to_string()).collect();
    assert_eq!(texts[..2], ["first".to_string(), "first answer".to_string()]);
    assert!(texts[2].ends_with("second"));
}

#[tokio::test]
async fn each_piece_the_model_streams_reaches_the_stream_then_the_stored_reply() {
    let app = App::new();
    app.fakes.model.reply(Ok("one two three"));
    let id = app.send(None, "hi").await;

    let events = app.fakes.streams.events.lock().unwrap().clone();
    let pieces: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            StreamEvent::Delta { piece, .. } => Some(piece.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(pieces, ["one ", "two ", "three"]);
    let StreamEvent::Done { session_id, reply, stats } = events.last().unwrap() else {
        panic!("no done event")
    };
    assert_eq!(session_id, &id);
    assert_eq!(reply.text, "one two three");
    assert_eq!(stats.completion_tokens, 3);
    assert_eq!(stats.window, 16_000);
}

#[tokio::test]
async fn a_reply_the_model_fails_is_void_the_stream_is_told_and_nothing_is_stored() {
    let app = App::new();
    app.fakes.model.reply(Err(ModelError::Failed("cut off".into())));
    let message = app.message("hi");
    let id = app.send_messages(None, vec![message.clone()]).await;

    assert!(replies(&app.session(&id).await).is_empty());
    let events = app.fakes.streams.events.lock().unwrap().clone();
    assert_eq!(
        events.last(),
        Some(&StreamEvent::Failed {
            session_id: id,
            answers: vec![message.id],
            failure: ReplyFailure::Other
        })
    );
}

#[tokio::test]
async fn a_client_group_ref_maps_to_one_session() {
    let app = App::new();
    let send = |text: &str| SendMessages {
        attached: Default::default(),
        session_id: None,
        client_group_ref: Some(ClientGroupRef("capture-1".into())),
        messages: vec![app.message(text)],
    };
    let first = app.sessions.send(send("one")).await.unwrap();
    let second = app.sessions.send(send("two")).await.unwrap();

    let (SendOutcome::Accepted { session_id: a, .. }, SendOutcome::Accepted { session_id: b, .. }) =
        (first, second)
    else {
        panic!("not accepted")
    };
    assert_eq!(a, b);
}

#[tokio::test]
async fn a_resent_message_is_accepted_but_stored_and_answered_once() {
    let app = App::new();
    let message = app.message("hi");
    let id = app.send_messages(None, vec![message.clone()]).await;
    app.send_messages(Some(&id), vec![message.clone(), message.clone()]).await;

    let view = app.session(&id).await;
    assert_eq!(view.session.user_messages().count(), 1);
    assert_eq!(replies(&view).len(), 1);
}

#[tokio::test]
async fn an_unknown_session_is_refused() {
    let app = App::new();
    let unknown = SessionId("nope".into());
    let outcome = app
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: Some(unknown.clone()),
            client_group_ref: None,
            messages: vec![app.message("hi")],
        })
        .await
        .unwrap();

    assert_eq!(outcome, SendOutcome::UnknownSession(unknown));
}

#[tokio::test]
async fn a_closed_session_takes_no_new_messages() {
    let app = App::new();
    let id = app.send(None, "hi").await;
    app.close(&id).await;

    let outcome = app
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: Some(id.clone()),
            client_group_ref: None,
            messages: vec![app.message("again")],
        })
        .await
        .unwrap();

    assert_eq!(outcome, SendOutcome::ClosedSession(id));
}

#[tokio::test]
async fn closing_twice_keeps_the_first_close_time() {
    let app = App::new();
    let id = app.send(None, "hi").await;
    let first = app.sessions.close(&id).await.unwrap().unwrap().session.closed_at;
    let second = app.sessions.close(&id).await.unwrap().unwrap().session.closed_at;

    assert!(first.is_some());
    assert_eq!(first, second);
}

#[tokio::test]
async fn a_session_the_user_opens_as_onboarding_starts_with_the_opening_message_and_the_onboarding_instructions()
 {
    let app = App::new();
    let view = app.sessions.open(true).await.unwrap();
    let Message::Assistant(opening) = &view.session.messages[0] else { panic!("no opening Message") };
    assert!(opening.text.starts_with("Hi"));

    app.send(Some(&view.session.id), "I'm Jules").await;
    assert!(app.last_system().contains("This is the user's first session"));
}

#[tokio::test]
async fn an_onboarding_reply_carries_the_statements_extracted_from_the_sessions_messages_for_the_read_back() {
    let app = App::new();
    let id = app.sessions.open(true).await.unwrap().session.id;
    app.fakes.model.extraction(Ok(extraction("", vec![says(0, "I want to be called Jules.")])));
    app.send(Some(&id), "Call me Jules").await;
    app.send(Some(&id), "That's all").await;

    assert!(
        app.last_input().contains("Statements you recorded in this session:\n- I want to be called Jules.")
    );
}

#[tokio::test]
async fn the_first_session_of_the_day_opens_with_the_check_in_and_its_answer_becomes_todays_focus() {
    let app = App::new();
    let view = app.sessions.open(false).await.unwrap();
    let Message::Assistant(check_in) = &view.session.messages[0] else { panic!("no check-in") };
    assert_eq!(check_in.text, check_in_message());
    assert!(!view.session.is_onboarding());

    app.send(Some(&view.session.id), "Finish the tax return").await;
    assert!(app.last_system().contains("**Focus of the day.**"));
    assert!(!app.last_system().contains("This is the user's first session"));

    assert!(app.sessions.open(false).await.unwrap().session.messages.is_empty());
    app.send(None, "What's for dinner?").await;
    assert!(app.last_input().contains("\nToday's focus, in the user's words: Finish the tax return\n"));
}

#[tokio::test]
async fn an_unanswered_check_in_is_asked_again_in_the_next_session() {
    let app = App::new();
    app.sessions.open(false).await.unwrap();
    let view = app.sessions.open(false).await.unwrap();
    assert!(view.session.is_check_in());
    app.send(None, "hi").await;
    assert!(!app.last_input().contains("Today's focus"));
}

#[tokio::test]
async fn the_extraction_turn_continues_the_replys_conversation() {
    let app = App::new();
    app.fakes.model.reply(Ok("Tell me more."));
    app.send(None, "I bought a canoe").await;

    let prompt = app.fakes.model.last_extraction_prompt();
    assert_eq!(prompt.conversation, app.fakes.model.last_context());
    assert_eq!(prompt.reply, "Tell me more.");
    assert!(prompt.instruction.contains("Messages:\n[0] I bought a canoe"));
}

#[tokio::test]
async fn a_statement_points_to_the_message_of_the_batch_it_came_from_and_is_asserted_about_the_user() {
    let app = App::new();
    let (first, second) = (app.message("one"), app.message("I bought a canoe"));
    app.fakes.model.extraction(Ok(extraction("Boats", vec![says(1, "I bought a canoe.")])));
    app.send_messages(None, vec![first, second.clone()]).await;

    let fact = &app.fakes.store.facts()[0];
    assert_eq!(fact.message_id, second.id);
    assert_eq!(fact.valid_from, second.authored_at);
    assert_eq!(fact.provenance, pa_domain::model::Provenance::Asserted);
    assert!(fact.thread_id.is_some());
}

#[tokio::test]
async fn a_thread_name_is_reused_regardless_of_case() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("House move", vec![says(0, "We move in March.")])));
    let first = app.send(None, "We move in March").await;
    app.fakes.model.extraction(Ok(extraction("house MOVE", vec![])));
    let second = app.send(None, "About the move").await;

    assert_eq!(app.session(&first).await.thread.as_deref(), Some("House move"));
    assert_eq!(app.session(&second).await.thread.as_deref(), Some("House move"));
}

#[tokio::test]
async fn a_correct_rewrites_the_statement_in_place_and_closes_nothing() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Akme.")])));
    let id = app.send(None, "I work at Akme").await;
    app.fakes.model.extraction(Ok(ExtractionReply {
        corrects: vec![Correction { fact: 0, statement: "I work at Acme.".into() }],
        ..extraction("Work", vec![])
    }));
    app.send(Some(&id), "Acme, with a c").await;

    let facts = app.fakes.store.facts();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].statement, "I work at Acme.");
    assert!(facts[0].is_current());
}

#[tokio::test]
async fn a_supersede_closes_the_fact_at_the_batchs_time_and_an_index_outside_the_listed_facts_is_ignored() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("Commute", vec![says(0, "I bike to work.")])));
    let id = app.send(None, "I bike to work").await;
    app.fakes.model.extraction(Ok(ExtractionReply {
        supersedes: vec![0, 9],
        ..extraction("Commute", vec![says(0, "I take the train to work.")])
    }));
    let train = app.message("Since Monday I take the train");
    app.send_messages(Some(&id), vec![train.clone()]).await;

    let facts = app.fakes.store.facts();
    assert_eq!(facts[0].valid_to, Some(train.authored_at));
    assert!(facts[1].is_current());
}

#[tokio::test]
async fn a_failed_extraction_still_gets_a_reply_and_stays_pending() {
    let app = App::new();
    app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
    let id = app.send(None, "hi").await;

    assert_eq!(replies(&app.session(&id).await).len(), 1);
    assert_eq!(app.fakes.store.pending_extractions().unwrap().len(), 1);
}

#[tokio::test]
async fn the_first_extraction_names_the_session_and_a_later_one_does_not_rename_it() {
    let app = App::new();
    app.fakes
        .model
        .extraction(Ok(ExtractionReply { title: "Choosing a bike".into(), ..extraction("Bikes", vec![]) }));
    let id = app.send(None, "Help me pick a bike").await;
    app.fakes
        .model
        .extraction(Ok(ExtractionReply { title: "Bike insurance".into(), ..extraction("Bikes", vec![]) }));
    app.send(Some(&id), "And insurance?").await;

    assert_eq!(app.session(&id).await.session.title.as_deref(), Some("Choosing a bike"));
}

#[tokio::test]
async fn the_session_list_names_each_session_the_user_spoke_in_newest_first() {
    let app = App::new();
    app.sessions.open(false).await.unwrap();
    app.fakes.model.extraction(Ok(ExtractionReply { title: "First".into(), ..extraction("One", vec![]) }));
    let first = app.send(None, "one").await;
    let second = app.send(None, "two").await;

    let listed = app.sessions.list().await.unwrap();
    assert_eq!(listed.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), [second, first]);
    assert_eq!(listed[1].title.as_deref(), Some("First"));
    assert_eq!(listed[1].thread.as_deref(), Some("One"));
}

#[tokio::test]
async fn two_batches_run_in_order_and_reply_2_sees_the_session_state_extraction_1_wrote() {
    let app = App::new();
    app.fakes.model.extraction(Ok(ExtractionReply {
        constraints: vec![ExtractedConstraint { message: 0, text: "under 800 euros".into() }],
        ..extraction("Bikes", vec![])
    }));
    let id = app.send(None, "Find a bike under 800 euros").await;
    let (a, b) = (app.message("road or gravel?"), app.message("and colour?"));
    let send = |m| SendMessages {
        attached: Default::default(),
        session_id: Some(id.clone()),
        client_group_ref: None,
        messages: vec![m],
    };
    app.sessions.send(send(a)).await.unwrap();
    app.sessions.send(send(b)).await.unwrap();
    app.replies.idle(&id).await;

    let contexts = app.fakes.model.contexts.lock().unwrap().clone();
    assert_eq!(contexts.len(), 3);
    assert!(contexts[1].messages.last().unwrap().text().contains("Constraints:\n- under 800 euros"));
    assert!(contexts[1].messages.last().unwrap().text().ends_with("road or gravel?"));
    assert!(contexts[2].messages.last().unwrap().text().ends_with("and colour?"));
}

#[tokio::test]
async fn a_constraint_the_user_took_back_leaves_the_session_state_and_the_next_reply_is_asked_to_name_it() {
    let app = App::new();
    app.fakes.model.extraction(Ok(ExtractionReply {
        constraints: vec![ExtractedConstraint { message: 0, text: "no e-bikes".into() }],
        ..extraction("Bikes", vec![])
    }));
    let id = app.send(None, "Find a bike, no e-bikes").await;
    app.fakes.model.extraction(Ok(ExtractionReply { retracted: vec![0], ..extraction("Bikes", vec![]) }));
    app.send(Some(&id), "Actually an e-bike is fine").await;
    app.send(Some(&id), "So?").await;

    let input = app.last_input();
    assert!(input.contains("Constraints the user took back. Name each one in your reply, so the user can correct it:\n- no e-bikes"));
    assert!(!input.contains("Constraints:\n"));
}

#[tokio::test]
async fn onboarding_can_be_opened_again() {
    let app = App::new();
    app.sessions.open(true).await.unwrap();

    let again = app.sessions.open(true).await.unwrap();

    assert_eq!(again.session.messages.len(), 1);
}

#[tokio::test]
async fn the_session_state_a_reply_sees_is_the_one_the_previous_extraction_wrote_without_statements_outside_onboarding()
 {
    let app = App::new();
    app.fakes.model.extraction(Ok(ExtractionReply {
        intent: "Talk it through".into(),
        ..extraction("State", vec![says(0, "Quokka rota agreed.")])
    }));
    let id = app.send(None, "Plan the week").await;
    app.send(Some(&id), "Monday first").await;

    let input = app.last_input();
    let state = input.split_once("\n\nSession state:").map(|(_, rest)| rest).expect("a session state");
    assert_eq!(state, "\nIntent: Talk it through\n\nMonday first");
}

#[tokio::test]
async fn the_audit_export_shows_the_title_of_a_session() {
    let app = App::new();
    app.fakes.model.extraction(Ok(ExtractionReply {
        title: "Sorting out the attic".into(),
        ..extraction("Attic", vec![])
    }));
    app.send(None, "Sort out the attic").await;

    let audit = app.sessions.audit().await.unwrap();
    let page =
        audit.iter().find(|page| page.markdown.contains("Sort out the attic")).expect("the Session's page");
    assert!(page.markdown.contains("Title: Sorting out the attic"), "{}", page.markdown);
}

mod recall {
    use super::*;

    fn recalled_statements(app: &App, reply: &pa_domain::model::AssistantMessage) -> Vec<String> {
        let facts = app.fakes.store.facts();
        reply
            .recalled
            .iter()
            .map(|id| facts.iter().find(|f| f.id == *id).unwrap().statement.clone())
            .collect()
    }

    #[tokio::test]
    async fn the_users_earlier_messages_in_the_session_take_part_in_the_search() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Bikes", vec![says(0, "Gerrit fixes bikes.")])));
        let a = app.send(None, "Gerrit fixes bikes").await;
        app.close(&a).await;
        app.fakes.model.extraction(Ok(extraction("Errands", vec![])));
        let b = app.send(None, "Ask Gerrit").await;
        app.send(Some(&b), "yes, and when?").await;

        let view = app.session(&b).await;
        let recalled: Vec<String> = recalled_statements(&app, &replies(&view)[1]);
        assert_eq!(recalled, ["Gerrit fixes bikes."]);
    }

    #[tokio::test]
    async fn a_fact_from_a_closed_session_is_recalled_in_a_later_session_on_the_same_thread() {
        let app = App::new();
        app.fakes
            .model
            .extraction(Ok(extraction("House move", vec![says(0, "The move is planned for March.")])));
        let a = app.send(None, "We move house in March").await;
        app.close(&a).await;
        app.fakes.model.extraction(Ok(extraction("house move", vec![])));
        let b = app.send(None, "Back to the move").await;

        let view = app.session(&b).await;
        let recalled: Vec<String> = recalled_statements(&app, &replies(&view)[0]);
        assert_eq!(recalled, ["The move is planned for March."]);
        let input = app.last_input();
        assert!(input.contains("Threads that match this conversation:\n- House move"), "{input}");
        assert!(input.contains("\n\nFacts the user stated earlier, one per line (date · provenance · statement):\n2026-09-20 · asserted · The move is planned for March.\n\nBack to the move"), "{input}");
    }

    #[tokio::test]
    async fn a_fact_from_a_message_that_has_left_part_5_is_recalled() {
        let app = App::new();
        // Two Messages of about 6,800 tokens each do not fit part 5 together, so the first one leaves it.
        let first = format!("Bartholomeus repairs clocks. {}", "filler ".repeat(3400));
        app.fakes.model.extraction(Ok(extraction("Clocks", vec![says(0, "Bartholomeus repairs clocks.")])));
        let id = app.send(None, &first).await;
        app.fakes.model.extraction(Ok(extraction("Clocks", vec![])));
        app.send(Some(&id), &format!("More {}", "filler ".repeat(3400))).await;
        app.send(Some(&id), "Ask Bartholomeus").await;

        let view = app.session(&id).await;
        let recalled: Vec<String> = recalled_statements(&app, &replies(&view)[2]);
        assert!(recalled.contains(&"Bartholomeus repairs clocks.".to_string()), "{recalled:?}");
        let context = app.fakes.model.last_context();
        assert!(context.messages.iter().all(|m| m.text() != first));
    }

    #[tokio::test]
    async fn a_fact_from_another_session_is_recalled_when_the_users_words_match_it() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Health", vec![says(0, "My knee hurts when cycling.")])));
        let first = app.send(None, "my knee hurts when cycling").await;
        app.close(&first).await;
        let second = app.send(None, "Should I go cycling today?").await;

        assert!(app.last_input().contains("Facts the user stated earlier, one per line (date · provenance · statement):\n2026-09-20 · asserted · My knee hurts when cycling."));
        let view = app.session(&second).await;
        assert_eq!(replies(&view)[0].recalled.len(), 1);
        assert_eq!(view.recalled.len(), 1);
        assert!(
            app.last_input().contains("Other threads that match")
                || app.last_input().contains("Threads that match this conversation:\n- Health")
        );
    }

    #[tokio::test]
    async fn a_fact_from_a_message_in_part_5_is_not_recalled() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Health", vec![says(0, "My knee hurts when cycling.")])));
        let id = app.send(None, "my knee hurts when cycling").await;
        app.send(Some(&id), "cycling again tomorrow?").await;

        assert!(!app.last_input().contains("Facts the user stated earlier"));
    }

    #[tokio::test]
    async fn a_superseded_fact_is_not_recalled_its_successor_is() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Commute", vec![says(0, "I bike to work daily.")])));
        let id = app.send(None, "I bike to work").await;
        app.fakes.model.extraction(Ok(ExtractionReply {
            supersedes: vec![0],
            ..extraction("Commute", vec![says(0, "I take the train to work daily.")])
        }));
        app.send(Some(&id), "now the train").await;
        app.close(&id).await;
        app.send(None, "how do I get to work daily?").await;

        let input = app.last_input();
        assert!(input.contains("I take the train to work daily."));
        assert!(!input.contains("I bike to work daily."));
    }

    #[tokio::test]
    async fn recall_merges_a_fact_that_matches_by_keyword_only_with_one_that_matches_by_embedding_only() {
        let app = App::new();
        // Two dimensions: anything about water points one way, everything else the other.
        app.fakes.model.embed_with(|text| {
            if text.contains("swim") || text.contains("pool") { vec![1.0, 0.0] } else { vec![0.0, 1.0] }
        });
        app.fakes.model.extraction(Ok(extraction(
            "Sport",
            vec![says(0, "I swim on Mondays."), says(0, "Tennis is my weekend thing.")],
        )));
        app.send(None, "sport").await;
        app.send(None, "Is the pool open for tennis?").await;

        let input = app.last_input();
        assert!(input.contains("I swim on Mondays."), "by embedding: {input}");
        assert!(input.contains("Tennis is my weekend thing."), "by keyword: {input}");
    }

    #[tokio::test]
    async fn the_reply_gets_the_facts_the_model_chose_and_extraction_every_match() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "Sport",
            vec![says(0, "I play tennis on Mondays."), says(0, "My tennis racket is red.")],
        )));
        app.send(None, "sport").await;
        app.fakes.model.choice("1");
        app.send(None, "When do I play tennis?").await;

        let offered = app.fakes.model.choice_prompts.lock().unwrap().last().unwrap().input.clone();
        assert!(offered.contains("on Mondays.") && offered.contains("racket is red."), "{offered}");
        let context = app.last_input();
        assert!(context.contains("on Mondays") && !context.contains("racket"), "{context}");
        let extraction = app.fakes.model.extraction_prompts.lock().unwrap().last().unwrap().clone();
        assert!(format!("{extraction:?}").contains("My tennis racket is red."), "{extraction:?}");
    }

    #[tokio::test]
    async fn an_unusable_choice_gives_the_reply_every_match_and_none_gives_it_no_fact() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.fakes.model.choice("The first one.");
        app.send(None, "Where is my canoe?").await;
        assert!(app.last_input().contains("I own a canoe."));

        app.fakes.model.choice("none");
        app.send(None, "Where is my canoe?").await;
        assert!(!app.last_input().contains("I own a canoe."));
    }

    #[tokio::test]
    async fn a_chosen_fact_about_a_person_brings_the_other_facts_about_that_person() {
        let app = App::new();
        let ria = |text| ExtractedStatement { about: "Ria".into(), ..says(0, text) };
        app.fakes.model.extraction(Ok(extraction(
            "Family",
            vec![ria("Ria likes tennis."), ria("Nuts make her ill."), says(0, "My tennis racket is red.")],
        )));
        app.send(None, "family").await;
        app.fakes.model.choice("1");
        app.send(None, "Ria and tennis?").await;

        let input = app.last_input();
        assert!(input.contains("Ria likes tennis.") && input.contains("Nuts make her ill."), "{input}");
        assert!(!input.contains("racket"), "{input}");
    }

    #[tokio::test]
    async fn the_choice_reads_the_question_the_user_answers() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.fakes.model.reply(Ok("Shall I list what you own?"));
        let id = app.send(None, "hi").await;
        app.send(Some(&id), "yes, my canoe please").await;

        let offered = app.fakes.model.choice_prompts.lock().unwrap().last().unwrap().input.clone();
        assert!(offered.contains("The assistant's last reply:\nShall I list what you own?"), "{offered}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_choice_that_takes_too_long_gives_the_reply_every_match() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.fakes.model.hang_choices();
        app.send(None, "Where is my canoe?").await;
        assert!(app.last_input().contains("I own a canoe."));
    }

    #[tokio::test(start_paused = true)]
    async fn stop_does_not_wait_for_the_choice() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.fakes.model.hang_choices();
        let send = SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![app.message("Where is my canoe?")],
        };
        let SendOutcome::Accepted { session_id: id, .. } = app.sessions.send(send).await.unwrap() else {
            panic!("not accepted")
        };
        while app.fakes.model.choice_prompts.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        let stopped = tokio::time::Instant::now();
        app.sessions.cancel(&id);
        app.replies.idle(&id).await;
        assert!(stopped.elapsed().as_secs() < 5);
        assert!(replies(&app.session(&id).await).is_empty());
    }

    #[tokio::test]
    async fn an_extraction_that_is_run_again_lists_the_match_the_model_left_out() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.fakes.model.choice("none");
        app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
        let id = app.send(None, "I sold my canoe").await;

        // Stated after the reply, so the older words must not supersede it.
        let owned = app.fakes.store.facts()[0].clone();
        let later = Fact {
            id: FactId::mint(),
            statement: "I bought another canoe.".into(),
            valid_from: owned.valid_from + chrono::Duration::days(30),
            message_id: MessageId::mint(),
            ..owned
        };
        FactStore::save(app.fakes.store.as_ref(), &later).unwrap();

        let restarted = app.restarted();
        restarted.replies.resume_pending_extractions().unwrap();
        restarted.replies.idle(&id).await;
        let known = restarted.fakes.model.last_extraction_prompt().instruction;
        assert!(known.contains("I own a canoe.") && !known.contains("another canoe"), "{known}");
    }

    #[tokio::test]
    async fn with_the_choice_switched_off_the_model_is_not_asked() {
        let mut settings = Settings::default();
        settings.recall.choose = false;
        let app = App::with_settings(settings);
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "boats").await;
        app.send(None, "Where is my canoe?").await;
        assert!(app.last_input().contains("I own a canoe."));
        assert!(app.fakes.model.choice_prompts.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn without_the_embedding_model_a_fact_is_saved_without_an_embedding_and_recall_uses_the_keyword_search()
     {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I own a canoe.")])));
        app.send(None, "canoe").await;
        app.send(None, "Where is my canoe?").await;

        assert_eq!(app.fakes.store.facts()[0].embedding, None);
        assert!(app.last_input().contains("I own a canoe."));
    }

    #[tokio::test]
    async fn a_new_statement_gets_its_embedding_and_a_correct_replaces_it_with_the_embedding_of_the_new_text()
    {
        let app = App::new();
        app.fakes.model.embed_with(|text| vec![text.len() as f32, 1.0]);
        app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Akme.")])));
        let id = app.send(None, "I work at Akme").await;
        assert_eq!(app.fakes.store.facts()[0].embedding, Some(vec![15.0, 1.0]));

        app.fakes.model.extraction(Ok(ExtractionReply {
            corrects: vec![Correction { fact: 0, statement: "I work at Acme Corp.".into() }],
            ..extraction("Work", vec![])
        }));
        app.send(Some(&id), "Acme Corp").await;
        assert_eq!(app.fakes.store.facts()[0].embedding, Some(vec![20.0, 1.0]));
    }
}

mod durable_parts {
    use super::*;

    #[tokio::test]
    async fn a_preference_has_no_thread_shows_in_part_2_is_not_recalled_and_is_a_known_fact_to_extraction() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "Intro",
            vec![ExtractedStatement { preference: true, ..says(0, "I want to be called Jules.") }],
        )));
        app.send(None, "Call me Jules").await;
        app.send(None, "Hello, it's Jules called again").await;

        let fact = &app.fakes.store.facts()[0];
        assert_eq!((fact.thread_id, fact.part), (None, Some(ModelPart::Preference)));
        assert!(app.last_system().contains("The user's preferences, one per line (date · provenance · statement):\n2026-09-20 · asserted · I want to be called Jules."));
        assert!(!app.last_input().contains("I want to be called Jules."));
        assert!(
            app.fakes
                .model
                .last_extraction_prompt()
                .instruction
                .contains("Known facts:\n[0] I want to be called Jules.")
        );
    }

    #[tokio::test]
    async fn backstory_has_no_thread_shows_in_part_2_and_erase_takes_it_out_of_the_next_reply() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "Work",
            vec![ExtractedStatement { backstory: true, ..says(0, "I am a nurse.") }],
        )));
        app.send(None, "I'm a nurse").await;
        app.send(None, "Long shift today").await;
        assert!(app.last_system().contains("What the user has told you about their life"));
        assert!(app.last_system().contains("I am a nurse."));

        use pa_application::port::inbound::Erase;
        let fact = app.fakes.store.facts()[0].clone();
        assert_eq!((fact.thread_id, fact.part), (None, Some(ModelPart::Backstory)));
        app.erase.erase(fact.id).await.unwrap();
        app.send(None, "Another shift").await;
        assert!(!app.last_system().contains("I am a nurse."));
    }

    #[tokio::test]
    async fn a_term_is_bound_to_the_thread_of_its_extraction_and_shows_in_part_3_of_the_next_reply() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "Work",
            vec![ExtractedStatement { term: true, ..says(0, "At work, a PI is a program increment.") }],
        )));
        let id = app.send(None, "a PI is a program increment").await;
        app.send(Some(&id), "the PI ends Friday").await;

        assert_eq!(app.fakes.store.facts()[0].part, Some(ModelPart::Term));
        assert!(app.last_input().contains("Lexicon of Work, one term per line (date · provenance · statement):\n2026-09-20 · asserted · At work, a PI is a program increment."));
        assert!(!app.last_input().contains("Facts the user stated earlier"));
    }

    #[tokio::test]
    async fn a_term_without_a_thread_is_stored_as_an_ordinary_fact() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "",
            vec![ExtractedStatement { term: true, ..says(0, "A PI is a program increment.") }],
        )));
        app.send(None, "a PI is a program increment").await;

        assert_eq!(app.fakes.store.facts()[0].part, None);
    }
}

#[tokio::test]
async fn a_long_input_gets_one_reply_and_one_extraction_per_chunk_in_order() {
    let mut settings = support::settings();
    settings.budget = pa_domain::context::Budget {
        window: 1_950,
        reply: 100,
        framing: 950,
        preferences: 100,
        backstory: 100,
        thread: 100,
        recalled: 100,
        session_state: 100,
        min_turns: 8,
        drop_block: 8,
        part5_floor: 100,
        chunk: 200,
        connector_result: 1_500,
        calendar: 0,
        vault: 0,
    };
    let app = App::with_settings(settings);
    let paragraph = |name: &str| format!("{name} {}", "word ".repeat(120)).trim_end().to_string();
    let long = [paragraph("alpha"), paragraph("beta"), paragraph("gamma")].join("\n\n");
    let id = app.send(None, &long).await;

    assert_eq!(replies(&app.session(&id).await).len(), 1);
    let prompts = app.fakes.model.extraction_prompts.lock().unwrap().clone();
    assert_eq!(prompts.len(), 3);
    for (i, (prompt, name)) in prompts.iter().zip(["alpha", "beta", "gamma"]).enumerate() {
        assert!(prompt.instruction.contains(&format!("part {} of 3", i + 1)));
        assert!(prompt.instruction.contains(&format!("[0] {name} word")));
        assert_eq!(prompt.conversation, app.fakes.model.last_context());
    }
    assert!(app.fakes.store.pending_extractions().unwrap().is_empty());
}

#[tokio::test]
async fn the_audit_export_renders_the_stored_facts() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I bought a canoe.")])));
    app.send(None, "I bought a canoe").await;

    let audit = app.sessions.audit().await.unwrap();
    assert_eq!(audit[0].title, "Index");
    assert!(audit.iter().any(|page| page.markdown.contains("> I bought a canoe\n\nStatements:\n\n- ")));
}

#[tokio::test]
async fn the_turn_counter_is_one_while_a_reply_runs_and_zero_after_it() {
    let app = App::new();
    let turns = app.replies.turns();
    let hold = app.fakes.model.hold_next_turn();
    assert_eq!(*turns.borrow(), 0);

    let message = app.message("hi");
    let outcome = app
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![message],
        })
        .await
        .unwrap();
    let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted") };
    hold.started.notified().await;
    assert_eq!(*turns.borrow(), 1);

    hold.released.notify_one();
    app.replies.idle(&session_id).await;
    assert_eq!(*turns.borrow(), 0);
}

#[tokio::test]
async fn a_failed_turn_counts_while_it_runs_and_ends_at_zero() {
    let app = App::new();
    let turns = app.replies.turns();
    app.fakes.model.reply(Err(ModelError::Failed("down".into())));
    let hold = app.fakes.model.hold_next_turn();

    let message = app.message("hi");
    let outcome = app
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![message],
        })
        .await
        .unwrap();
    let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted") };
    hold.started.notified().await;
    assert_eq!(*turns.borrow(), 1);

    hold.released.notify_one();
    app.replies.idle(&session_id).await;
    assert_eq!(*turns.borrow(), 0);
}

#[tokio::test]
async fn a_cancelled_turn_and_the_batch_queued_behind_it_store_no_reply_and_the_next_is_answered() {
    let app = App::new();
    let hold = app.fakes.model.hold_next_turn();
    let send = |session_id: Option<SessionId>, text: &str| SendMessages {
        attached: Default::default(),
        session_id,
        client_group_ref: None,
        messages: vec![app.message(text)],
    };
    let first = send(None, "hi");
    let first_id = first.messages[0].id;
    let SendOutcome::Accepted { session_id, .. } = app.sessions.send(first).await.unwrap() else {
        panic!("not accepted")
    };
    hold.started.notified().await;
    let queued = send(Some(session_id.clone()), "and more");
    let queued_id = queued.messages[0].id;
    app.sessions.send(queued).await.unwrap();

    app.sessions.cancel(&session_id);
    hold.released.notify_one();
    app.replies.idle(&session_id).await;

    assert!(replies(&app.session(&session_id).await).is_empty());
    assert_eq!(app.fakes.model.turns.lock().unwrap().len(), 1, "the queued batch never reached the model");
    let events = app.fakes.streams.events.lock().unwrap().clone();
    let failed = |answers| StreamEvent::Failed {
        session_id: session_id.clone(),
        answers,
        failure: ReplyFailure::Cancelled,
    };
    assert_eq!(events[events.len() - 2..], [failed(vec![first_id]), failed(vec![queued_id])]);
    assert_eq!(app.session(&session_id).await.session.interrupted, [first_id, queued_id]);

    app.fakes.model.reply(Ok("Back again."));
    app.send(Some(&session_id), "still there?").await;
    let view = app.session(&session_id).await;
    assert_eq!(replies(&view)[0].text, "Back again.");
    assert_eq!(view.session.interrupted, [first_id, queued_id], "a later reply leaves the record");
    let seen: Vec<String> =
        app.fakes.model.last_context().messages.iter().map(|m| m.text().to_string()).collect();
    let note = "[The user stopped your reply to this message before it finished.]";
    assert_eq!(
        seen[..2],
        [format!("hi\n\n{note}"), format!("and more\n\n{note}")],
        "in order, before the new one"
    );
    assert!(seen[2].ends_with("still there?") && !seen[2].contains(note));
}

#[tokio::test]
async fn cancelling_with_nothing_running_changes_nothing() {
    let app = App::new();
    let id = app.send(None, "hi").await;
    app.sessions.cancel(&id);
    app.sessions.cancel(&SessionId("nowhere".into()));

    assert_eq!(replies(&app.session(&id).await).len(), 1);
}

mod linked_tasks {
    use super::*;
    use pa_application::port::inbound::{Approvals, TaskCreation, Tasks};
    use pa_application::port::outbound::{SyncStore, TaskStore};
    use pa_domain::connector::ApprovalChoice;
    use pa_domain::tasks::{RemoteProject, RemoteTask};

    /// A linked Project with a Linked Task, and the Task "Mine" that is not linked.
    async fn seeded(app: &App) {
        let store = &app.fakes.store;
        let project = store
            .put_linked_project(
                "acme",
                "Acme",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();
        let milk = RemoteTask {
            id: "t1".into(),
            project_id: "p1".into(),
            parent: None,
            title: "Buy milk".into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        };
        store.put_linked_task("acme", project, &milk).unwrap();
        let TaskCreation::Created(_) = app.tasks.create_task(None, "Mine", "", None).await.unwrap() else {
            panic!("not created")
        };
    }

    async fn approve_pending(app: &App) -> pa_domain::connector::PendingApproval {
        let pending = app.approvals.pending().await.unwrap();
        assert_eq!(pending.len(), 1, "one request waits");
        app.approvals.answer(pending[0].id, ApprovalChoice::Once, None, None).await.unwrap();
        app.replies.all_idle().await;
        pending.into_iter().next().unwrap()
    }

    #[tokio::test]
    async fn after_a_listing_of_linked_tasks_a_task_write_in_the_same_turn_is_asked_once() {
        let app = App::new();
        seeded(&app).await;
        app.fakes.model.call("list_tasks", "{}");
        app.fakes.model.call("mark_task_done", r#"{"task":"Mine","done":true}"#);
        app.fakes.model.reply(Ok("Done."));

        app.send(None, "what is on my list? complete Mine").await;

        let request = approve_pending(&app).await;
        assert_eq!(request.diff.as_deref(), Some("Mark task 'Mine' done"));
        let exchanges = app.fakes.model.last_turn().exchanges;
        assert!(exchanges[0].connector_content);
        assert_eq!(exchanges[1].result, "Marked the task Mine done.");
        let tasks = app.tasks.all_tasks().await.unwrap();
        assert!(tasks.iter().find(|t| t.title == "Mine").unwrap().done);
    }

    #[tokio::test]
    async fn a_delete_after_a_listing_of_linked_tasks_is_asked_also_in_the_next_turn_while_the_listing_is_in_the_context()
     {
        let app = App::new();
        seeded(&app).await;
        app.fakes.model.call("list_tasks", "{}");
        app.fakes.model.reply(Ok("Here they are."));
        let id = app.send(None, "what is on my list?").await;
        app.fakes.model.call("delete_task", r#"{"task":"Mine"}"#);
        app.fakes.model.reply(Ok("Deleted."));

        app.send(Some(&id), "delete Mine").await;

        assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 2);
        let request = approve_pending(&app).await;
        assert_eq!(request.diff.as_deref(), Some("- Delete task 'Mine' and its subtasks"));
        assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_unknown_project_answer_that_names_a_linked_project_makes_the_next_task_write_ask() {
        let app = App::new();
        seeded(&app).await;
        app.fakes.model.call("create_task", r#"{"title":"Eggs","project":"Groceries"}"#);
        app.fakes.model.call("create_task", r#"{"title":"Eggs","project":"Shopping"}"#);
        app.fakes.model.reply(Ok("Added."));

        app.send(None, "add eggs to Groceries").await;

        assert!(app.fakes.model.last_turn().exchanges[0].connector_content);
        approve_pending(&app).await;
        let exchanges = app.fakes.model.last_turn().exchanges;
        assert!(
            exchanges[1].result.starts_with("Added the task Eggs to Shopping"),
            "{}",
            exchanges[1].result
        );
    }

    #[tokio::test]
    async fn a_listing_of_linked_tasks_the_model_reads_is_cut_to_the_limit_for_connector_results() {
        let app = App::new();
        seeded(&app).await;
        let store = &app.fakes.store;
        let project = store.projects().unwrap()[0].id;
        for n in 0..3_000 {
            let task = RemoteTask {
                id: format!("x{n}"),
                project_id: "p1".into(),
                parent: None,
                title: format!("Chore number {n} {}", "word ".repeat(20)),
                description: String::new(),
                done: false,
                due: None,
                repeats: None,
            };
            store.put_linked_task("acme", project, &task).unwrap();
        }
        app.fakes.model.call("list_tasks", "{}");
        app.fakes.model.reply(Ok("Here."));

        app.send(None, "what is on my list?").await;

        let listing = &app.fakes.model.last_turn().exchanges[0].result;
        assert!(listing.contains("[Cut here"), "{}", listing.len());
        assert!(listing.len() < 200_000, "{}", listing.len());
        assert!(listing.trim_end().ends_with("</connector-data>"));
    }
}
