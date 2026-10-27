mod support;

use pa_application::port::inbound::Erase;
use pa_application::port::outbound::{FactStore, ModelError, SessionRepository, ThreadSummaryStore};
use pa_application::service::EmbeddingBackfill;
use pa_application::settings::ContextParts;
use pa_domain::consolidation::INSTRUCTION_START;
use pa_domain::extraction::{Correction, ExtractedStatement, ExtractionReply};
use support::{App, extraction, replies, says};

mod extraction_at_start {
    use super::*;

    #[tokio::test]
    async fn a_reply_whose_extraction_did_not_run_gets_its_facts_after_a_restart() {
        let app = App::new();
        app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
        let id = app.send(None, "I bought a canoe").await;
        assert!(app.fakes.store.facts().is_empty());

        let restarted = app.restarted();
        restarted.fakes.model.extraction(Ok(extraction("Boats", vec![says(0, "I bought a canoe.")])));
        assert_eq!(restarted.replies.resume_pending_extractions().unwrap(), 1);
        restarted.replies.idle(&id).await;

        assert_eq!(restarted.statements(), ["I bought a canoe."]);
        assert!(restarted.fakes.store.pending_extractions().unwrap().is_empty());
        let prompt = restarted.fakes.model.last_extraction_prompt();
        assert_eq!(prompt.reply, replies(&restarted.session(&id).await)[0].text);
        assert!(prompt.instruction.contains("[0] I bought a canoe"));
    }

    #[tokio::test]
    async fn a_restarted_extraction_sees_the_preferences_as_known_facts_and_stores_a_preference_as_one() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "",
            vec![ExtractedStatement { preference: true, ..says(0, "I want to be called Jules.") }],
        )));
        app.send(None, "Call me Jules").await;
        app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
        let id = app.send(None, "Keep replies short").await;

        let restarted = app.restarted();
        restarted.fakes.model.extraction(Ok(extraction(
            "",
            vec![ExtractedStatement { preference: true, ..says(0, "I want short replies.") }],
        )));
        restarted.replies.resume_pending_extractions().unwrap();
        restarted.replies.idle(&id).await;

        let prompt = restarted.fakes.model.last_extraction_prompt();
        assert!(prompt.conversation.system.contains("I want to be called Jules."));
        assert!(prompt.instruction.contains("Known facts:\n[0] I want to be called Jules."));
        assert!(
            restarted
                .fakes
                .store
                .find_current_preferences()
                .unwrap()
                .iter()
                .any(|f| f.statement == "I want short replies.")
        );
    }

    #[tokio::test]
    async fn a_long_input_continues_after_the_chunks_whose_extraction_ran_before_the_restart() {
        let app = App::new();
        // Six paragraphs of 1,715 estimated tokens: over part 7's limit, so Extraction reads them as six chunks.
        let paragraphs: Vec<String> =
            (1..=6).map(|n| format!("{:w<6000}", format!("Paragraph {n} "))).collect();
        app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
        let id = app.send(None, &paragraphs.join("\n\n")).await;
        let reply = replies(&app.session(&id).await)[0].id;
        for _ in 0..4 {
            app.fakes.store.chunk_extracted(reply).unwrap();
        }
        let before = app.fakes.model.extraction_prompts.lock().unwrap().len();

        let restarted = app.restarted();
        restarted.replies.resume_pending_extractions().unwrap();
        restarted.replies.idle(&id).await;

        assert!(restarted.fakes.store.pending_extractions().unwrap().is_empty());
        let prompts = restarted.fakes.model.extraction_prompts.lock().unwrap()[before..].to_vec();
        assert_eq!(prompts.len(), 2);
        assert!(prompts[0].instruction.contains("part 5 of 6"));
        assert!(prompts[0].instruction.contains(&format!("Messages:\n[0] {}", paragraphs[4])));
        assert!(prompts[1].instruction.contains("part 6 of 6"));
        assert!(prompts[1].instruction.contains(&format!("Messages:\n[0] {}", paragraphs[5])));
    }

    #[tokio::test]
    async fn output_that_does_not_parse_marks_the_extraction_done_and_writes_nothing() {
        let app = App::new();
        app.fakes.model.extraction(Err(ModelError::UnparseableExtraction));
        app.send(None, "hi").await;

        assert!(app.fakes.store.pending_extractions().unwrap().is_empty());
        assert!(app.fakes.store.facts().is_empty());
    }

    #[tokio::test]
    async fn an_extraction_the_model_could_not_answer_stays_pending_for_the_next_start() {
        let app = App::new();
        app.fakes.model.extraction(Err(ModelError::Failed("down".into())));
        let id = app.send(None, "hi").await;

        let pending = app.fakes.store.pending_extractions().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].session_id, id);
        assert_eq!(pending[0].chunks_done, 0);
    }
}

