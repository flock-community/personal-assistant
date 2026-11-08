//! Facts about other people (ADR 0007, ADR 0032): Extraction writes a Fact about a named person with that person's
//! Relation as its Subject, the user links two names with an asserted link Fact, Recall and the Notebook gather the
//! Facts of linked Relations, and Erase Subject leaves no reference to the Relation.

mod support;

use pa_application::port::inbound::{Erase, Notebook, RelationLink, Relations, RenameOutcome};
use pa_application::port::outbound::{FactStore, RelationStore, ThreadSummaryStore};
use pa_application::testing::Fakes;
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::{AssistantMessage, Fact, Provenance, Relation, RelationId, SessionId, Subject};
use support::{App, extraction, replies, says, settings};

fn about(name: &str, statement: ExtractedStatement) -> ExtractedStatement {
    ExtractedStatement { about: name.into(), ..statement }
}

fn link(statement: ExtractedStatement, name: &str, other: &str) -> ExtractedStatement {
    ExtractedStatement { about: name.into(), same_as: other.into(), ..statement }
}

impl App {
    fn relation(&self, name: &str) -> Relation {
        let relations = RelationStore::all(self.fakes.store.as_ref()).unwrap();
        relations.into_iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name} is a Relation"))
    }

    fn fact(&self, statement: &str) -> Fact {
        self.fakes.store.facts().into_iter().find(|f| f.statement == statement).expect("the Fact is stored")
    }

    fn recalled(&self, reply: &AssistantMessage) -> Vec<String> {
        let facts = self.fakes.store.facts();
        reply
            .recalled
            .iter()
            .filter_map(|id| facts.iter().find(|f| f.id == *id))
            .map(|f| f.statement.clone())
            .collect()
    }

    /// Opens a new Session with one Message and returns the statements its reply recalled.
    async fn recall_for(&self, text: &str) -> Vec<String> {
        let id = self.send(None, text).await;
        let mut recalled = self.recalled(&replies(&self.session(&id).await)[0]);
        recalled.sort();
        recalled
    }

    /// Sandy plays chess and Alexandra moves to Utrecht, said in one Session that is then closed.
    async fn two_people(&self) -> SessionId {
        self.fakes
            .model
            .extraction(Ok(extraction("Family", vec![about("Sandy", says(0, "Sandy plays chess."))])));
        let id = self.send(None, "Sandy plays chess").await;
        self.fakes.model.extraction(Ok(extraction(
            "Family",
            vec![about("Alexandra", says(0, "My sister Alexandra moves to Utrecht."))],
        )));
        self.send(Some(&id), "My sister Alexandra moves to Utrecht").await;
        id
    }
}

#[tokio::test]
async fn a_statement_about_a_named_person_is_an_asserted_fact_about_the_relation_of_that_name() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![ExtractedStatement {
            backstory: true,
            ..about("Alexandra", says(0, "My sister Alexandra moves to Utrecht."))
        }],
    )));
    app.send(None, "my sister Alexandra moves to Utrecht").await;

    let fact = app.fact("My sister Alexandra moves to Utrecht.");
    assert_eq!(fact.subject, Subject::Relation(app.relation("Alexandra").id));
    assert_eq!(fact.provenance, Provenance::Asserted);
    assert_eq!(fact.part, None, "a Fact about a Relation is not Backstory");
    assert!(fact.thread_id.is_some());
    assert_eq!(fact.linked_to, None);
}

#[tokio::test]
async fn a_statement_about_the_user_that_mentions_someone_stays_about_the_user() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![ExtractedStatement { backstory: true, ..says(0, "Alexandra is my sister.") }],
    )));
    app.send(None, "Alexandra is my sister").await;

    assert_eq!(app.fact("Alexandra is my sister.").subject, Subject::User);
    assert!(RelationStore::all(app.fakes.store.as_ref()).unwrap().is_empty());
}

#[tokio::test]
async fn a_name_in_another_case_is_the_same_relation_and_another_spelling_is_another() {
    let app = App::new();
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![
            about("Alexandra", says(0, "Alexandra moves to Utrecht.")),
            about("alexandra", says(0, "alexandra has two kids.")),
            about("Alex", says(0, "Alex plays chess.")),
        ],
    )));
    app.send(None, "Alexandra moves, alexandra has kids, Alex plays chess").await;

    let relations = RelationStore::all(app.fakes.store.as_ref()).unwrap();
    assert_eq!(relations.len(), 2);
    assert_eq!(app.fact("Alexandra moves to Utrecht.").subject, app.fact("alexandra has two kids.").subject);
    assert_ne!(app.fact("Alexandra moves to Utrecht.").subject, app.fact("Alex plays chess.").subject);
}

