//! Erase as the user asks for it (ADR 0013): a find step that destroys nothing, then an erase of what the user
//! confirmed.

mod support;

use pa_application::port::inbound::Erase;
use pa_application::port::outbound::{FactStore, ThreadSummaryStore};
use pa_domain::model::{Fact, FactId};
use support::{App, extraction, says};

fn statements_of(facts: &[Fact]) -> Vec<&str> {
    facts.iter().map(|f| f.statement.as_str()).collect()
}

#[tokio::test]
async fn the_find_step_returns_the_matching_facts_superseded_ones_included_and_erases_nothing() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![
            says(0, "Mary lives in Lisbon."),
            says(0, "Mary works at a bakery."),
            says(0, "I bike to work."),
        ],
    )));
    app.send(None, "about Mary").await;
    let lisbon = app.fakes.store.facts()[0].clone();
    app.fakes.store.supersede(lisbon.id, "2026-10-01T00:00:00Z".parse().unwrap()).unwrap();

    let found = app.erase.find("remove what I said about Mary").await.unwrap();

    let mut found = statements_of(&found);
    found.sort();
    assert_eq!(found, ["Mary lives in Lisbon.", "Mary works at a bakery."]);
    assert_eq!(app.fakes.store.facts().len(), 3);
}

#[tokio::test]
async fn the_find_step_also_finds_by_meaning_when_no_word_is_shared() {
    let app = App::new();
    app.fakes.model.embed_with(|text| {
        if text.contains("sister") || text.contains("Mary") { vec![1.0, 0.0] } else { vec![0.0, 1.0] }
    });
    app.fakes
        .model
        .extraction(Ok(extraction("Family", vec![says(0, "Mary lives in Lisbon."), says(0, "I bike.")])));
    app.send(None, "about Mary").await;

    let found = app.erase.find("my sister").await.unwrap();

    assert_eq!(statements_of(&found), ["Mary lives in Lisbon."]);
}

#[tokio::test]
async fn the_find_step_without_the_embedding_model_still_finds_by_keyword() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("Family", vec![says(0, "Mary lives in Lisbon.")])));
    app.send(None, "about Mary").await;

    assert_eq!(statements_of(&app.erase.find("Mary").await.unwrap()), ["Mary lives in Lisbon."]);
    assert!(app.erase.find("   ").await.unwrap().is_empty());
}

#[tokio::test]
async fn erasing_the_confirmed_facts_destroys_each_once_and_writes_their_summary_again() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction(
        "Move",
        vec![says(0, "We move in March."), says(0, "We rent a van."), says(0, "The flat has a balcony.")],
    )));
    let id = app.send(None, "move").await;
    app.close(&id).await;
    let facts = app.fakes.store.facts();
    let thread = facts[0].thread_id.unwrap();
    let unknown = FactId::mint();

    app.fakes.model.summary(Ok("A flat with a balcony."));
    let erased = app.erase.erase_all(&[facts[0].id, facts[1].id, facts[0].id, unknown]).await.unwrap();

    assert_eq!(erased, [facts[0].id, facts[1].id]);
    assert_eq!(app.statements(), ["The flat has a balcony."]);
    let summary = ThreadSummaryStore::find(app.fakes.store.as_ref(), thread).unwrap().unwrap();
    assert_eq!(summary.text, "A flat with a balcony.");
    assert_eq!(summary.made_from, [facts[2].id]);
}

#[tokio::test]
async fn erasing_only_ids_of_no_fact_erases_nothing() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction("Move", vec![says(0, "We move in March.")])));
    app.send(None, "move").await;

    assert!(app.erase.erase_all(&[FactId::mint()]).await.unwrap().is_empty());
    assert_eq!(app.statements(), ["We move in March."]);
}