mod consolidation {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_write_after_a_close_and_a_write_the_caller_waits_for_run_one_at_a_time() {
        use pa_application::port::inbound::Sessions;
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("House move", vec![says(0, "We move in March.")])));
        let house = app.send(None, "We move in March").await;
        app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Acme.")])));
        app.send(None, "I work at Acme").await;
        let thread_of = |statement: &str| {
            app.fakes.store.facts().into_iter().find(|f| f.statement == statement).unwrap().thread_id.unwrap()
        };
        let (house_thread, work_thread) = (thread_of("We move in March."), thread_of("I work at Acme."));
        app.fakes.model.summaries_take(std::time::Duration::from_millis(200));

        app.sessions.close(&house).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        ThreadSummaryStore::mark_pending(app.fakes.store.as_ref(), &[work_thread]).unwrap();
        app.consolidation_idle().await;
        app.consolidation_idle().await;

        let store = app.fakes.store.as_ref();
        assert!(ThreadSummaryStore::find(store, house_thread).unwrap().is_some());
        assert!(ThreadSummaryStore::find(store, work_thread).unwrap().is_some());
        assert_eq!(app.fakes.model.most_summaries_in_flight.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn closing_a_session_writes_the_summary_of_its_thread_without_its_terms_and_the_next_reply_shows_it()
     {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "House move",
            vec![
                says(0, "We move in March."),
                ExtractedStatement { term: true, ..says(0, "The flat is the Spot.") },
            ],
        )));
        let id = app.send(None, "We move in March to the Spot").await;
        app.fakes.model.summary(Ok("The move is in March."));
        app.close(&id).await;

        let prompts = app.fakes.model.summary_prompts.lock().unwrap().clone();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].instruction.starts_with(INSTRUCTION_START));
        assert!(prompts[0].facts.contains("We move in March."));
        assert!(!prompts[0].facts.contains("the Spot"));

        app.fakes.model.extraction(Ok(extraction("House move", vec![])));
        let next = app.send(None, "about the March move").await;
        app.fakes.model.extraction(Ok(extraction("House move", vec![])));
        app.send(Some(&next), "more").await;
        assert!(app.last_input().contains("Summary of House move:\nThe move is in March."));
    }

    #[tokio::test]
    async fn erasing_a_fact_writes_the_summary_made_from_it_again_from_the_facts_that_remain() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction(
            "Move",
            vec![says(0, "We move in March."), says(0, "We rent a van.")],
        )));
        let id = app.send(None, "move").await;
        app.close(&id).await;
        let thread = app.fakes.store.facts()[0].thread_id.unwrap();
        let erased = app.fakes.store.facts()[0].clone();

        app.fakes.model.summary(Ok("Only the van."));
        app.erase.erase(erased.id).await.unwrap();

        let summary = ThreadSummaryStore::find(app.fakes.store.as_ref(), thread).unwrap().unwrap();
        assert_eq!(summary.text, "Only the van.");
        assert!(!summary.made_from.contains(&erased.id));
        assert!(app.fakes.store.find_by_id(erased.id).unwrap().is_none());
    }

    #[tokio::test]
    async fn erasing_the_last_fact_of_a_thread_leaves_the_thread_without_a_summary() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Move", vec![says(0, "We move in March.")])));
        let id = app.send(None, "move").await;
        app.close(&id).await;
        let fact = app.fakes.store.facts()[0].clone();

        app.erase.erase(fact.id).await.unwrap();

        assert!(
            ThreadSummaryStore::find(app.fakes.store.as_ref(), fact.thread_id.unwrap()).unwrap().is_none()
        );
        assert!(app.fakes.store.pending().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_correct_writes_the_summary_made_from_the_corrected_fact_again() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Work", vec![says(0, "I work at Akme.")])));
        let id = app.send(None, "Akme").await;
        app.close(&id).await;
        app.fakes.model.extraction(Ok(ExtractionReply {
            corrects: vec![Correction { fact: 0, statement: "I work at Acme.".into() }],
            ..extraction("Work", vec![])
        }));
        app.fakes.model.summary(Ok("Works at Acme."));
        app.send(None, "It's Acme, I work at Akme is wrong").await;
        app.consolidation_idle().await;

        let thread = app.fakes.store.facts()[0].thread_id.unwrap();
        assert_eq!(
            ThreadSummaryStore::find(app.fakes.store.as_ref(), thread).unwrap().unwrap().text,
            "Works at Acme."
        );
        let prompts = app.fakes.model.summary_prompts.lock().unwrap().clone();
        assert!(prompts.last().unwrap().facts.contains("I work at Acme."));
    }

    #[tokio::test]
    async fn a_summary_the_model_could_not_write_stays_pending_and_is_written_at_the_next_start() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Move", vec![says(0, "We move in March.")])));
        let id = app.send(None, "move").await;
        app.fakes.model.summary(Err(ModelError::Failed("down".into())));
        app.close(&id).await;
        assert_eq!(app.fakes.store.pending().unwrap().len(), 1);

        let restarted = app.restarted();
        restarted.consolidation_idle().await;

        assert!(restarted.fakes.store.pending().unwrap().is_empty());
        let thread = restarted.fakes.store.facts()[0].thread_id.unwrap();
        assert_eq!(
            ThreadSummaryStore::find(restarted.fakes.store.as_ref(), thread).unwrap().unwrap().text,
            "Summary."
        );
    }
}