#[tokio::test]
async fn two_names_stay_two_relations_and_recall_for_one_does_not_bring_the_other() {
    let app = App::new();
    let id = app.two_people().await;
    app.close(&id).await;

    assert_ne!(
        app.fact("Sandy plays chess.").subject,
        app.fact("My sister Alexandra moves to Utrecht.").subject
    );
    assert_eq!(app.recall_for("How is Sandy?").await, ["Sandy plays chess."]);
    assert!(app.fakes.store.facts().iter().all(|f| f.linked_to.is_none()));
    assert!(app.last_system().contains("Never suggest that two names refer to the same person."));
    assert!(
        app.fakes
            .model
            .last_extraction_prompt()
            .instruction
            .contains("Never decide yourself that two names are one person, and never ask.")
    );
}

#[tokio::test]
async fn the_user_links_two_names_with_an_asserted_link_fact_and_recall_for_either_name_returns_both_sets() {
    let app = App::new();
    let id = app.two_people().await;
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra")],
    )));
    app.send(Some(&id), "Sandy is my sister Alexandra, by the way").await;
    app.close(&id).await;

    let link = app.fact("Sandy is my sister Alexandra.");
    assert_eq!(link.provenance, Provenance::Asserted);
    assert_eq!(link.subject, Subject::Relation(app.relation("Sandy").id));
    assert_eq!(link.linked_to, Some(app.relation("Alexandra").id));
    let both =
        ["My sister Alexandra moves to Utrecht.", "Sandy is my sister Alexandra.", "Sandy plays chess."];
    assert_eq!(app.recall_for("How is Sandy?").await, both);
    assert_eq!(app.recall_for("How is Alexandra?").await, both);
}

#[tokio::test]
async fn a_superseded_link_joins_nothing() {
    let app = App::new();
    let id = app.two_people().await;
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra")],
    )));
    app.send(Some(&id), "Sandy is my sister Alexandra").await;
    // Known facts are the current Facts of the Session's Messages, oldest first: the link is the third.
    app.fakes.model.extraction(Ok(ExtractionReply { supersedes: vec![2], ..extraction("Family", vec![]) }));
    app.send(Some(&id), "No wait, Sandy is not Alexandra").await;
    app.close(&id).await;

    assert!(!app.fact("Sandy is my sister Alexandra.").is_current());
    assert_eq!(app.recall_for("How is Sandy?").await, ["Sandy plays chess."]);
}

#[tokio::test]
async fn a_name_linked_to_itself_links_nothing() {
    let app = App::new();
    app.fakes
        .model
        .extraction(Ok(extraction("Family", vec![link(says(0, "Sandy is Sandy."), "Sandy", "sandy")])));
    app.send(None, "Sandy is sandy").await;

    assert_eq!(app.fact("Sandy is Sandy.").linked_to, None);
    assert_eq!(RelationStore::all(app.fakes.store.as_ref()).unwrap().len(), 1);
}

#[tokio::test]
async fn the_notebook_gathers_the_facts_of_linked_relations_on_one_page_named_after_both() {
    let app = App::on(Fakes::new().with_folder(), settings());
    let id = app.two_people().await;
    app.notebook.update().await;
    let paths = app.fakes.folder.as_ref().unwrap().paths();
    assert!(paths.contains(&"Relations/Sandy.md".to_string()), "{paths:?}");
    assert!(paths.contains(&"Relations/Alexandra.md".to_string()), "{paths:?}");

    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra")],
    )));
    app.send(Some(&id), "Sandy is my sister Alexandra").await;
    app.notebook.update().await;

    let folder = app.fakes.folder.as_ref().unwrap();
    let page = folder.get("Relations/Alexandra · Sandy.md").unwrap_or_else(|| panic!("{:?}", folder.paths()));
    for statement in
        ["Sandy plays chess.", "My sister Alexandra moves to Utrecht.", "Sandy is my sister Alexandra."]
    {
        assert!(page.contains(statement), "{page}");
    }
    assert!(folder.get("Relations/Sandy.md").is_none());
    assert!(folder.get("index.md").unwrap().contains("[[Relations/Alexandra · Sandy|Alexandra · Sandy]]"));
}

