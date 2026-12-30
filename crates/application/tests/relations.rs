//! Facts about other people (ADR 0007, ADR 0032): Extraction writes a Fact about a named person with that person's
//! Relation as its Subject, the user links two names with an asserted link Fact, Recall and the Notebook gather the
//! Facts of linked Relations, and Erase Subject leaves no reference to the Relation.

mod support;

use pa_application::port::inbound::{Erase, Notebook, Relations, Rename, SubjectErasure};
use pa_application::port::outbound::{FactStore, RelationStore, ThreadSummaryStore};
use pa_application::testing::Fakes;
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::{AssistantMessage, Fact, Provenance, Relation, SessionId, Subject};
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
    app.relations.add_address(alexandra.id, "alexandra@example.com").await.unwrap();
    let shown: Vec<_> =
        app.fakes.store.find_by_relations(&[alexandra.id]).unwrap().iter().map(|f| f.id).collect();
    let erased = app.erase.erase_subject(alexandra.id, &shown).await.unwrap();
    assert_eq!(erased, SubjectErasure::Erased(shown));

    let store = app.fakes.store.as_ref();
    assert!(store.addresses().unwrap().is_empty(), "the Relation's addresses go with it");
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

impl App {
    /// Sandy and Alexandra, linked by "Sandy is my sister Alexandra.", in an open Session.
    async fn two_linked_people(&self) -> SessionId {
        let id = self.two_people().await;
        self.fakes.model.extraction(Ok(extraction(
            "Family",
            vec![link(says(0, "Sandy is my sister Alexandra."), "Sandy", "Alexandra")],
        )));
        self.send(Some(&id), "Sandy is my sister Alexandra").await;
        id
    }
}

#[tokio::test]
async fn the_list_names_each_relation_with_its_fact_count_and_the_current_links_that_join_it() {
    let app = App::new();
    app.two_linked_people().await;

    let listed = app.relations.list().await.unwrap();

    let names: Vec<&str> = listed.iter().map(|l| l.relation.name.as_str()).collect();
    assert_eq!(names, ["Alexandra", "Sandy"]);
    let link = app.fact("Sandy is my sister Alexandra.");
    assert_eq!(listed[0].facts, 1);
    assert_eq!(listed[1].facts, 1, "a link Fact is listed as a link, not counted as a Fact");
    assert_eq!(listed[0].links.len(), 1);
    assert_eq!(listed[0].links[0].fact.id, link.id);
    assert_eq!(listed[0].links[0].other, app.relation("Sandy"));
    assert_eq!(listed[1].links[0].other, app.relation("Alexandra"));
}

#[tokio::test]
async fn a_superseded_link_is_not_listed_as_a_link() {
    let app = App::new();
    let id = app.two_linked_people().await;
    app.fakes.model.extraction(Ok(ExtractionReply { supersedes: vec![2], ..extraction("Family", vec![]) }));
    app.send(Some(&id), "No wait, Sandy is not Alexandra").await;

    assert!(app.relations.list().await.unwrap().iter().all(|l| l.links.is_empty()));
}

#[tokio::test]
async fn held_lists_what_erase_of_the_relation_destroys_and_nothing_for_an_unknown_relation() {
    let app = App::new();
    app.two_linked_people().await;
    let alexandra = app.relation("Alexandra");

    let held = app.relations.held(alexandra.id).await.unwrap().unwrap();

    let statements: Vec<&str> = held.iter().map(|f| f.statement.as_str()).collect();
    assert_eq!(statements, ["My sister Alexandra moves to Utrecht.", "Sandy is my sister Alexandra."]);
    assert_eq!(app.relations.held(pa_domain::model::RelationId::mint()).await.unwrap(), None);
}

#[tokio::test]
async fn erase_subject_erases_nothing_when_the_relation_holds_a_fact_the_confirmation_did_not_list() {
    let app = App::new();
    app.two_linked_people().await;
    let alexandra = app.relation("Alexandra");
    let shown = [app.fact("My sister Alexandra moves to Utrecht.").id];

    assert_eq!(app.erase.erase_subject(alexandra.id, &shown).await.unwrap(), SubjectErasure::Changed);
    assert_eq!(app.statements().len(), 3);
    assert!(RelationStore::find(app.fakes.store.as_ref(), alexandra.id).unwrap().is_some());
    assert_eq!(
        app.erase.erase_subject(pa_domain::model::RelationId::mint(), &[]).await.unwrap(),
        SubjectErasure::Unknown
    );
}

#[tokio::test]
async fn erasing_one_link_fact_undoes_the_link_and_keeps_both_relations_and_their_facts() {
    let app = App::on(Fakes::new().with_folder(), settings());
    let id = app.two_linked_people().await;
    app.notebook.update().await;
    assert!(app.fakes.folder.as_ref().unwrap().get("Relations/Alexandra · Sandy.md").is_some());

    app.erase.erase(app.fact("Sandy is my sister Alexandra.").id).await.unwrap();
    app.close(&id).await;

    assert_eq!(app.recall_for("How is Sandy?").await, ["Sandy plays chess."]);
    assert!(app.relations.list().await.unwrap().iter().all(|l| l.links.is_empty() && l.facts == 1));
    let folder = app.fakes.folder.as_ref().unwrap();
    assert!(folder.get("Relations/Alexandra · Sandy.md").is_none(), "{:?}", folder.paths());
    assert!(folder.get("Relations/Sandy.md").is_some(), "{:?}", folder.paths());
    assert!(folder.get("Relations/Alexandra.md").is_some(), "{:?}", folder.paths());
}

#[tokio::test]
async fn a_rename_keeps_the_facts_and_moves_the_notebook_page_to_the_new_name() {
    let app = App::on(Fakes::new().with_folder(), settings());
    app.fakes.model.extraction(Ok(extraction("Family", vec![about("Elis", says(0, "Elis plays chess."))])));
    app.send(None, "Elis plays chess").await;
    app.notebook.update().await;
    let elis = app.relation("Elis");

    let renamed = app.relations.rename(elis.id, "  Alice ").await.unwrap();

    assert_eq!(renamed, Rename::Renamed(Relation { id: elis.id, name: "Alice".into() }));
    assert_eq!(app.fact("Elis plays chess.").subject, Subject::Relation(elis.id));
    let folder = app.fakes.folder.as_ref().unwrap();
    assert!(folder.get("Relations/Alice.md").is_some(), "{:?}", folder.paths());
    assert!(folder.get("Relations/Elis.md").is_none(), "{:?}", folder.paths());
}

#[tokio::test]
async fn a_rename_to_the_name_of_another_relation_or_to_nothing_is_refused() {
    let app = App::new();
    app.two_people().await;
    let (sandy, alexandra) = (app.relation("Sandy"), app.relation("Alexandra"));

    assert_eq!(app.relations.rename(sandy.id, "alexandra").await.unwrap(), Rename::Taken(alexandra));
    assert_eq!(app.relations.rename(sandy.id, " ").await.unwrap(), Rename::Blank);
    assert_eq!(
        app.relations.rename(pa_domain::model::RelationId::mint(), "Bob").await.unwrap(),
        Rename::Unknown
    );
    assert_eq!(app.relation("Sandy"), sandy);
}