mod embedding_at_start {
    use super::*;

    #[tokio::test]
    async fn a_current_fact_without_an_embedding_is_embedded_at_start_and_a_superseded_one_is_not() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Commute", vec![says(0, "I bike.")])));
        let id = app.send(None, "bike").await;
        app.fakes.model.extraction(Ok(ExtractionReply {
            supersedes: vec![0],
            ..extraction("Commute", vec![says(0, "I take the train.")])
        }));
        app.send(Some(&id), "train").await;

        app.fakes.model.embed_with(|_| vec![1.0, 0.0]);
        let embedded = EmbeddingBackfill::new(app.fakes.ports()).embed_missing().await;

        assert_eq!(embedded, 1);
        let facts = app.fakes.store.facts();
        assert_eq!(facts[0].embedding, None);
        assert_eq!(facts[1].embedding, Some(vec![1.0, 0.0]));
    }

    #[tokio::test]
    async fn without_the_embedding_model_the_backfill_stops_and_embeds_nothing() {
        let app = App::new();
        app.fakes.model.extraction(Ok(extraction("Commute", vec![says(0, "I bike.")])));
        app.send(None, "bike").await;

        assert_eq!(EmbeddingBackfill::new(app.fakes.ports()).embed_missing().await, 0);
    }
}

mod context_parts {
    use super::*;

    async fn app_with(parts: ContextParts) -> App {
        let mut settings = support::settings();
        settings.parts = parts;
        let app = App::with_settings(settings);
        app.fakes.model.extraction(Ok(ExtractionReply {
            intent: "Plan the move".into(),
            ..extraction(
                "Move",
                vec![
                    ExtractedStatement { backstory: true, ..says(0, "I live in Utrecht.") },
                    says(0, "We move in March."),
                ],
            )
        }));
        let first = app.send(None, "I live in Utrecht and we move in March").await;
        app.fakes.model.summary(Ok("The move is in March."));
        app.close(&first).await;
        app.fakes
            .model
            .extraction(Ok(ExtractionReply { intent: "Pack".into(), ..extraction("Move", vec![]) }));
        let second = app.send(None, "packing for the March move").await;
        app.send(Some(&second), "boxes?").await;
        app
    }

    #[tokio::test]
    async fn with_all_parts_on_the_reply_sees_the_backstory_the_recalled_fact_the_thread_summary_and_the_session_state()
     {
        let app = app_with(ContextParts::ALL).await;
        assert!(app.last_system().contains("I live in Utrecht."));
        let input = app.last_input();
        assert!(input.contains("We move in March."), "{input}");
        assert!(input.contains("Summary of Move:\nThe move is in March."), "{input}");
        assert!(input.contains("Session state:\nIntent: Pack"), "{input}");
    }

    #[tokio::test]
    async fn with_backstory_off_part_2_shows_no_backstory() {
        let app = app_with(ContextParts { backstory: false, ..ContextParts::ALL }).await;
        assert!(!app.last_system().contains("What the user has told you about their life"));
    }

    #[tokio::test]
    async fn with_recalled_off_the_reply_sees_no_recalled_fact_and_stores_none_as_recalled() {
        let app = app_with(ContextParts { recalled: false, ..ContextParts::ALL }).await;
        assert!(!app.last_input().contains("Facts the user stated earlier"));
        let sessions = app.fakes.store.all().unwrap();
        assert!(sessions.iter().flat_map(|s| s.messages.iter()).all(|m| match m {
            pa_domain::model::Message::Assistant(reply) => reply.recalled.is_empty(),
            _ => true,
        }));
    }

    #[tokio::test]
    async fn with_session_state_off_the_reply_sees_no_session_state() {
        let app = app_with(ContextParts { session_state: false, ..ContextParts::ALL }).await;
        assert!(!app.last_input().contains("Session state:"));
    }

    #[tokio::test]
    async fn with_thread_summaries_off_the_reply_sees_the_thread_but_not_its_summary() {
        let app = app_with(ContextParts { thread_summaries: false, ..ContextParts::ALL }).await;
        let input = app.last_input();
        assert!(input.contains("The thread of this conversation:\n- Move"));
        assert!(!input.contains("Summary of Move"));
    }
}