#[tokio::test]
async fn erase_subject_destroys_the_facts_about_the_relation_the_links_that_name_it_and_the_relation_and_leaves_no_reference()
 {
    let app = App::new();
    let id = app.two_people().await;
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![
            link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra"),
            says(0, "I visit Alexandra on Sunday."),
        ],
    )));
    app.send(Some(&id), "Sandy is Alexandra, and I visit her on Sunday").await;
    app.fakes.model.summary(Ok("Alexandra moves to Utrecht; Sandy plays chess."));
    app.close(&id).await;
    let alexandra = app.relation("Alexandra");
    let thread = app.fact("Sandy plays chess.").thread_id.unwrap();
    let summary = ThreadSummaryStore::find(app.fakes.store.as_ref(), thread).unwrap().unwrap();
    assert!(summary.made_from.contains(&app.fact("My sister Alexandra moves to Utrecht.").id));

    app.fakes.model.summary(Ok("Sandy plays chess."));
    let erased = app.erase.erase_subject(alexandra.id).await.unwrap().expect("Alexandra is a Relation");
    assert_eq!(erased.len(), 2);

    let store = app.fakes.store.as_ref();
    assert!(store.find_by_relations(&[alexandra.id]).unwrap().is_empty());
    assert!(app.fakes.store.facts().iter().all(|f| !f.relations().contains(&alexandra.id)));
    assert_eq!(RelationStore::find(store, alexandra.id).unwrap(), None);
    let mut kept = app.statements();
    kept.sort();
    assert_eq!(kept, ["I visit Alexandra on Sunday.", "Sandy plays chess."]);
    let rewritten = ThreadSummaryStore::find(store, thread).unwrap().unwrap();
    assert_eq!(rewritten.text, "Sandy plays chess.");
    assert!(rewritten.made_from.iter().all(|id| store.find_by_id(*id).unwrap().is_some()));
}

#[tokio::test]
async fn erase_subject_of_an_unknown_relation_erases_nothing() {
    let app = App::new();
    app.two_people().await;

    assert_eq!(app.erase.erase_subject(RelationId::mint()).await.unwrap(), None);
    assert_eq!(app.statements().len(), 2);
}

#[tokio::test]
async fn the_relations_list_counts_the_facts_about_each_name_and_shows_its_current_links() {
    let app = App::new();
    let id = app.two_people().await;
    app.fakes.model.extraction(Ok(extraction(
        "Family",
        vec![link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra")],
    )));
    app.send(Some(&id), "Sandy is my sister Alexandra").await;
    let link_fact = app.fact("Sandy is my sister Alexandra.").id;

    let listed = app.relations.list().await.unwrap();

    let summary: Vec<(&str, usize, &[RelationLink])> =
        listed.iter().map(|s| (s.relation.name.as_str(), s.facts, s.links.as_slice())).collect();
    assert_eq!(
        summary,
        [
            ("Alexandra", 1, &[RelationLink { fact_id: link_fact, name: "Sandy".into() }][..]),
            ("Sandy", 1, &[RelationLink { fact_id: link_fact, name: "Alexandra".into() }][..]),
        ]
    );

    app.erase.erase(link_fact).await.unwrap();
    assert!(
        app.relations.list().await.unwrap().iter().all(|s| s.links.is_empty()),
        "an undone link joins nothing"
    );
}

#[tokio::test]
async fn a_misheard_name_is_renamed_and_a_name_another_relation_has_is_refused() {
    let app = App::new();
    app.two_people().await;
    let sandy = app.relation("Sandy");

    assert_eq!(
        app.relations.rename(sandy.id, "alexandra").await.unwrap(),
        RenameOutcome::Taken(app.relation("Alexandra"))
    );
    let renamed = app.relations.rename(sandy.id, "Sandra").await.unwrap();

    assert_eq!(renamed, RenameOutcome::Renamed(Relation { id: sandy.id, name: "Sandra".into() }));
    assert_eq!(app.relation("Sandra").id, sandy.id);
    assert_eq!(
        app.fact("Sandy plays chess.").subject,
        Subject::Relation(sandy.id),
        "the Statement is not rewritten"
    );
    assert_eq!(app.relations.rename(RelationId::mint(), "Sam").await.unwrap(), RenameOutcome::Unknown);
}
