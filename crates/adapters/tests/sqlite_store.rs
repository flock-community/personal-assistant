use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{
    AddressAdd, CalendarStore, FactStore, ModeStore, RelationRename, RelationStore, SessionRepository,
    SessionStateStore, StoreError, SyncStore, TaskStore, ThreadStore, ThreadSummaryStore, Transactions,
    in_transaction,
};
use pa_domain::context::SessionState;
use pa_domain::model::{
    AssistantMessage, ClientGroupRef, Fact, FactId, Message, MessageId, Mode, ModeId, ModelPart, Provenance,
    Relation, RelationId, Session, SessionId, Subject, SubtaskId, Thread, ThreadId, ThreadSummary,
    UserMessage,
};
use pa_domain::tasks::Subtask;
use rusqlite::Connection;
use tempfile::TempDir;

struct Db {
    _dir: TempDir,
    path: PathBuf,
    store: SqliteStore,
}

fn db() -> Db {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let store = SqliteStore::open(&path).unwrap();
    Db { _dir: dir, path, store }
}

impl Db {
    fn raw(&self) -> Connection {
        Connection::open(&self.path).unwrap()
    }

    fn fts_rows(&self, id: FactId) -> i64 {
        self.raw()
            .query_row("SELECT count(*) FROM facts_fts WHERE id = ?1", [id.to_string()], |r| r.get(0))
            .unwrap()
    }

    fn fts_index_contains(&self, token: &str) -> bool {
        let raw = self.raw();
        let mut statement = raw.prepare("SELECT block FROM facts_fts_data").unwrap();
        let blocks: Vec<Option<Vec<u8>>> =
            statement.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        blocks.into_iter().flatten().any(|block| contains(&block, token.as_bytes()))
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|window| window == needle)
}

fn instant(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn fact(statement: &str) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: instant("2026-01-01T00:00:00Z"),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: Some(vec![0.1, -0.2, 0.3]),
        part: None,
        linked_to: None,
    }
}

fn about(db: &Db, name: &str) -> Subject {
    Subject::Relation(db.store.named(name).unwrap().id)
}

fn ids(facts: &[Fact]) -> Vec<FactId> {
    facts.iter().map(|f| f.id).collect()
}

mod facts {
    use super::*;

    #[test]
    fn round_trips_a_fact_without_embedding_with_its_thread_and_message() {
        let db = db();
        let thread = Thread { id: ThreadId::mint(), name: "Move".into() };
        ThreadStore::save(&db.store, &thread).unwrap();
        let saved = Fact { embedding: None, thread_id: Some(thread.id), ..fact("We move in March") };
        FactStore::save(&db.store, &saved).unwrap();

        assert_eq!(db.store.find_by_id(saved.id).unwrap(), Some(saved));
    }

    #[test]
    fn round_trips_a_relation_subject_with_a_closed_validity_interval_and_an_embedding() {
        let db = db();
        let saved = Fact {
            subject: about(&db, "Anouk"),
            valid_to: Some(instant("2026-06-01T00:00:00Z")),
            ..fact("Anouk lives in Lisbon")
        };
        FactStore::save(&db.store, &saved).unwrap();

        assert_eq!(db.store.find_by_id(saved.id).unwrap(), Some(saved));
    }

    #[test]
    fn a_superseded_fact_keeps_its_history_but_leaves_the_current_facts_of_its_thread() {
        let db = db();
        let thread = Thread { id: ThreadId::mint(), name: "Move".into() };
        ThreadStore::save(&db.store, &thread).unwrap();
        let old = Fact { thread_id: Some(thread.id), ..fact("March") };
        let new =
            Fact { thread_id: Some(thread.id), valid_from: instant("2026-02-01T00:00:00Z"), ..fact("May") };
        FactStore::save(&db.store, &old).unwrap();
        FactStore::save(&db.store, &new).unwrap();

        db.store.supersede(old.id, instant("2026-02-01T00:00:00Z")).unwrap();

        assert_eq!(ids(&db.store.find_current_by_thread(thread.id, 10).unwrap()), [new.id]);
        assert_eq!(
            db.store.find_by_id(old.id).unwrap().unwrap().valid_to,
            Some(instant("2026-02-01T00:00:00Z"))
        );
    }

    #[test]
    fn the_current_preferences_backstory_and_terms_are_those_not_superseded_newest_first() {
        let db = db();
        let thread = Thread { id: ThreadId::mint(), name: "Work".into() };
        ThreadStore::save(&db.store, &thread).unwrap();
        let at = |day: &str| instant(&format!("2026-01-{day}T00:00:00Z"));
        let older = Fact { part: Some(ModelPart::Preference), valid_from: at("01"), ..fact("tea") };
        let newer = Fact { part: Some(ModelPart::Preference), valid_from: at("02"), ..fact("coffee") };
        let gone = Fact { part: Some(ModelPart::Preference), valid_to: Some(at("03")), ..fact("water") };
        let backstory = Fact { part: Some(ModelPart::Backstory), ..fact("nurse") };
        let inferred =
            Fact { part: Some(ModelPart::Backstory), provenance: Provenance::Inferred, ..fact("tired") };
        let term = Fact { part: Some(ModelPart::Term), thread_id: Some(thread.id), ..fact("PI") };
        for f in [&older, &newer, &gone, &backstory, &inferred, &term] {
            FactStore::save(&db.store, f).unwrap();
        }

        assert_eq!(ids(&db.store.find_current_preferences().unwrap()), [newer.id, older.id]);
        assert_eq!(ids(&db.store.find_current_backstory().unwrap()), [backstory.id]);
        assert_eq!(ids(&db.store.find_current_terms(thread.id).unwrap()), [term.id]);
    }

    #[test]
    fn keyword_search_finds_a_fact_that_shares_one_word_with_a_message() {
        let db = db();
        let saved = fact("The move is planned for March");
        FactStore::save(&db.store, &fact("The user prefers tea")).unwrap();
        FactStore::save(&db.store, &saved).unwrap();

        assert_eq!(
            ids(&db.store.search_by_keyword("When do we move house again?", 10, 0.0).unwrap()),
            [saved.id]
        );
    }

    #[test]
    fn keyword_search_finds_a_fact_whose_statement_has_another_inflection_in_dutch_or_english() {
        let db = db();
        let bike = fact("Mijn fiets is vorige maand gestolen bij het station.");
        let insurance = fact("My car insurance renews on 1 November.");
        FactStore::save(&db.store, &bike).unwrap();
        FactStore::save(&db.store, &insurance).unwrap();

        assert_eq!(ids(&db.store.search_by_keyword("Hoeveel fietsen?", 10, 0.0).unwrap()), [bike.id]);
        assert_eq!(
            ids(&db.store.search_by_keyword("Any insurances renewing?", 10, 0.0).unwrap()),
            [insurance.id]
        );
    }

    #[test]
    fn keyword_search_ranks_the_exact_word_above_another_inflection_of_it() {
        let db = db();
        let inflected = fact("We discussed the meetings with Pieter");
        let exact = fact("We discussed the meeting with Pieter");
        FactStore::save(&db.store, &inflected).unwrap();
        FactStore::save(&db.store, &exact).unwrap();

        assert_eq!(ids(&db.store.search_by_keyword("meeting", 10, 0.0).unwrap()), [exact.id, inflected.id]);
    }

    #[test]
    fn keyword_search_leaves_out_a_superseded_fact() {
        let db = db();
        let superseded =
            Fact { valid_to: Some(instant("2026-02-01T00:00:00Z")), ..fact("The move is planned for March") };
        let current = fact("The move is planned for May");
        FactStore::save(&db.store, &superseded).unwrap();
        FactStore::save(&db.store, &current).unwrap();

        assert_eq!(ids(&db.store.search_by_keyword("move", 10, 0.0).unwrap()), [current.id]);
    }

    #[test]
    fn keyword_search_puts_the_fact_that_shares_the_most_words_first() {
        let db = db();
        let weak = fact("The user bought a house in Utrecht last year");
        let strong = fact("The house move to Amsterdam is planned for March");
        FactStore::save(&db.store, &weak).unwrap();
        FactStore::save(&db.store, &strong).unwrap();

        assert_eq!(
            ids(&db.store.search_by_keyword("house move Amsterdam", 10, 0.0).unwrap()),
            [strong.id, weak.id]
        );
    }

    #[test]
    fn keyword_search_keeps_every_match_at_a_minimum_score_of_zero_and_none_above_the_best_score() {
        let db = db();
        let saved = fact("The move is planned for March");
        FactStore::save(&db.store, &saved).unwrap();

        assert_eq!(ids(&db.store.search_by_keyword("move", 10, 0.0).unwrap()), [saved.id]);
        assert!(db.store.search_by_keyword("move", 10, 1_000.0).unwrap().is_empty());
    }

    #[test]
    fn keyword_search_returns_at_most_limit_facts() {
        let db = db();
        for i in 0..3 {
            FactStore::save(&db.store, &fact(&format!("The move is planned, note {i}"))).unwrap();
        }
        assert_eq!(db.store.search_by_keyword("move", 2, 0.0).unwrap().len(), 2);
    }

    #[test]
    fn keyword_search_handles_punctuation_and_reserved_words_without_failing() {
        for token in ["secret-code", "x:y", "user's", "\"quoted", "NEAR"] {
            let db = db();
            let saved = fact(&format!("A fact mentioning {token} in its statement"));
            FactStore::save(&db.store, &saved).unwrap();

            assert_eq!(ids(&db.store.search_by_keyword(token, 10, 0.0).unwrap()), [saved.id], "{token}");
        }
    }

    #[test]
    fn keyword_search_returns_nothing_for_blank_input_or_only_stopwords() {
        let db = db();
        FactStore::save(&db.store, &fact("The move is planned for March")).unwrap();
        for query in ["", "   ", "? - !", "What did we do?"] {
            assert!(db.store.search_by_keyword(query, 10, 0.0).unwrap().is_empty(), "{query}");
        }
    }

    #[test]
    fn keyword_search_no_longer_matches_on_shared_stopwords_alone() {
        let db = db();
        FactStore::save(&db.store, &fact("I practise the cello for half an hour most evenings")).unwrap();
        let saved = fact("My physio wants me to check my knee exercises");
        FactStore::save(&db.store, &saved).unwrap();

        assert_eq!(
            ids(&db.store.search_by_keyword("What did the physio say I should be doing?", 10, 0.0).unwrap()),
            [saved.id]
        );
    }

    #[test]
    fn correct_rewrites_the_statement_and_its_full_text_entry_and_keeps_the_validity_interval() {
        let db = db();
        let misheard = Fact { embedding: Some(vec![1.0, 0.0, 0.0]), ..fact("I start at Akme") };
        FactStore::save(&db.store, &misheard).unwrap();

        db.store.correct(misheard.id, "I start at Acme", None).unwrap();

        assert_eq!(
            db.store.find_by_id(misheard.id).unwrap(),
            Some(Fact { statement: "I start at Acme".into(), embedding: None, ..misheard.clone() })
        );
        assert_eq!(ids(&db.store.search_by_keyword("Acme", 10, 0.0).unwrap()), [misheard.id]);
        assert!(!db.fts_index_contains("akme"));
        assert!(!db.fts_index_contains("akm"));
        assert_eq!(ids(&db.store.search_by_keyword("Acmes", 10, 0.0).unwrap()), [misheard.id]);
    }

    #[test]
    fn correct_with_an_embedding_stores_the_embedding_of_the_new_statement() {
        let db = db();
        let misheard = Fact { embedding: Some(vec![1.0, 0.0, 0.0]), ..fact("I start at Akme") };
        FactStore::save(&db.store, &misheard).unwrap();

        db.store.correct(misheard.id, "I start at Acme", Some(&[0.0, 1.0, 0.0])).unwrap();

        assert_eq!(db.store.find_by_id(misheard.id).unwrap().unwrap().embedding, Some(vec![0.0, 1.0, 0.0]));
    }

    #[test]
    fn erase_removes_the_fact_and_its_fts_entry_and_it_no_longer_appears_in_search() {
        let db = db();
        let kept = fact("The user prefers dark mode");
        let erased = fact("The user prefers tea");
        FactStore::save(&db.store, &kept).unwrap();
        FactStore::save(&db.store, &erased).unwrap();

        FactStore::erase(&db.store, erased.id).unwrap();
        FactStore::erase(&db.store, FactId::mint()).unwrap();

        assert_eq!(db.store.find_by_id(erased.id).unwrap(), None);
        assert_eq!(db.store.find_by_id(kept.id).unwrap(), Some(kept));
        assert!(db.store.search_by_keyword("tea", 10, 0.0).unwrap().is_empty());
        assert_eq!(db.fts_rows(erased.id), 0);
    }

    #[test]
    fn erase_leaves_no_trace_of_the_statement_its_stems_or_the_embedding_in_the_fts_index_or_the_database_file()
     {
        let db = db();
        let token = "zzzquockerwodgers";
        let stem = "zzzquockerwodger";
        let embedding = vec![123.456f32, -654.321, 42.4242];
        let erased = Fact {
            embedding: Some(embedding.clone()),
            ..fact(&format!("A fact mentioning {token} in its statement"))
        };
        FactStore::save(&db.store, &erased).unwrap();
        for i in 0..5 {
            FactStore::save(&db.store, &fact(&format!("A filler fact number {i}"))).unwrap();
        }
        assert_eq!(ids(&db.store.search_by_keyword(stem, 10, 0.0).unwrap()), [erased.id]);

        FactStore::erase(&db.store, erased.id).unwrap();

        assert!(!db.fts_index_contains(stem));
        let file = std::fs::read(&db.path).unwrap();
        let bytes: Vec<u8> = embedding.iter().flat_map(|v| v.to_le_bytes()).collect();
        assert!(!contains(&file, stem.as_bytes()));
        assert!(!contains(&file, &bytes));
    }

    #[test]
    fn saving_a_duplicate_id_fails_and_leaves_exactly_one_fts_row() {
        let db = db();
        let saved = fact("The user prefers dark mode");
        FactStore::save(&db.store, &saved).unwrap();

        assert!(
            FactStore::save(&db.store, &Fact { statement: "A different statement".into(), ..saved.clone() })
                .is_err()
        );
        assert_eq!(db.fts_rows(saved.id), 1);
    }

    #[test]
    fn save_refuses_an_inferred_fact_about_a_relation_and_accepts_the_other_combinations() {
        let db = db();
        let refused = Fact { subject: about(&db, "Anouk"), provenance: Provenance::Inferred, ..fact("x") };
        assert!(FactStore::save(&db.store, &refused).is_err());
        assert_eq!(db.store.find_by_id(refused.id).unwrap(), None);
        assert_eq!(db.fts_rows(refused.id), 0);

        let about_user = Fact { provenance: Provenance::Inferred, ..fact("y") };
        let about_relation = Fact { subject: about(&db, "Anouk"), ..fact("z") };
        FactStore::save(&db.store, &about_user).unwrap();
        FactStore::save(&db.store, &about_relation).unwrap();
        assert_eq!(db.store.find_by_id(about_user.id).unwrap(), Some(about_user));
        assert_eq!(db.store.find_by_id(about_relation.id).unwrap(), Some(about_relation));
    }

    #[test]
    fn search_by_embedding_orders_facts_by_cosine_distance_to_the_query_vector() {
        let db = db();
        let close = Fact { embedding: Some(vec![1.0, 0.0, 0.0]), ..fact("Close") };
        let medium = Fact { embedding: Some(vec![0.0, 1.0, 0.0]), ..fact("Medium") };
        let far = Fact { embedding: Some(vec![-1.0, 0.0, 0.0]), ..fact("Far") };
        for f in [&medium, &far, &close] {
            FactStore::save(&db.store, f).unwrap();
        }

        let found = db.store.search_by_embedding(&[0.9, 0.1, 0.0], 3, 2.0).unwrap();
        assert_eq!(ids(&found), [close.id, medium.id, far.id]);
    }

    #[test]
    fn search_by_embedding_leaves_out_superseded_facts_facts_without_embedding_and_facts_beyond_the_maximum_distance()
     {
        let db = db();
        let close = Fact { embedding: Some(vec![1.0, 0.0, 0.0]), ..fact("Close") };
        let superseded = Fact {
            embedding: Some(vec![1.0, 0.0, 0.0]),
            valid_to: Some(instant("2026-02-01T00:00:00Z")),
            ..fact("Old")
        };
        let far = Fact { embedding: Some(vec![0.0, 1.0, 0.0]), ..fact("Far") };
        let none = Fact { embedding: None, ..fact("None") };
        for f in [&close, &superseded, &far, &none] {
            FactStore::save(&db.store, f).unwrap();
        }

        assert_eq!(ids(&db.store.search_by_embedding(&[1.0, 0.0, 0.0], 10, 0.5).unwrap()), [close.id]);
    }

    #[test]
    fn the_history_searches_of_erase_find_superseded_facts_too() {
        let db = db();
        let superseded = Fact {
            embedding: Some(vec![1.0, 0.0, 0.0]),
            valid_to: Some(instant("2026-02-01T00:00:00Z")),
            ..fact("The move is planned for March")
        };
        let current = Fact { embedding: Some(vec![0.9, 0.1, 0.0]), ..fact("The move is planned for May") };
        let unrelated = Fact { embedding: Some(vec![0.0, 1.0, 0.0]), ..fact("I drink tea") };
        for f in [&superseded, &current, &unrelated] {
            FactStore::save(&db.store, f).unwrap();
        }

        let mut by_keyword = ids(&db.store.search_history_by_keyword("move", 10).unwrap());
        by_keyword.sort();
        let mut expected = vec![superseded.id, current.id];
        expected.sort();
        assert_eq!(by_keyword, expected);
        assert_eq!(
            ids(&db.store.search_history_by_embedding(&[1.0, 0.0, 0.0], 10, 0.5).unwrap()),
            [superseded.id, current.id]
        );
        assert!(db.store.search_history_by_keyword("the", 10).unwrap().is_empty());
    }

    #[test]
    fn find_current_without_embedding_returns_current_facts_without_one_and_set_embedding_gives_them_one() {
        let db = db();
        let missing = Fact { embedding: None, ..fact("No vector yet") };
        let superseded =
            Fact { embedding: None, valid_to: Some(instant("2026-02-01T00:00:00Z")), ..fact("Old") };
        let embedded = fact("Has a vector");
        for f in [&missing, &superseded, &embedded] {
            FactStore::save(&db.store, f).unwrap();
        }

        assert_eq!(ids(&db.store.find_current_without_embedding(10).unwrap()), [missing.id]);
        db.store.set_embedding(missing.id, &[0.5, 0.5, 0.0]).unwrap();
        assert_eq!(db.store.find_by_id(missing.id).unwrap().unwrap().embedding, Some(vec![0.5, 0.5, 0.0]));
        assert!(db.store.find_current_without_embedding(10).unwrap().is_empty());
    }
}

mod tasks {
    use pa_application::port::inbound::TaskAssignment;
    use pa_domain::model::{ApprovalId, ProjectId, TaskId};
    use pa_domain::tasks::{
        Consent, ExtensionSettings, Kept, Link, Project, RemoteProject, RemoteTask, Task,
    };

    use super::*;

    fn project(db: &Db, title: &str) -> Project {
        let project = Project {
            id: ProjectId::mint(),
            title: title.into(),
            description: String::new(),
            archived: false,
            link: None,
        };
        db.store.add_project(&project).unwrap();
        project
    }

    fn task(db: &Db, project: Option<&Project>, title: &str) -> Task {
        let task = Task {
            id: TaskId::mint(),
            project: project.map(|p| p.id),
            title: title.into(),
            description: "why".into(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
        };
        assert!(db.store.add_task(&task).unwrap());
        task
    }

    fn titles<T>(items: &[T], title: impl Fn(&T) -> &str) -> Vec<String> {
        items.iter().map(|item| title(item).to_string()).collect()
    }

    fn positions(db: &Db, table: &str) -> Vec<i64> {
        let raw = db.raw();
        let mut statement = raw.prepare(&format!("SELECT position FROM {table} ORDER BY position")).unwrap();
        statement.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn projects_keep_the_order_they_are_moved_to_with_no_gap_in_the_positions() {
        let db = db();
        let (a, _, c) = (project(&db, "A"), project(&db, "B"), project(&db, "C"));

        assert!(db.store.move_project(c.id, 0).unwrap());
        assert!(db.store.move_project(a.id, 99).unwrap());
        assert!(!db.store.move_project(ProjectId::mint(), 0).unwrap());
        assert_eq!(titles(&db.store.projects().unwrap(), |p| &p.title), ["C", "B", "A"]);
        assert_eq!(positions(&db, "projects"), [0, 1, 2]);
        project(&db, "D");
        assert_eq!(titles(&db.store.projects().unwrap(), |p| &p.title), ["C", "B", "A", "D"]);
    }

    #[test]
    fn archiving_a_project_is_stored_and_changes_no_position_of_it_or_its_tasks() {
        let db = db();
        let (work, home) = (project(&db, "Work"), project(&db, "Home"));
        task(&db, Some(&work), "Report");
        task(&db, Some(&home), "Paint");
        let before = positions(&db, "tasks");

        let archived = db.store.set_project_archived(work.id, true).unwrap().unwrap();

        assert_eq!(archived, Project { archived: true, ..work.clone() });
        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.projects().unwrap(), [archived, home.clone()]);
        assert_eq!(titles(&reopened.all_tasks().unwrap(), |t| &t.title), ["Report", "Paint"]);
        assert_eq!(positions(&db, "tasks"), before);
        assert_eq!(positions(&db, "projects"), [0, 1]);
        assert!(!db.store.set_project_archived(work.id, false).unwrap().unwrap().archived);
        assert_eq!(db.store.set_project_archived(ProjectId::mint(), true).unwrap(), None);
    }

    #[test]
    fn tasks_share_one_global_rank_across_projects_with_no_gap_in_the_positions() {
        let db = db();
        let (work, home) = (project(&db, "Work"), project(&db, "Home"));
        let one = task(&db, Some(&work), "one");
        task(&db, Some(&home), "dishes");
        let three = task(&db, None, "three");

        assert!(db.store.move_task(three.id, 0).unwrap());
        assert!(db.store.move_task(one.id, 99).unwrap());
        assert!(!db.store.move_task(TaskId::mint(), 0).unwrap());
        let all = db.store.all_tasks().unwrap();
        assert_eq!(titles(&all, |t| &t.title), ["three", "dishes", "one"]);
        assert_eq!((all[0].description.as_str(), all[0].project), ("why", None));
        assert_eq!(all[2].project, Some(work.id));
        assert_eq!(positions(&db, "tasks"), [0, 1, 2]);
        task(&db, Some(&home), "laundry");
        assert_eq!(
            titles(&db.store.all_tasks().unwrap(), |t| &t.title),
            ["three", "dishes", "one", "laundry"]
        );
    }

    #[test]
    fn a_task_of_an_unknown_project_is_not_stored() {
        let db = db();
        let orphan = Task {
            id: TaskId::mint(),
            project: Some(ProjectId::mint()),
            title: "x".into(),
            description: String::new(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
        };

        assert!(!db.store.add_task(&orphan).unwrap());
        assert!(db.store.all_tasks().unwrap().is_empty());
    }

    #[test]
    fn a_task_is_put_in_a_project_and_out_again_keeping_its_position() {
        let db = db();
        let (work, home) = (project(&db, "Work"), project(&db, "Home"));
        let loose = task(&db, None, "loose");
        task(&db, Some(&home), "dishes");

        let assigned = db.store.assign_task(loose.id, Some(work.id)).unwrap();
        assert_eq!(assigned, TaskAssignment::Assigned(Task { project: Some(work.id), ..loose.clone() }));
        db.store.assign_task(loose.id, Some(home.id)).unwrap();
        assert_eq!(db.store.all_tasks().unwrap()[0].project, Some(home.id));
        assert_eq!(db.store.assign_task(loose.id, None).unwrap(), TaskAssignment::Assigned(loose.clone()));
        assert_eq!(db.store.assign_task(TaskId::mint(), None).unwrap(), TaskAssignment::UnknownTask);
        assert_eq!(
            db.store.assign_task(loose.id, Some(ProjectId::mint())).unwrap(),
            TaskAssignment::UnknownProject
        );
        assert_eq!(db.store.all_tasks().unwrap()[0], loose);
        assert_eq!(positions(&db, "tasks"), [0, 1]);
    }

    #[test]
    fn a_project_and_a_task_are_edited_in_place() {
        let db = db();
        let work = project(&db, "Work");
        let report = task(&db, Some(&work), "report");

        let edited = db.store.edit_project(work.id, "Job", "pays").unwrap();
        assert_eq!(edited, Some(Project { title: "Job".into(), description: "pays".into(), ..work.clone() }));
        let edited = db.store.edit_task(report.id, "Q3", "", None).unwrap();
        assert_eq!(edited, Some(Task { title: "Q3".into(), description: String::new(), ..report.clone() }));
        assert_eq!(db.store.edit_project(ProjectId::mint(), "x", "").unwrap(), None);
        assert_eq!(db.store.edit_task(TaskId::mint(), "x", "", None).unwrap(), None);
        assert_eq!(db.store.projects().unwrap()[0].title, "Job");
        assert_eq!(db.store.all_tasks().unwrap()[0].title, "Q3");
    }

    #[test]
    fn deleting_a_project_leaves_its_tasks_in_none_and_closes_the_gap_in_the_positions() {
        let db = db();
        let (a, work, c) = (project(&db, "A"), project(&db, "Work"), project(&db, "C"));
        let one = task(&db, Some(&work), "one");
        task(&db, Some(&a), "two");
        task(&db, Some(&work), "three");

        assert_eq!(db.store.delete_project(work.id).unwrap(), Some(work.clone()));
        assert_eq!(db.store.delete_project(work.id).unwrap(), None);

        assert_eq!(titles(&db.store.projects().unwrap(), |p| &p.title), ["A", "C"]);
        assert_eq!(positions(&db, "projects"), [0, 1]);
        let all = db.store.all_tasks().unwrap();
        assert_eq!(titles(&all, |t| &t.title), ["one", "two", "three"]);
        assert_eq!(all.iter().map(|t| t.project).collect::<Vec<_>>(), [None, Some(a.id), None]);
        assert!(db.store.move_project(c.id, 0).unwrap());
        assert_eq!(titles(&db.store.projects().unwrap(), |p| &p.title), ["C", "A"]);
        assert!(db.store.move_task(one.id, 99).unwrap());
        assert_eq!(positions(&db, "tasks"), [0, 1, 2]);
    }

    #[test]
    fn a_task_is_marked_done_and_not_done_keeping_its_position() {
        let db = db();
        let one = task(&db, None, "one");
        task(&db, None, "two");

        assert_eq!(db.store.set_task_done(one.id, true).unwrap(), Some(Task { done: true, ..one.clone() }));
        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["one", "two"]);
        assert!(db.store.all_tasks().unwrap()[0].done);
        assert_eq!(db.store.set_task_done(one.id, false).unwrap(), Some(one.clone()));
        assert_eq!(db.store.set_task_done(TaskId::mint(), true).unwrap(), None);
    }

    #[test]
    fn a_due_day_is_stored_and_changed_and_cleared() {
        let db = db();
        let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let dated = Task {
            id: TaskId::mint(),
            project: None,
            title: "rent".into(),
            description: String::new(),
            done: false,
            due: Some(day),
            link: None,
            repeats: None,
            unsent: None,
        };
        assert!(db.store.add_task(&dated).unwrap());
        assert_eq!(db.store.all_tasks().unwrap()[0], dated);

        let later = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let edited = db.store.edit_task(dated.id, "x", "", Some(later)).unwrap().unwrap();
        assert_eq!(edited.due, Some(later));
        assert_eq!(db.store.edit_task(dated.id, "x", "", None).unwrap().unwrap().due, None);
    }

    #[test]
    fn a_task_stored_without_a_done_state_is_not_done() {
        let db = db();
        db.raw()
            .execute(
                "INSERT INTO tasks (id, title, description, position) VALUES (?1, 'old', '', 0)",
                [TaskId::mint().to_string()],
            )
            .unwrap();

        assert!(!db.store.all_tasks().unwrap()[0].done);
    }

    #[test]
    fn deleting_a_task_closes_the_gap_in_the_positions() {
        let db = db();
        let one = task(&db, None, "one");
        let two = task(&db, None, "two");
        task(&db, None, "three");

        assert_eq!(db.store.delete_task(two.id).unwrap(), Some(two.clone()));
        assert_eq!(db.store.delete_task(two.id).unwrap(), None);

        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["one", "three"]);
        assert_eq!(positions(&db, "tasks"), [0, 1]);
        task(&db, None, "four");
        assert!(db.store.move_task(one.id, 99).unwrap());
        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["three", "four", "one"]);
    }

    fn subtask(db: &Db, task: &Task, title: &str) -> Subtask {
        let subtask = Subtask {
            id: SubtaskId::mint(),
            task: task.id,
            title: title.into(),
            description: String::new(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
            below: Vec::new(),
        };
        assert!(db.store.add_subtask(&subtask).unwrap());
        subtask
    }

    #[test]
    fn subtasks_are_ordered_within_their_task_with_no_gap_and_leave_the_global_rank_alone() {
        let db = db();
        let (one, two) = (task(&db, None, "one"), task(&db, None, "two"));
        let a = subtask(&db, &one, "a");
        subtask(&db, &two, "x");
        let b = subtask(&db, &one, "b");
        let c = subtask(&db, &one, "c");
        let of = |task: &Task| -> Vec<String> {
            titles(
                &db.store
                    .all_subtasks()
                    .unwrap()
                    .into_iter()
                    .filter(|s| s.task == task.id)
                    .collect::<Vec<_>>(),
                |s| &s.title,
            )
        };

        let moved = db.store.move_subtask(c.id, 0).unwrap().unwrap();
        assert_eq!(titles(&moved, |s| &s.title), ["c", "a", "b"]);
        db.store.move_subtask(a.id, 99).unwrap().unwrap();
        assert_eq!(of(&one), ["c", "b", "a"]);
        assert_eq!(of(&two), ["x"]);
        assert_eq!(db.store.move_subtask(SubtaskId::mint(), 0).unwrap(), None);
        assert_eq!(db.store.delete_subtask(b.id).unwrap(), Some(b.clone()));
        assert_eq!(db.store.delete_subtask(b.id).unwrap(), None);
        subtask(&db, &one, "d");

        assert_eq!(of(&one), ["c", "a", "d"]);
        let raw = db.raw();
        let positions: Vec<i64> = raw
            .prepare("SELECT position FROM subtasks WHERE task_id = ?1 ORDER BY position")
            .unwrap()
            .query_map([one.id.to_string()], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(positions, [0, 1, 2]);
        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["one", "two"]);
        assert_eq!(positions_of_tasks(&db), [0, 1]);
    }

    fn positions_of_tasks(db: &Db) -> Vec<i64> {
        positions(db, "tasks")
    }

    #[test]
    fn a_subtask_of_an_unknown_task_is_not_stored_and_one_is_edited_and_marked_in_place() {
        let db = db();
        let one = task(&db, None, "one");
        let stray = Subtask {
            id: SubtaskId::mint(),
            task: TaskId::mint(),
            title: "stray".into(),
            description: String::new(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
            below: Vec::new(),
        };
        assert!(!db.store.add_subtask(&stray).unwrap());
        let a = subtask(&db, &one, "a");
        let day = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();

        let edited = db.store.edit_subtask(a.id, "b", "why", Some(day)).unwrap().unwrap();
        assert_eq!((edited.title.as_str(), edited.description.as_str(), edited.due), ("b", "why", Some(day)));
        assert!(db.store.set_subtask_done(a.id, true).unwrap().unwrap().done);
        assert!(!db.store.set_subtask_done(a.id, false).unwrap().unwrap().done);
        assert_eq!(db.store.edit_subtask(SubtaskId::mint(), "x", "", None).unwrap(), None);
        assert_eq!(db.store.all_subtasks().unwrap(), [Subtask { due: Some(day), ..edited }]);
    }

    #[test]
    fn completing_a_task_completes_its_open_subtasks_in_one_step_and_deleting_it_deletes_them() {
        let db = db();
        let (one, two) = (task(&db, None, "one"), task(&db, None, "two"));
        let a = subtask(&db, &one, "a");
        let b = subtask(&db, &one, "b");
        let x = subtask(&db, &two, "x");
        db.store.set_subtask_done(b.id, true).unwrap();

        db.store.set_task_done(one.id, true).unwrap();
        let done = |id: SubtaskId| db.store.all_subtasks().unwrap().iter().find(|s| s.id == id).unwrap().done;
        assert_eq!([done(a.id), done(b.id), done(x.id)], [true, true, false]);
        db.store.set_task_done(one.id, false).unwrap();
        assert_eq!([done(a.id), done(b.id)], [true, true]);

        db.store.delete_task(one.id).unwrap();
        assert_eq!(db.store.all_subtasks().unwrap(), [x]);
    }

    #[test]
    fn deleting_a_project_leaves_its_tasks_with_their_subtasks() {
        let db = db();
        let work = project(&db, "Work");
        let one = task(&db, Some(&work), "one");
        subtask(&db, &one, "a");

        db.store.delete_project(work.id).unwrap();

        assert_eq!(db.store.all_tasks().unwrap()[0].project, None);
        assert_eq!(db.store.all_subtasks().unwrap().len(), 1);
    }
    fn remote(id: &str, title: &str) -> RemoteTask {
        RemoteTask {
            id: id.into(),
            project_id: "p1".into(),
            parent: None,
            title: title.into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        }
    }

    fn linked_project(db: &Db) -> ProjectId {
        db.store
            .put_linked_project(
                "acme",
                "Acme",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap()
    }

    #[test]
    fn a_linked_task_is_stored_last_in_the_rank_and_reads_back_with_its_link() {
        let db = db();
        task(&db, None, "one");
        task(&db, None, "two");
        let shopping = linked_project(&db);

        db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();

        let all = db.store.all_tasks().unwrap();
        assert_eq!(titles(&all, |t| &t.title), ["one", "two", "Buy milk"]);
        assert_eq!(
            all[2].link,
            Some(Link {
                connector: "acme".into(),
                external_id: "t1".into(),
                pending: false,
                replaced: Default::default(),
                deleting: false,
                notice: None,
            })
        );
        assert_eq!(all[2].project, Some(shopping));
        assert_eq!(all[0].link, None);
        let projects = db.store.projects().unwrap();
        assert_eq!(
            projects[0].link,
            Some(Link {
                connector: "acme".into(),
                external_id: "p1".into(),
                pending: false,
                replaced: Default::default(),
                deleting: false,
                notice: None,
            })
        );
    }

    #[test]
    fn putting_a_linked_task_again_rewrites_its_text_and_keeps_its_position() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        task(&db, None, "other");
        assert!(db.store.move_task(milk, 1).unwrap());
        assert!(db.store.move_task(milk, 0).unwrap());

        let again =
            RemoteTask { repeats: Some("every day".into()), done: true, ..remote("t1", "Buy oat milk") };
        assert_eq!(db.store.put_linked_task("acme", shopping, &again).unwrap(), milk);

        let all = db.store.all_tasks().unwrap();
        assert_eq!(titles(&all, |t| &t.title), ["Buy oat milk", "other"]);
        assert_eq!((all[0].done, all[0].repeats.as_deref()), (true, Some("every day")));
        assert_eq!(positions(&db, "tasks"), [0, 1]);
    }

    #[test]
    fn the_point_of_the_last_read_is_stored_for_each_connector_and_can_be_cleared() {
        let db = db();
        assert_eq!(db.store.sync_point("acme").unwrap(), None);

        db.store.save_sync_point("acme", "token-1").unwrap();
        db.store.save_sync_point("other", "x").unwrap();
        db.store.save_sync_point("acme", "token-2").unwrap();
        assert_eq!(db.store.sync_point("acme").unwrap().as_deref(), Some("token-2"));

        db.store.clear_sync_point("acme").unwrap();
        assert_eq!(db.store.sync_point("acme").unwrap(), None);
        assert_eq!(db.store.sync_point("other").unwrap().as_deref(), Some("x"));
    }

    #[test]
    fn the_settings_of_an_extension_start_as_not_connected_none_kept_five_minutes_and_read_back_as_saved() {
        let db = db();
        assert_eq!(
            db.store.extension_settings("acme").unwrap(),
            ExtensionSettings {
                connected_at: None,
                consent: None,
                kept: Kept::Some(vec![]),
                interval_minutes: 5
            }
        );

        for kept in [Kept::All, Kept::Some(vec!["p1".into(), "p2".into()])] {
            let saved = ExtensionSettings {
                connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
                consent: Some(Consent { id: ApprovalId::mint(), version: 1 }),
                kept,
                interval_minutes: 15,
            };
            db.store.save_extension_settings("acme", &saved).unwrap();
            assert_eq!(db.store.extension_settings("acme").unwrap(), saved);
        }
    }

    #[test]
    fn a_linked_task_is_listed_completed_and_deleted_by_its_link_and_a_task_without_one_is_not_touched() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        db.store.put_linked_task("acme", shopping, &remote("t2", "Buy bread")).unwrap();
        task(&db, Some(&project(&db, "Home")), "local");

        let listed = db.store.linked("acme").unwrap();
        assert_eq!(
            listed.iter().map(|i| (i.external_id.as_str(), i.done, i.project.as_deref())).collect::<Vec<_>>(),
            [("t1", false, Some("p1")), ("t2", false, Some("p1"))]
        );
        assert!(db.store.linked("other").unwrap().is_empty());

        assert!(db.store.complete_linked("acme", "t1").unwrap());
        assert!(!db.store.complete_linked("acme", "nope").unwrap());
        assert!(db.store.all_tasks().unwrap().iter().find(|t| t.id == milk).unwrap().done);

        assert!(db.store.delete_linked("acme", "t1").unwrap());
        assert!(!db.store.delete_linked("acme", "t1").unwrap());
        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["Buy bread", "local"]);
        assert_eq!(positions(&db, "tasks"), [0, 1]);
    }

    #[test]
    fn a_linked_project_is_deleted_only_when_no_linked_task_is_left_and_its_other_tasks_stay_in_none() {
        let db = db();
        let shopping = linked_project(&db);
        db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        let mine = task(&db, None, "mine");
        db.store.assign_task(mine.id, Some(shopping)).unwrap();
        db.store
            .put_connector_project(
                "acme",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();

        assert!(!db.store.delete_linked_project("acme", "p1").unwrap());
        assert_eq!(db.store.projects().unwrap().len(), 1);
        assert!(db.store.delete_linked("acme", "t1").unwrap());
        assert!(db.store.delete_linked_project("acme", "p1").unwrap());

        assert!(db.store.projects().unwrap().is_empty());
        assert_eq!(db.store.all_tasks().unwrap()[0].project, None);
        assert_eq!(db.store.connector_projects("acme").unwrap().len(), 1);
        db.store.drop_connector_project("acme", "p1").unwrap();
        assert!(db.store.connector_projects("acme").unwrap().is_empty());
    }

    fn sub(id: &str, title: &str, parent: &str) -> RemoteTask {
        RemoteTask { parent: Some(parent.into()), ..remote(id, title) }
    }

    fn subtask_titles(db: &Db, task: TaskId) -> Vec<String> {
        let all = db.store.all_subtasks().unwrap();
        titles(&all.into_iter().filter(|s| s.task == task).collect::<Vec<_>>(), |s| &s.title)
    }

    #[test]
    fn a_linked_subtask_is_stored_last_among_the_subtasks_of_its_task_and_reads_back_with_its_link() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        subtask(&db, &task(&db, None, "other"), "elsewhere");
        let own = subtask(&db, &db.store.all_tasks().unwrap()[0], "mine");

        let id = db.store.put_linked_subtask("acme", milk, &sub("s1", "Semi-skimmed", "t1")).unwrap();
        db.store.put_linked_subtask("acme", milk, &sub("s2", "Organic", "t1")).unwrap();

        assert_eq!(subtask_titles(&db, milk), ["mine", "Semi-skimmed", "Organic"]);
        let stored = db.store.all_subtasks().unwrap().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(
            stored.link,
            Some(Link {
                connector: "acme".into(),
                external_id: "s1".into(),
                pending: false,
                replaced: Default::default(),
                deleting: false,
                notice: None,
            })
        );
        assert_eq!(own.link, None);
        assert_eq!(db.store.top_level_of("acme", "t1").unwrap(), Some(milk));
        assert_eq!(db.store.top_level_of("acme", "s2").unwrap(), Some(milk));
        assert_eq!(db.store.top_level_of("acme", "nope").unwrap(), None);
        let again = RemoteTask { done: true, ..sub("s1", "Skimmed", "t1") };
        assert_eq!(db.store.put_linked_subtask("acme", milk, &again).unwrap(), id);
        assert_eq!(subtask_titles(&db, milk), ["mine", "Skimmed", "Organic"]);
    }

    #[test]
    fn a_linked_task_that_became_a_sub_task_becomes_a_subtask_and_its_own_subtasks_move_with_it() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        let bread = db.store.put_linked_task("acme", shopping, &remote("t2", "Buy bread")).unwrap();
        task(&db, None, "after");
        db.store.put_linked_subtask("acme", bread, &sub("s1", "Rye", "t2")).unwrap();

        db.store.put_linked_subtask("acme", milk, &sub("t2", "Buy bread", "t1")).unwrap();

        assert_eq!(titles(&db.store.all_tasks().unwrap(), |t| &t.title), ["Buy milk", "after"]);
        assert_eq!(positions(&db, "tasks"), [0, 1]);
        assert_eq!(subtask_titles(&db, milk), ["Rye", "Buy bread"]);
        assert_eq!(db.store.all_subtasks().unwrap().len(), 2);
        assert_eq!(db.store.top_level_of("acme", "s1").unwrap(), Some(milk));
        let _ = bread;
    }

    #[test]
    fn a_linked_subtask_that_became_a_top_level_task_becomes_a_task_last_in_the_rank() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        db.store.put_linked_subtask("acme", milk, &sub("s1", "Rye", "t1")).unwrap();
        task(&db, None, "after");

        let promoted = db.store.put_linked_task("acme", shopping, &remote("s1", "Rye")).unwrap();

        assert!(db.store.all_subtasks().unwrap().is_empty());
        let all = db.store.all_tasks().unwrap();
        assert_eq!(titles(&all, |t| &t.title), ["Buy milk", "after", "Rye"]);
        assert_eq!(all[2].id, promoted);
    }

    #[test]
    fn the_subtasks_below_a_subtask_follow_it_when_it_becomes_a_task_or_moves_to_another_task() {
        let db = db();
        let shopping = linked_project(&db);
        let milk = db.store.put_linked_task("acme", shopping, &remote("t1", "Buy milk")).unwrap();
        let bread = db.store.put_linked_task("acme", shopping, &remote("t2", "Buy bread")).unwrap();
        db.store.put_linked_subtask("acme", milk, &sub("s1", "Rye", "t1")).unwrap();
        db.store.put_linked_subtask("acme", milk, &sub("s2", "Seeds", "s1")).unwrap();
        db.store.put_linked_subtask("acme", milk, &sub("s3", "Poppy", "s2")).unwrap();

        db.store.put_linked_subtask("acme", bread, &sub("s1", "Rye", "t2")).unwrap();

        assert_eq!(subtask_titles(&db, milk), Vec::<String>::new());
        assert_eq!(subtask_titles(&db, bread), ["Rye", "Seeds", "Poppy"]);

        let rye = db.store.put_linked_task("acme", shopping, &remote("s1", "Rye")).unwrap();

        assert_eq!(subtask_titles(&db, bread), Vec::<String>::new());
        assert_eq!(subtask_titles(&db, rye), ["Seeds", "Poppy"]);
    }

    /// A linked Project with a Linked Task "Buy milk" holding the Subtask "Rye", a Task of the user's own in it, and
    /// a Task of the user's own elsewhere.
    fn shopping(db: &Db) -> (ProjectId, TaskId, Task) {
        let shopping = linked_project(db);
        let milk = db
            .store
            .put_linked_task(
                "acme",
                shopping,
                &RemoteTask { repeats: Some("every day".into()), ..remote("t1", "Buy milk") },
            )
            .unwrap();
        db.store
            .put_linked_subtask(
                "acme",
                milk,
                &RemoteTask { repeats: Some("every day".into()), ..sub("s1", "Rye", "t1") },
            )
            .unwrap();
        let mine = task(db, None, "mine");
        db.store.assign_task(mine.id, Some(shopping)).unwrap();
        (shopping, milk, mine)
    }

    #[test]
    fn unlinking_a_project_leaves_the_project_its_tasks_and_their_subtasks_with_no_link_and_no_rule_text() {
        let db = db();
        let (shopping, milk, _) = shopping(&db);
        let other = db
            .store
            .put_linked_project(
                "acme",
                "Acme",
                &RemoteProject { id: "p2".into(), name: "Inbox".into(), archived: false },
            )
            .unwrap();
        let elsewhere = db
            .store
            .put_linked_task("acme", other, &RemoteTask { project_id: "p2".into(), ..remote("t9", "Water") })
            .unwrap();

        db.store.unlink_project("acme", "p1").unwrap();

        let projects = db.store.projects().unwrap();
        assert_eq!(
            projects.iter().map(|p| (p.title.as_str(), p.link.is_some())).collect::<Vec<_>>(),
            [("Shopping", false), ("Inbox", true)]
        );
        let tasks = db.store.all_tasks().unwrap();
        let milk_now = tasks.iter().find(|t| t.id == milk).unwrap();
        assert_eq!(
            (milk_now.link.clone(), milk_now.repeats.clone(), milk_now.project),
            (None, None, Some(shopping))
        );
        assert!(tasks.iter().find(|t| t.id == elsewhere).unwrap().link.is_some());
        let subtasks = db.store.all_subtasks().unwrap();
        assert_eq!((subtasks[0].link.clone(), subtasks[0].repeats.clone()), (None, None));
        assert_eq!(db.store.top_level_of("acme", "t1").unwrap(), None);
        assert_eq!(db.store.top_level_of("acme", "s1").unwrap(), None);
    }

    #[test]
    fn removing_a_linked_project_deletes_its_linked_tasks_and_leaves_a_task_that_is_not_linked_in_no_project()
    {
        let db = db();
        let (_, _, mine) = shopping(&db);
        task(&db, None, "after");

        db.store.remove_linked_project("acme", "p1").unwrap();

        assert!(db.store.projects().unwrap().is_empty());
        assert!(db.store.all_subtasks().unwrap().is_empty());
        let tasks = db.store.all_tasks().unwrap();
        assert_eq!(titles(&tasks, |t| &t.title), ["mine", "after"]);
        assert_eq!(tasks[0].project, None);
        assert_eq!(tasks[0].id, mine.id);
        assert_eq!(positions(&db, "tasks"), [0, 1]);
    }

    #[test]
    fn a_linked_project_whose_title_a_local_project_has_gets_the_extensions_display_name_added() {
        let db = db();
        project(&db, "Shopping");
        let remote = RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false };

        let id = db.store.put_linked_project("ms-todo", "Microsoft To Do", &remote).unwrap();
        db.store.put_linked_project("ms-todo", "Microsoft To Do", &remote).unwrap();

        let titles: Vec<String> = db.store.projects().unwrap().into_iter().map(|p| p.title).collect();
        assert_eq!(titles, ["Shopping", "Shopping (Microsoft To Do)"]);
        let renamed = RemoteProject { name: "Garden".into(), ..remote };
        assert_eq!(db.store.put_linked_project("ms-todo", "Microsoft To Do", &renamed).unwrap(), id);
        assert_eq!(db.store.projects().unwrap()[1].title, "Garden");
    }
}

mod relations {
    use super::*;

    #[test]
    fn a_name_gives_one_relation_ignoring_case_and_two_spellings_give_two() {
        let db = db();
        let alice = db.store.named("Alice").unwrap();

        assert_eq!(db.store.named("alice").unwrap(), alice);
        assert_ne!(db.store.named("Al").unwrap().id, alice.id);
        assert_eq!(RelationStore::find(&db.store, alice.id).unwrap(), Some(alice));
        assert_eq!(
            RelationStore::all(&db.store).unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["Al", "Alice"]
        );
    }

    #[test]
    fn a_fact_about_or_linking_to_an_unknown_relation_is_refused() {
        let db = db();
        let unknown = Fact { subject: Subject::Relation(RelationId::mint()), ..fact("x") };
        let dangling_link =
            Fact { subject: about(&db, "Al"), linked_to: Some(RelationId::mint()), ..fact("Al is Alice") };

        assert!(FactStore::save(&db.store, &unknown).is_err());
        assert!(FactStore::save(&db.store, &dangling_link).is_err());
        assert_eq!(db.fts_rows(unknown.id), 0);
    }

    #[test]
    fn a_relation_cannot_be_erased_while_a_fact_is_about_it_or_links_to_it() {
        let db = db();
        let (al, alice) = (db.store.named("Al").unwrap(), db.store.named("Alice").unwrap());
        let chess = Fact { subject: Subject::Relation(al.id), ..fact("Al plays chess") };
        let link =
            Fact { subject: Subject::Relation(al.id), linked_to: Some(alice.id), ..fact("Al is Alice") };
        FactStore::save(&db.store, &chess).unwrap();
        FactStore::save(&db.store, &link).unwrap();

        assert!(RelationStore::erase(&db.store, al.id).is_err());
        assert!(RelationStore::erase(&db.store, alice.id).is_err());
        FactStore::erase(&db.store, link.id).unwrap();
        RelationStore::erase(&db.store, alice.id).unwrap();
        assert_eq!(RelationStore::find(&db.store, alice.id).unwrap(), None);
    }

    #[test]
    fn finds_the_facts_about_relations_and_the_links_that_name_them_and_the_current_links() {
        let db = db();
        let (al, alice, bob) =
            (db.store.named("Al").unwrap(), db.store.named("Alice").unwrap(), db.store.named("Bob").unwrap());
        let chess = Fact { subject: Subject::Relation(al.id), ..fact("Al plays chess") };
        let link = Fact {
            subject: Subject::Relation(al.id),
            linked_to: Some(alice.id),
            valid_from: instant("2026-02-01T00:00:00Z"),
            ..fact("Al is Alice")
        };
        let old_link = Fact {
            subject: Subject::Relation(bob.id),
            linked_to: Some(alice.id),
            valid_to: Some(instant("2026-03-01T00:00:00Z")),
            ..fact("Bob is Alice")
        };
        let mine = fact("I visit Alice");
        for saved in [&chess, &link, &old_link, &mine] {
            FactStore::save(&db.store, saved).unwrap();
        }

        assert_eq!(ids(&db.store.find_by_relations(&[alice.id]).unwrap()), ids(&[old_link, link.clone()]));
        assert_eq!(ids(&db.store.find_by_relations(&[al.id]).unwrap()), ids(&[chess, link.clone()]));
        assert_eq!(db.store.find_current_links().unwrap(), [link]);
        assert!(db.store.find_by_relations(&[]).unwrap().is_empty());
    }

    #[test]
    fn an_erased_relation_leaves_no_trace_of_its_name_in_the_database_file() {
        let db = db();
        let name = "Zwanenburgia";
        let relation = db.store.named(name).unwrap();
        let about = Fact { subject: Subject::Relation(relation.id), ..fact("Zwanenburgia moves") };
        FactStore::save(&db.store, &about).unwrap();

        FactStore::erase(&db.store, about.id).unwrap();
        RelationStore::erase(&db.store, relation.id).unwrap();

        let file = std::fs::read(&db.path).unwrap();
        assert!(!contains(&file, name.as_bytes()));
        let references: i64 = db
            .raw()
            .query_row(
                "SELECT count(*) FROM facts WHERE subject_id = ?1 OR linked_to = ?1",
                [relation.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(references, 0);
    }

    #[test]
    fn an_address_is_added_refused_when_another_relation_has_it_ignoring_case_and_removed() {
        let db = db();
        let (anna, bob) = (db.store.named("Anna").unwrap(), db.store.named("Bob").unwrap());

        assert_eq!(db.store.add_address(anna.id, "anna@example.com").unwrap(), AddressAdd::Added);
        assert_eq!(db.store.add_address(anna.id, "anna@work.nl").unwrap(), AddressAdd::Added);
        assert_eq!(db.store.add_address(anna.id, "anna@example.com").unwrap(), AddressAdd::Added);
        assert_eq!(
            db.store.add_address(bob.id, "ANNA@example.com").unwrap(),
            AddressAdd::Taken(anna.clone())
        );
        assert_eq!(db.store.add_address(RelationId::mint(), "x@example.com").unwrap(), AddressAdd::Unknown);
        assert_eq!(
            db.store.addresses().unwrap(),
            [("anna@example.com".to_string(), anna.id), ("anna@work.nl".to_string(), anna.id)]
        );

        assert!(!db.store.remove_address(bob.id, "anna@work.nl").unwrap());
        assert!(db.store.remove_address(anna.id, "ANNA@work.nl").unwrap());
        assert_eq!(db.store.addresses().unwrap(), [("anna@example.com".to_string(), anna.id)]);
    }

    #[test]
    fn a_rename_keeps_the_addresses_and_an_erase_takes_them_along() {
        let db = db();
        let anna = db.store.named("Anna").unwrap();
        db.store.add_address(anna.id, "zwanenburgia@example.com").unwrap();

        db.store.rename(anna.id, "Anne").unwrap();
        assert_eq!(db.store.addresses().unwrap(), [("zwanenburgia@example.com".to_string(), anna.id)]);
        RelationStore::erase(&db.store, anna.id).unwrap();

        assert!(db.store.addresses().unwrap().is_empty());
        assert!(!contains(&std::fs::read(&db.path).unwrap(), b"zwanenburgia@example.com"));
    }

    #[test]
    fn an_erase_refused_for_a_fact_keeps_the_addresses() {
        let db = db();
        let anna = db.store.named("Anna").unwrap();
        db.store.add_address(anna.id, "anna@example.com").unwrap();
        FactStore::save(&db.store, &Fact { subject: Subject::Relation(anna.id), ..fact("Anna rows") })
            .unwrap();

        assert!(RelationStore::erase(&db.store, anna.id).is_err());

        assert_eq!(db.store.addresses().unwrap().len(), 1);
    }

    #[test]
    fn a_rename_keeps_the_facts_refuses_the_name_of_another_relation_and_may_change_the_case() {
        let db = db();
        let (elis, alice) = (db.store.named("Elis").unwrap(), db.store.named("Alice").unwrap());
        let chess = Fact { subject: Subject::Relation(elis.id), ..fact("Elis plays chess") };
        FactStore::save(&db.store, &chess).unwrap();

        assert_eq!(db.store.rename(elis.id, "ALICE").unwrap(), RelationRename::Taken(alice.clone()));
        assert_eq!(db.store.rename(RelationId::mint(), "Bob").unwrap(), RelationRename::Unknown);
        let renamed = Relation { id: elis.id, name: "Elise".into() };
        assert_eq!(db.store.rename(elis.id, "Elise").unwrap(), RelationRename::Renamed(renamed.clone()));
        assert_eq!(
            db.store.rename(elis.id, "elise").unwrap(),
            RelationRename::Renamed(Relation { name: "elise".into(), ..renamed })
        );
        assert_eq!(db.store.named("ELISE").unwrap().id, elis.id);
        assert_eq!(db.store.find_by_relations(&[elis.id]).unwrap(), [chess]);
    }

    #[test]
    fn a_renamed_relation_leaves_no_trace_of_its_old_name_in_the_database_file() {
        let db = db();
        let relation = db.store.named("Zwanenburgia").unwrap();

        db.store.rename(relation.id, "Anouk").unwrap();

        let file = std::fs::read(&db.path).unwrap();
        assert!(!contains(&file, b"Zwanenburgia"));
    }
}

mod sessions {
    use super::*;

    fn user(text: &str, at: &str) -> UserMessage {
        UserMessage {
            id: MessageId::mint(),
            authored_at: instant(at),
            text: text.into(),
            mode: Mode::Sparring.id(),
            attachments: Vec::new(),
        }
    }

    fn session(at: &str) -> Session {
        Session::new(SessionId::mint(), instant(at), None)
    }

    #[test]
    fn an_unknown_session_is_not_found_and_takes_no_messages() {
        let db = db();
        let id = SessionId("nope".into());
        assert_eq!(SessionRepository::find(&db.store, &id).unwrap(), None);
        assert!(
            db.store.append(&id, &[Message::User(user("hi", "2026-01-01T00:00:00Z"))]).unwrap().is_empty()
        );
    }

    #[test]
    fn stores_a_session_and_its_messages_in_append_order_and_appends_only_new_ids() {
        let db = db();
        let opened = session("2026-01-01T00:00:00Z");
        let id = db.store.open(&opened).unwrap();
        let (later, earlier) =
            (user("later", "2026-01-02T00:00:00Z"), user("earlier", "2026-01-01T00:00:00Z"));
        db.store.append(&id, &[Message::User(later.clone()), Message::User(earlier.clone())]).unwrap();
        let appended = db.store.append(&id, &[Message::User(later.clone())]).unwrap();

        assert!(appended.is_empty());
        let found = SessionRepository::find(&db.store, &id).unwrap().unwrap();
        assert_eq!(found.messages, [Message::User(later), Message::User(earlier)]);
        assert_eq!(found.opened_at, opened.opened_at);
    }

    #[test]
    fn stores_the_thread_title_and_close_time_and_the_recalled_fact_ids_of_a_reply() {
        let db = db();
        let thread = Thread { id: ThreadId::mint(), name: "Move".into() };
        ThreadStore::save(&db.store, &thread).unwrap();
        let id = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        let question = user("hi", "2026-01-01T00:00:01Z");
        db.store.append(&id, &[Message::User(question.clone())]).unwrap();
        let reply = AssistantMessage {
            id: MessageId::mint(),
            authored_at: instant("2026-01-01T00:00:02.123456Z"),
            text: "hello".into(),
            answers: vec![question.id],
            recalled: vec![FactId::mint(), FactId::mint()],
        };
        db.store.append_reply(&id, &reply, &[]).unwrap();
        db.store
            .update(&id, &mut |s| {
                s.thread_id = Some(thread.id);
                s.title = Some("Moving".into());
                s.closed_at = Some(instant("2026-01-02T00:00:00Z"));
            })
            .unwrap();

        let found = SessionRepository::find(&db.store, &id).unwrap().unwrap();
        assert_eq!(found.messages[1], Message::Assistant(reply.clone()));
        assert_eq!((found.thread_id, found.title.as_deref()), (Some(thread.id), Some("Moving")));
        assert_eq!(found.closed_at, Some(instant("2026-01-02T00:00:00Z")));
        let pending = db.store.pending_extractions().unwrap();
        assert_eq!((pending[0].session_id.clone(), pending[0].reply_id), (id, reply.id));
    }

    #[test]
    fn an_interrupted_user_message_is_found_interrupted_in_its_session_only() {
        let db = db();
        let id = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        let other = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        let (stopped, kept) = (user("stopped", "2026-01-01T00:00:01Z"), user("kept", "2026-01-01T00:00:02Z"));
        db.store.append(&id, &[Message::User(stopped.clone()), Message::User(kept)]).unwrap();

        db.store.interrupt(&other, &[stopped.id]).unwrap();
        assert!(SessionRepository::find(&db.store, &id).unwrap().unwrap().interrupted.is_empty());
        db.store.interrupt(&id, &[stopped.id]).unwrap();
        assert_eq!(SessionRepository::find(&db.store, &id).unwrap().unwrap().interrupted, [stopped.id]);
    }

    #[test]
    fn a_pending_extraction_counts_the_chunks_whose_extraction_ran_until_it_is_done() {
        let db = db();
        let id = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        let reply = AssistantMessage {
            id: MessageId::mint(),
            authored_at: instant("2026-01-01T00:00:00Z"),
            text: "ok".into(),
            answers: vec![],
            recalled: vec![],
        };
        db.store.append_reply(&id, &reply, &[]).unwrap();
        db.store.chunk_extracted(reply.id).unwrap();
        db.store.chunk_extracted(reply.id).unwrap();
        assert_eq!(db.store.pending_extractions().unwrap()[0].chunks_done, 2);

        db.store.extraction_done(reply.id).unwrap();
        assert!(db.store.pending_extractions().unwrap().is_empty());
    }

    #[test]
    fn a_second_session_with_the_same_client_group_ref_returns_the_first_session() {
        let db = db();
        let reference = Some(ClientGroupRef("capture-1".into()));
        let first = Session { client_group_ref: reference.clone(), ..session("2026-01-01T00:00:00Z") };
        let second = Session { client_group_ref: reference, ..session("2026-01-02T00:00:00Z") };

        assert_eq!(db.store.open(&first).unwrap(), first.id);
        assert_eq!(db.store.open(&second).unwrap(), first.id);
    }

    #[test]
    fn finds_the_session_minted_for_a_client_group_ref_with_its_messages() {
        let db = db();
        let reference = ClientGroupRef("voice-note:1".into());
        let id = db
            .store
            .open(&Session { client_group_ref: Some(reference.clone()), ..session("2026-01-01T00:00:00Z") })
            .unwrap();
        db.store.append(&id, &[Message::User(user("a", "2026-01-01T00:00:00Z"))]).unwrap();

        let found = db.store.find_by_group_ref(&reference).unwrap().unwrap();
        assert_eq!((found.id, found.messages.len()), (id, 1));
        assert!(db.store.find_by_group_ref(&ClientGroupRef("voice-note:2".into())).unwrap().is_none());
    }

    #[test]
    fn lists_the_sessions_with_a_message_from_the_user_newest_first() {
        let db = db();
        let old = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        let new = db.store.open(&session("2026-01-03T00:00:00Z")).unwrap();
        db.store.open(&session("2026-01-05T00:00:00Z")).unwrap();
        db.store.append(&old, &[Message::User(user("a", "2026-01-01T00:00:00Z"))]).unwrap();
        db.store.append(&new, &[Message::User(user("b", "2026-01-03T00:00:00Z"))]).unwrap();

        let listed: Vec<SessionId> = db.store.listed().unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(listed, [new, old]);
    }

    #[test]
    fn a_listed_session_was_last_active_when_its_newest_message_was_written() {
        let db = db();
        let id = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        db.store.append(&id, &[Message::User(user("a", "2026-01-01T00:00:00Z"))]).unwrap();
        db.store.append(&id, &[Message::User(user("b", "2026-01-04T09:30:00Z"))]).unwrap();

        assert_eq!(db.store.listed().unwrap()[0].last_activity_at, instant("2026-01-04T09:30:00Z"));
    }

    #[test]
    fn a_session_without_an_extraction_has_no_session_state_and_a_later_save_replaces_it() {
        let db = db();
        let id = db.store.open(&session("2026-01-01T00:00:00Z")).unwrap();
        assert_eq!(SessionStateStore::find(&db.store, &id).unwrap(), None);

        let first = SessionState {
            intent: Some("Find a bike".into()),
            language: Some("Dutch".into()),
            constraints: vec!["under 800".into()],
            decisions: vec!["used".into()],
            open_questions: vec!["size?".into()],
            removed_constraints: vec!["no e-bikes".into()],
        };
        SessionStateStore::save(&db.store, &id, &first).unwrap();
        assert_eq!(SessionStateStore::find(&db.store, &id).unwrap(), Some(first));

        let second = SessionState { intent: Some("Pick".into()), ..SessionState::default() };
        SessionStateStore::save(&db.store, &id, &second).unwrap();
        assert_eq!(SessionStateStore::find(&db.store, &id).unwrap(), Some(second));
    }
}

mod summaries {
    use super::*;

    fn thread(db: &Db, name: &str) -> ThreadId {
        let thread = Thread { id: ThreadId::mint(), name: name.into() };
        ThreadStore::save(&db.store, &thread).unwrap();
        thread.id
    }

    fn saved_fact(db: &Db) -> FactId {
        let f = fact("x");
        FactStore::save(&db.store, &f).unwrap();
        f.id
    }

    #[test]
    fn a_thread_is_unique_by_name_ignoring_case() {
        let db = db();
        let first = thread(&db, "House move");
        ThreadStore::save(&db.store, &Thread { id: ThreadId::mint(), name: "house MOVE".into() }).unwrap();

        assert_eq!(ThreadStore::all(&db.store).unwrap(), [Thread { id: first, name: "House move".into() }]);
    }

    #[test]
    fn round_trips_a_summary_with_the_facts_it_was_made_from_and_a_new_summary_replaces_it() {
        let db = db();
        let id = thread(&db, "Move");
        let (a, b) = (saved_fact(&db), saved_fact(&db));
        let mut made_from = vec![a, b];
        made_from.sort();
        let first = ThreadSummary { thread_id: id, text: "First.".into(), made_from: made_from.clone() };
        ThreadSummaryStore::save(&db.store, &first).unwrap();
        assert_eq!(ThreadSummaryStore::find(&db.store, id).unwrap(), Some(first));

        let second = ThreadSummary { thread_id: id, text: "Second.".into(), made_from: vec![a] };
        ThreadSummaryStore::save(&db.store, &second).unwrap();
        assert_eq!(ThreadSummaryStore::find(&db.store, id).unwrap(), Some(second));
    }

    #[test]
    fn erasing_what_was_made_from_a_fact_destroys_only_the_summaries_made_from_it() {
        let db = db();
        let (one, two) = (thread(&db, "One"), thread(&db, "Two"));
        let (a, b) = (saved_fact(&db), saved_fact(&db));
        ThreadSummaryStore::save(
            &db.store,
            &ThreadSummary { thread_id: one, text: "1".into(), made_from: vec![a] },
        )
        .unwrap();
        ThreadSummaryStore::save(
            &db.store,
            &ThreadSummary { thread_id: two, text: "2".into(), made_from: vec![b] },
        )
        .unwrap();

        assert_eq!(db.store.erase_made_from(a).unwrap(), [one]);
        assert_eq!(ThreadSummaryStore::find(&db.store, one).unwrap(), None);
        assert!(ThreadSummaryStore::find(&db.store, two).unwrap().is_some());
    }

    #[test]
    fn a_fact_cannot_be_erased_while_a_summary_made_from_it_exists() {
        let db = db();
        let id = thread(&db, "Move");
        let a = saved_fact(&db);
        ThreadSummaryStore::save(
            &db.store,
            &ThreadSummary { thread_id: id, text: "1".into(), made_from: vec![a] },
        )
        .unwrap();

        assert!(FactStore::erase(&db.store, a).is_err());
        assert!(db.store.find_by_id(a).unwrap().is_some());
    }

    #[test]
    fn a_summary_cannot_be_made_from_a_fact_that_does_not_exist() {
        let db = db();
        let id = thread(&db, "Move");
        let summary = ThreadSummary { thread_id: id, text: "1".into(), made_from: vec![FactId::mint()] };
        assert!(ThreadSummaryStore::save(&db.store, &summary).is_err());
        assert_eq!(ThreadSummaryStore::find(&db.store, id).unwrap(), None);
    }

    #[test]
    fn a_thread_stays_pending_until_it_is_consolidated() {
        let db = db();
        let id = thread(&db, "Move");
        db.store.mark_pending(&[id, id]).unwrap();
        assert_eq!(db.store.pending().unwrap(), [id]);

        db.store.consolidated(id).unwrap();
        assert!(db.store.pending().unwrap().is_empty());
    }
}

mod transactions {
    use super::*;

    #[test]
    fn a_failed_transaction_writes_nothing() {
        let db = db();
        let kept = fact("before");
        FactStore::save(&db.store, &kept).unwrap();
        let rolled_back = fact("inside");

        let result: Result<(), StoreError> = in_transaction(&db.store, || {
            FactStore::save(&db.store, &rolled_back)?;
            db.store.supersede(kept.id, instant("2026-02-01T00:00:00Z"))?;
            Err(StoreError("stop".into()))
        });

        assert!(result.is_err());
        assert_eq!(db.store.find_by_id(rolled_back.id).unwrap(), None);
        assert!(db.store.find_by_id(kept.id).unwrap().unwrap().is_current());
        assert_eq!(db.fts_rows(rolled_back.id), 0);
    }

    #[test]
    fn a_committed_transaction_writes_everything() {
        let db = db();
        let (a, b) = (fact("a"), fact("b"));
        in_transaction(&db.store, || {
            FactStore::save(&db.store, &a)?;
            FactStore::save(&db.store, &b)
        })
        .unwrap();
        db.store.run(&mut || Ok(())).unwrap();

        assert!(db.store.find_by_id(a.id).unwrap().is_some());
        assert!(db.store.find_by_id(b.id).unwrap().is_some());
    }
}

mod assistant_name {
    use pa_application::port::outbound::AssistantNameStore;

    use super::*;

    #[test]
    fn holds_no_name_until_one_is_set_and_the_last_one_set_wins() {
        let db = db();
        assert_eq!(db.store.assistant_name().unwrap(), None);

        db.store.set_assistant_name("Sam").unwrap();
        db.store.set_assistant_name("Juno").unwrap();

        assert_eq!(SqliteStore::open(&db.path).unwrap().assistant_name().unwrap(), Some("Juno".into()));
    }
}

mod harness_overrides {
    use pa_application::port::outbound::HarnessStore;

    use super::*;

    #[test]
    fn a_replace_keeps_only_the_new_overrides_across_a_reopen() {
        let db = db();
        let first = vec![("context.window".to_string(), "32000".to_string())];
        db.store.replace_overrides(&first).unwrap();
        let second = vec![
            ("calendar.days".to_string(), "3".to_string()),
            ("place.location".to_string(), "Utrecht".to_string()),
        ];
        db.store.replace_overrides(&second).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.overrides().unwrap(), second);
    }
}

mod mail_assist {
    use chrono::Duration;
    use pa_application::port::outbound::MailAssistStore;
    use pa_domain::mail::{
        MailAssistEntry, MailAssistFailure, MailAssistKind, MailAssistOrigin, MailAssistRun,
        MailFailureCause, MailRunOutcome,
    };

    use super::*;

    fn run(task: &str, started: i64, outcome: MailRunOutcome) -> MailAssistRun {
        MailAssistRun {
            task: task.into(),
            started_at: at(started),
            ended_at: at(started + 1),
            outcome,
            handled: 3,
            skipped: 1,
            deleted: 4,
            blanked: 2,
        }
    }

    #[test]
    fn logged_runs_survive_a_reopen_oldest_first_and_in_write_order_at_the_same_start() {
        let db = db();
        store(&db).log_run(&run("prefetch", 3, MailRunOutcome::MailboxError)).unwrap();
        store(&db).log_run(&run("sweep", 1, MailRunOutcome::Done)).unwrap();
        store(&db).log_run(&run("prefetch", 1, MailRunOutcome::Stopped)).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(
            store_of(&reopened).run_log().unwrap(),
            [
                run("sweep", 1, MailRunOutcome::Done),
                run("prefetch", 1, MailRunOutcome::Stopped),
                run("prefetch", 3, MailRunOutcome::MailboxError)
            ]
        );
        assert_eq!(store_of(&reopened).last_run("prefetch").unwrap(), None, "the log is not the gate");
    }

    #[test]
    fn trimming_the_run_log_to_500_deletes_the_oldest_runs() {
        let db = db();
        for hour in 0..505 {
            store(&db).log_run(&run("prefetch", hour, MailRunOutcome::Done)).unwrap();
        }

        assert_eq!(store(&db).trim_run_log(500).unwrap(), 5);

        let log = store(&db).run_log().unwrap();
        assert_eq!(log.len(), 500);
        assert_eq!((log[0].started_at, log[499].started_at), (at(5), at(504)));
        assert_eq!(store(&db).trim_run_log(500).unwrap(), 0);
    }

    #[test]
    fn the_origin_is_stored_replaced_with_the_body_and_none_for_a_row_from_before_v32() {
        let db = db();
        store(&db)
            .save(&MailAssistEntry {
                origin: Some(MailAssistOrigin::Prefetch),
                ..entry("m1", MailAssistKind::Summary, 1)
            })
            .unwrap();
        assert_eq!(
            store(&db).find("m1", MailAssistKind::Summary).unwrap().unwrap().origin,
            Some(MailAssistOrigin::Prefetch)
        );
        store(&db).save(&entry("m1", MailAssistKind::Summary, 2)).unwrap();
        assert_eq!(
            store(&db).find("m1", MailAssistKind::Summary).unwrap().unwrap().origin,
            Some(MailAssistOrigin::User)
        );

        db.raw()
            .execute(
                "INSERT INTO mail_assist (mail_id, thread_id, kind, body, created_at, updated_at) VALUES ('old', 't', 'verdict', 'b', 0, 0)",
                [],
            )
            .unwrap();
        assert_eq!(store(&db).find("old", MailAssistKind::Verdict).unwrap().unwrap().origin, None);
    }

    fn store(db: &Db) -> &dyn MailAssistStore {
        &db.store
    }

    fn store_of(store: &SqliteStore) -> &dyn MailAssistStore {
        store
    }

    fn at(hours: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap() + Duration::hours(hours)
    }

    fn entry(mail: &str, kind: MailAssistKind, updated: i64) -> MailAssistEntry {
        MailAssistEntry {
            mail_id: mail.into(),
            thread_id: format!("t-{mail}"),
            kind,
            body: format!("body of {mail}"),
            model: Some("m".into()),
            origin: Some(MailAssistOrigin::User),
            created_at: at(updated),
            updated_at: at(updated),
        }
    }

    #[test]
    fn a_saved_row_is_found_by_mail_and_kind_and_a_second_save_keeps_created_at() {
        let db = db();
        let first = entry("m1", MailAssistKind::Summary, 1);
        store(&db).save(&first).unwrap();
        assert_eq!(store(&db).find("m1", MailAssistKind::Summary).unwrap(), Some(first.clone()));
        assert_eq!(store(&db).find("m1", MailAssistKind::Verdict).unwrap(), None);

        let second = MailAssistEntry {
            body: "new".into(),
            model: None,
            thread_id: "t-other".into(),
            created_at: at(9),
            updated_at: at(9),
            ..first.clone()
        };
        store(&db).save(&second).unwrap();

        let found = store(&db).find("m1", MailAssistKind::Summary).unwrap().unwrap();
        assert_eq!(found, MailAssistEntry { created_at: first.created_at, ..second });
        assert_eq!(store(&db).count(MailAssistKind::Summary).unwrap(), 1);
    }

    #[test]
    fn the_drafts_are_listed_newest_update_first_from_the_offset_and_no_other_kind() {
        let db = db();
        for (mail, hour) in [("a", 3), ("b", 1), ("c", 2), ("d", 4)] {
            store(&db).save(&entry(mail, MailAssistKind::Draft, hour)).unwrap();
        }
        store(&db).save(&entry("e", MailAssistKind::Summary, 9)).unwrap();

        let ids = |offset, limit| -> Vec<String> {
            store(&db).drafts(offset, limit).unwrap().into_iter().map(|e| e.mail_id).collect()
        };
        assert_eq!(ids(0, 3), ["d", "a", "c"]);
        assert_eq!(ids(3, 3), ["b"]);
        assert!(ids(4, 3).is_empty());
        assert!(ids(usize::MAX, 3).is_empty(), "an offset past i64 lists nothing, not the first page");
    }

    #[test]
    fn rows_older_than_the_ttl_are_deleted_for_that_kind_only() {
        let db = db();
        for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
            store(&db).save(&entry("old", kind, 1)).unwrap();
            store(&db).save(&entry("new", kind, 10)).unwrap();
        }

        assert_eq!(store(&db).delete_older_than(MailAssistKind::Summary, at(5)).unwrap(), 1);

        assert_eq!(store(&db).find("old", MailAssistKind::Summary).unwrap(), None);
        assert!(store(&db).find("new", MailAssistKind::Summary).unwrap().is_some());
        assert!(store(&db).find("old", MailAssistKind::Verdict).unwrap().is_some());
    }

    #[test]
    fn over_the_cap_the_oldest_by_updated_at_go_first() {
        let db = db();
        for (mail, hour) in [("a", 3), ("b", 1), ("c", 2), ("d", 4)] {
            store(&db).save(&entry(mail, MailAssistKind::Summary, hour)).unwrap();
        }
        store(&db).save(&entry("a", MailAssistKind::Verdict, 0)).unwrap();

        assert_eq!(store(&db).delete_oldest_over(MailAssistKind::Summary, 2).unwrap(), 2);

        let left: Vec<String> = store(&db)
            .all()
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == MailAssistKind::Summary)
            .map(|e| e.mail_id)
            .collect();
        assert_eq!(left, ["d", "a"]);
        assert_eq!(store(&db).count(MailAssistKind::Verdict).unwrap(), 1);
        assert_eq!(store(&db).delete_oldest_over(MailAssistKind::Summary, 5).unwrap(), 0);
    }

    #[test]
    fn deleting_a_mail_removes_its_rows_of_every_kind() {
        let db = db();
        for kind in [MailAssistKind::Summary, MailAssistKind::Verdict, MailAssistKind::Draft] {
            store(&db).save(&entry("m1", kind, 1)).unwrap();
        }
        store(&db).save(&entry("m2", MailAssistKind::Summary, 1)).unwrap();

        assert_eq!(store(&db).delete_for_mail("m1").unwrap(), 3);

        assert_eq!(store(&db).all().unwrap().len(), 1);
    }

    #[test]
    fn deleting_one_kind_of_a_mail_keeps_its_other_rows_and_other_mails() {
        let db = db();
        for kind in [MailAssistKind::Summary, MailAssistKind::Draft] {
            store(&db).save(&entry("m1", kind, 1)).unwrap();
        }
        store(&db).save(&entry("m2", MailAssistKind::Draft, 1)).unwrap();

        assert_eq!(store(&db).delete("m1", MailAssistKind::Draft).unwrap(), 1);
        assert_eq!(store(&db).delete("m1", MailAssistKind::Draft).unwrap(), 0);

        assert!(store(&db).find("m1", MailAssistKind::Summary).unwrap().is_some());
        assert!(store(&db).find("m2", MailAssistKind::Draft).unwrap().is_some());
        assert_eq!(store(&db).all().unwrap().len(), 2);
    }

    #[test]
    fn a_last_run_time_survives_a_reopen() {
        let db = db();
        assert_eq!(store(&db).last_run("sweep").unwrap(), None);
        store(&db).record_run("sweep", at(1)).unwrap();
        store(&db).record_run("sweep", at(2)).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(store_of(&reopened).last_run("sweep").unwrap(), Some(at(2)));
        assert_eq!(store_of(&reopened).last_run("prefetch").unwrap(), None);
    }

    #[test]
    fn a_failure_counts_a_try_only_when_counted_an_uncounted_note_leaves_a_counted_row_and_saving_the_part_clears_it()
     {
        let db = db();
        store(&db).note_failure("m1", MailAssistKind::Summary, MailFailureCause::Model, true, at(1)).unwrap();
        store(&db)
            .note_failure("m1", MailAssistKind::Summary, MailFailureCause::NoRoom, true, at(2))
            .unwrap();
        store(&db)
            .note_failure("m1", MailAssistKind::Summary, MailFailureCause::Mailbox, false, at(3))
            .unwrap();
        store(&db)
            .note_failure("m1", MailAssistKind::Verdict, MailFailureCause::Mailbox, false, at(3))
            .unwrap();
        store(&db)
            .note_failure("m1", MailAssistKind::Verdict, MailFailureCause::Mailbox, false, at(4))
            .unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        let summary = MailAssistFailure {
            mail_id: "m1".into(),
            kind: MailAssistKind::Summary,
            tries: 2,
            cause: MailFailureCause::NoRoom,
            last_failed_at: at(2),
        };
        assert_eq!(
            store_of(&reopened).failure("m1", MailAssistKind::Summary).unwrap(),
            Some(summary.clone())
        );
        let verdict = store_of(&reopened).failure("m1", MailAssistKind::Verdict).unwrap().unwrap();
        assert_eq!((verdict.tries, verdict.last_failed_at), (0, at(4)));
        assert_eq!(store_of(&reopened).failures().unwrap().len(), 2);

        store_of(&reopened).save(&entry("m1", MailAssistKind::Verdict, 5)).unwrap();
        assert_eq!(store_of(&reopened).failures().unwrap(), [summary]);
    }

    #[test]
    fn failures_past_the_ttl_go_for_that_kind_only_and_deleting_a_mail_removes_its_failures() {
        let db = db();
        for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
            store(&db).note_failure("old", kind, MailFailureCause::Model, true, at(1)).unwrap();
            store(&db).note_failure("new", kind, MailFailureCause::Model, true, at(10)).unwrap();
        }

        assert_eq!(store(&db).delete_failures_older_than(MailAssistKind::Summary, at(5)).unwrap(), 1);
        assert_eq!(store(&db).failure("old", MailAssistKind::Summary).unwrap(), None);
        assert!(store(&db).failure("old", MailAssistKind::Verdict).unwrap().is_some());

        assert_eq!(store(&db).delete_for_mail("new").unwrap(), 0);
        assert_eq!(store(&db).failure("new", MailAssistKind::Summary).unwrap(), None);
        assert_eq!(store(&db).failures().unwrap().len(), 1);
    }
}

mod rounds {
    use chrono::Duration;
    use pa_application::port::outbound::{BriefStore, RoundStore, SessionRepository};
    use pa_domain::model::{RoundId, ScheduledTaskId, SessionId};
    use pa_domain::round::{Round, RoundBrief, RoundOutcome, ScheduledTask, TaskFailure, TaskRun, Trigger};

    use super::*;

    fn at(minutes: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap() + Duration::minutes(minutes)
    }

    fn round(minute: i64, outcome: RoundOutcome) -> Round {
        Round {
            id: RoundId::mint(),
            started_at: at(minute),
            ended_at: at(minute + 1),
            outcome,
            notes: 2,
            tasks: 1,
            events: 3,
            mails: 4,
            model: Some("m".into()),
        }
    }

    fn brief(minute: i64, text: &str) -> RoundBrief {
        RoundBrief {
            round_id: RoundId::mint(),
            written_at: at(minute),
            text: text.into(),
            fingerprint: format!("f{minute}"),
            from_mail: minute % 2 == 0,
            model: Some("m".into()),
        }
    }

    #[test]
    fn rounds_are_kept_up_to_the_limit_newest_first_and_a_yielded_one_does_not_count() {
        let db = db();
        let store: &dyn RoundStore = &db.store;
        let first = round(1, RoundOutcome::Nothing);
        store.record(&first, 2).unwrap();
        store.record(&round(2, RoundOutcome::Briefed), 2).unwrap();
        let yielded = round(3, RoundOutcome::Yielded);
        store.record(&yielded, 2).unwrap();

        let latest = store.latest(10).unwrap();
        assert_eq!(latest.len(), 2);
        assert_eq!(latest[0], yielded);
        assert_eq!(store.last_counted().unwrap().unwrap().outcome, RoundOutcome::Briefed);
        assert!(!latest.contains(&first));
    }

    #[test]
    fn a_watermark_survives_a_reopen_and_moves() {
        let db = db();
        assert_eq!(RoundStore::watermark(&db.store, "vault").unwrap(), None);
        db.store.set_watermark("vault", at(1)).unwrap();
        db.store.set_watermark("vault", at(5)).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.watermark("vault").unwrap(), Some(at(5)));
        assert_eq!(reopened.watermark("tasks").unwrap(), None);
    }

    #[test]
    fn the_newest_brief_is_the_latest_and_only_the_newest_are_kept() {
        let db = db();
        let store: &dyn BriefStore = &db.store;
        assert_eq!(store.latest_brief().unwrap(), None);
        let first = brief(1, "First.");
        store.save_brief(&first, 2).unwrap();
        let second = brief(2, "Second.");
        store.save_brief(&second, 2).unwrap();
        let third = brief(3, "Third.");
        store.save_brief(&third, 2).unwrap();

        assert_eq!(store.latest_brief().unwrap(), Some(third.clone()));
        assert_eq!(store.briefs().unwrap(), [third, second]);
        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.briefs().unwrap().len(), 2);
    }

    #[test]
    fn the_last_user_message_is_the_newest_message_from_the_user_in_any_session() {
        let db = db();
        assert_eq!(db.store.last_user_message_at().unwrap(), None);
        for minute in [5, 2] {
            let session = Session::new(SessionId::mint(), at(0), None);
            let id = db.store.open(&session).unwrap();
            let message = UserMessage::new(MessageId::mint(), at(minute), "hi");
            SessionRepository::append(&db.store, &id, &[Message::User(message)]).unwrap();
        }

        assert_eq!(db.store.last_user_message_at().unwrap(), Some(at(5)));
    }

    #[test]
    fn a_scheduled_task_round_trips_its_state_changes_and_a_delete_takes_its_runs() {
        let db = db();
        let store: &dyn RoundStore = &db.store;
        let mut task = ScheduledTask {
            id: ScheduledTaskId::mint(),
            name: None,
            prompt: "Tell me what the school wrote".into(),
            trigger: Trigger::Mail("from:school.nl".into()),
            wait_for_idle: false,
            scope: vec!["gmail".into()],
            enabled: true,
            next_at: Some(at(1)),
            mark: None,
            attempts: 0,
            created_at: at(0),
        };
        store.save_task(&task).unwrap();
        task.next_at = Some(at(16));
        task.mark = Some("m9".into());
        task.attempts = 2;
        task.enabled = false;
        task.name = Some("School".into());
        task.trigger = Trigger::Weekly;
        task.wait_for_idle = true;
        task.scope = Vec::new();
        store.save_task(&task).unwrap();
        let run = TaskRun {
            id: RoundId::mint(),
            task_id: task.id,
            started_at: at(1),
            ended_at: at(2),
            outcome: RoundOutcome::Unchanged,
            failure: None,
            session_id: Some(SessionId("s1".into())),
            model: None,
        };
        store.record_task_run(&run, 10).unwrap();
        let failed = TaskRun {
            id: RoundId::mint(),
            started_at: at(3),
            ended_at: at(4),
            outcome: RoundOutcome::Failed,
            failure: Some(TaskFailure::Model),
            session_id: None,
            ..run.clone()
        };
        store.record_task_run(&failed, 10).unwrap();

        assert_eq!(store.scheduled_tasks().unwrap(), [task.clone()]);
        assert_eq!(store.task_runs().unwrap(), [failed, run]);
        store.delete_task(task.id).unwrap();
        assert!(store.scheduled_tasks().unwrap().is_empty());
        assert!(store.task_runs().unwrap().is_empty());
    }
}

mod matters {
    use pa_application::port::outbound::{MatterStore, MatterSweep, SweepOutcome};
    use pa_domain::matter::{
        ItemKind, Matter, MatterAct, MatterAnswer, MatterOption, MatterSource, MatterState, SeenItem,
    };
    use pa_domain::model::MatterId;

    use super::*;

    fn at(minutes: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + minutes * 60, 0).unwrap()
    }

    fn matter(opened: i64) -> Matter {
        let option = |label: &str, act| MatterOption { label: label.into(), consequence: "x".into(), act };
        Matter {
            id: MatterId::mint(),
            title: "Renew it?".into(),
            context: "It is late.".into(),
            sources: vec![MatterSource {
                kind: ItemKind::Task,
                key: "task:1".into(),
                label: "Passport".into(),
                target: Some("1".into()),
            }],
            waiting_for: Some("The town hall".into()),
            options: vec![
                option("Yes", MatterAct::CompleteTask),
                option("Later", MatterAct::PostponeTask(7)),
            ],
            recommended: Some(1),
            reason: "No trip.".into(),
            due: NaiveDate::from_ymd_opt(2026, 11, 20),
            ends: Some(at(30)),
            state: MatterState::Open,
            opened_at: at(opened),
            closed_at: None,
            answer: None,
            outcome: None,
        }
    }

    #[test]
    fn a_matter_round_trips_open_and_answered() {
        let db = db();
        let store: &dyn MatterStore = &db.store;
        let mut one = matter(1);
        store.save_matter(&one, 10).unwrap();
        assert_eq!(store.matters().unwrap(), [one.clone()]);

        one.state = MatterState::Answered;
        one.closed_at = Some(at(2));
        one.answer = Some(MatterAnswer {
            option: Some(1),
            text: Some("In May".into()),
            message: Some("Hi, in May.".into()),
        });
        one.outcome = Some("Moved.".into());
        store.save_matter(&one, 10).unwrap();
        assert_eq!(store.matters().unwrap(), [one]);
    }

    #[test]
    fn only_the_oldest_closed_matters_are_dropped() {
        let db = db();
        let store: &dyn MatterStore = &db.store;
        let open = matter(0);
        store.save_matter(&open, 1).unwrap();
        let closed =
            |minute| Matter { state: MatterState::Dismissed, closed_at: Some(at(minute)), ..matter(minute) };
        let (old, new) = (closed(1), closed(2));
        store.save_matter(&old, 1).unwrap();
        store.save_matter(&new, 1).unwrap();

        assert_eq!(store.matters().unwrap(), [open, new]);
    }

    #[test]
    fn what_was_seen_and_the_last_sweep_are_replaced() {
        let db = db();
        let store: &dyn MatterStore = &db.store;
        let mut seen = SeenItem {
            key: "task:1".into(),
            content: "Passport".into(),
            since: at(1),
            asked: None,
            muted: false,
        };
        store.save_seen(&seen).unwrap();
        seen.asked = Some("due".into());
        seen.muted = true;
        store.save_seen(&seen).unwrap();
        assert_eq!(store.seen_items().unwrap(), [seen]);
        store.forget_seen("task:1").unwrap();
        assert!(store.seen_items().unwrap().is_empty());

        assert_eq!(store.last_sweep().unwrap(), None);
        for (minute, outcome) in [(1, SweepOutcome::Failed), (2, SweepOutcome::Raised)] {
            store.record_sweep(&MatterSweep { at: at(minute), outcome, read: 3, raised: 1 }).unwrap();
        }
        let last = store.last_sweep().unwrap().unwrap();
        assert_eq!((last.at, last.outcome, last.read), (at(2), SweepOutcome::Raised, 3));
    }
}

mod modes {
    use super::*;
    use pa_application::port::outbound::ModeStore;
    use pa_domain::modes::{ModeCatalog, ModeDefinition};

    #[test]
    fn the_catalog_is_none_until_saved_and_reads_back_in_order_with_its_defaults() {
        let db = db();
        assert_eq!(db.store.mode_catalog().unwrap(), None);

        let mut catalog = ModeCatalog::default();
        catalog.modes.insert(
            0,
            ModeDefinition {
                id: ModeId("a1b2".into()),
                name: "Coach".into(),
                symbol: "!".into(),
                description: String::new(),
                command: "coach".into(),
                prompt: "You coach.\nBriefly.".into(),
                retired: false,
            },
        );
        catalog.modes[3].retired = true;
        catalog.session_default = ModeId("a1b2".into());
        db.store.save_mode_catalog(&catalog).unwrap();
        assert_eq!(db.store.mode_catalog().unwrap(), Some(catalog.clone()));

        catalog.modes.swap(0, 1);
        db.store.save_mode_catalog(&catalog).unwrap();
        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.mode_catalog().unwrap(), Some(catalog));
    }
}

mod migrations {
    use pa_application::port::outbound::DisclosureStore;
    use pa_domain::connector::{ApprovalChoice, Disclosure};
    use pa_domain::model::{ApprovalId, DisclosureId};

    use super::*;

    #[test]
    fn a_reopened_database_keeps_its_data_and_applies_no_migration_twice() {
        let db = db();
        let saved = fact("kept");
        FactStore::save(&db.store, &saved).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();
        assert_eq!(reopened.find_by_id(saved.id).unwrap(), Some(saved));
        let versions: i64 =
            db.raw().query_row("SELECT count(*) FROM schema_history", [], |r| r.get(0)).unwrap();
        assert_eq!(versions, 50);
    }

    #[test]
    fn v38_adds_an_empty_table_of_addresses_and_keeps_every_relation_and_fact() {
        let (_dir, path, raw) = database_at(37);
        let anna = RelationId::mint();
        raw.execute("INSERT INTO relations (id, name) VALUES (?1, 'Anna')", [anna.to_string()]).unwrap();
        let before: i64 = raw.query_row("SELECT count(*) FROM schema_history", [], |r| r.get(0)).unwrap();

        let store = SqliteStore::open(&path).unwrap();

        assert_eq!(
            RelationStore::all(&store).unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["Anna"]
        );
        assert!(store.addresses().unwrap().is_empty());
        let after: i64 = raw.query_row("SELECT count(*) FROM schema_history", [], |r| r.get(0)).unwrap();
        // V38 to V47, and V49 to V51.
        assert_eq!(after, before + 13);
    }

    #[test]
    fn v39_adds_the_empty_tables_of_the_mail_inbox_runs_and_keeps_every_mail_assist_row() {
        use pa_application::port::outbound::{MailAssistStore, MailInboxRunStore};
        let (_dir, path, raw) = database_at(38);
        raw.execute(
            "INSERT INTO mail_assist (mail_id, thread_id, kind, body, created_at, updated_at) VALUES ('m1', 't', 'summary', 'b', 0, 0)",
            [],
        )
        .unwrap();

        let store = SqliteStore::open(&path).unwrap();

        assert_eq!(MailAssistStore::all(&store).unwrap().len(), 1);
        assert!(store.latest().unwrap().is_none());
        assert!(store.taken().unwrap().is_empty());
    }

    #[test]
    fn v41_adds_the_local_calendar_personal_and_no_event_to_a_database_of_v40() {
        let (_dir, path, raw) = database_at(40);
        let anna = RelationId::mint();
        raw.execute("INSERT INTO relations (id, name) VALUES (?1, 'Anna')", [anna.to_string()]).unwrap();

        let store = SqliteStore::open(&path).unwrap();

        let calendars = CalendarStore::calendars(&store).unwrap();
        assert_eq!(calendars.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Personal"]);
        let events: i64 = raw.query_row("SELECT count(*) FROM calendar_events", [], |r| r.get(0)).unwrap();
        assert_eq!(events, 0);
        assert_eq!(RelationStore::all(&store).unwrap().len(), 1);
    }

    /// ADR 0078: V42 lets a row of a Mail Inbox Run be closed as `spam`. The rebuild of `mail_inbox_run_mails` keeps
    /// every column and row of V40, in the same order, the `waiting_for` flag, the 'applied' rows, and the Tasks an
    /// Apply recorded in `mail_inbox_run_acts`, which has a foreign key to the table.
    #[test]
    fn v42_keeps_every_row_and_applied_task_of_the_mail_inbox_runs_and_lets_a_row_close_as_spam() {
        use pa_application::port::outbound::MailInboxRunStore;
        use pa_domain::mail::InboxRowClosed;
        let (_dir, path, raw) = database_at(41);
        raw.execute_batch(
            "INSERT INTO mail_inbox_runs (id, origin, started_at) VALUES (1, 'user', 5);
             INSERT INTO mail_inbox_run_mails (mail_id, run_id, thread_id, position, state, closed_as, closed_at, waiting_for) VALUES
                 ('m1', 1, 't1', 1, 'proposed', 'archived', 7, 0),
                 ('m2', 1, 't2', 2, 'no_verdict', NULL, NULL, 0),
                 ('m3', 1, 't3', 3, 'proposed', 'gone', 9, 0),
                 ('m4', 1, 't4', 4, 'proposed', 'applied', 11, 1);
             INSERT INTO mail_inbox_run_acts (id, mail_id, act, task_id, applied_at) VALUES
                 (3, 'm4', 'task', '00000000-0000-4000-8000-00000000000a', 11),
                 (8, 'm4', 'waiting_for', '00000000-0000-4000-8000-00000000000b', 11);",
        )
        .unwrap();
        let before_columns = columns(&raw, "mail_inbox_run_mails");
        let before = rows(&raw, "mail_inbox_run_mails", &before_columns);
        let acts_columns = columns(&raw, "mail_inbox_run_acts");
        let acts_before = rows(&raw, "mail_inbox_run_acts", &acts_columns);
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let raw = Connection::open(&path).unwrap();
        assert_eq!(columns(&raw, "mail_inbox_run_mails"), before_columns);
        assert_eq!(rows(&raw, "mail_inbox_run_mails", &before_columns), before);
        assert_eq!(columns(&raw, "mail_inbox_run_acts"), acts_columns);
        assert_eq!(rows(&raw, "mail_inbox_run_acts", &acts_columns), acts_before);
        assert_eq!(store.acts().unwrap().len(), 2);
        let violations: i64 =
            raw.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
        assert_eq!(violations, 0);
        assert!(
            store.close("m2", Some(InboxRowClosed::Spam), "2026-11-01T01:00:00Z".parse().unwrap()).unwrap()
        );
        let closed: Vec<_> = store.mails().unwrap().into_iter().map(|m| m.closed_as).collect();
        assert_eq!(
            closed,
            [
                Some(InboxRowClosed::Archived),
                Some(InboxRowClosed::Spam),
                Some(InboxRowClosed::Gone),
                Some(InboxRowClosed::Applied)
            ]
        );
        let max: i64 = raw.query_row("SELECT max(version) FROM schema_history", [], |r| r.get(0)).unwrap();
        assert_eq!(max, 51);
        let v42: i64 = raw
            .query_row("SELECT count(*) FROM schema_history WHERE version = 42", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v42, 1);
    }

    /// A database as it was at `version`, with the migrations up to it applied and recorded.
    fn database_at(version: i64) -> (TempDir, PathBuf, Connection) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "CREATE TABLE schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .unwrap();
        // V30 calls these; SqliteStore registers the real ones. Facts added at an old version get no stems.
        for name in ["stems_nl", "stems_en"] {
            raw.create_scalar_function(name, 1, rusqlite::functions::FunctionFlags::SQLITE_UTF8, |_| {
                Ok(String::new())
            })
            .unwrap();
        }
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        for each in 1..=version {
            let file = std::fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.file_name().unwrap().to_string_lossy().starts_with(&format!("V{each}__")))
                .unwrap();
            raw.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
            raw.execute("INSERT INTO schema_history (version, description) VALUES (?1, 'old')", [each])
                .unwrap();
        }
        (dir, path, raw)
    }

    #[test]
    fn v25_adds_the_table_of_changes_and_the_consent_to_a_database_of_v24_and_an_old_answer_covers_no_send() {
        use pa_application::port::outbound::SyncStore;
        let (_dir, path, raw) = database_at(24);
        raw.execute_batch(
            "INSERT INTO extension_settings (connector, connected_at, keep_all, chosen, interval_minutes)
             VALUES ('acme', 1000000, 1, '[]', 5)",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let settings = store.extension_settings("acme").unwrap();
        assert!(settings.connected_at.is_some());
        assert_eq!((settings.consent, settings.approves_changes()), (None, None));
        assert!(store.pending_changes().unwrap().is_empty());
    }

    #[test]
    fn v27_keeps_the_linked_items_and_the_waiting_completions_of_a_database_of_v26_and_agrees_on_what_they_hold()
     {
        use pa_application::port::outbound::SyncStore;
        use pa_domain::tasks::{Change, Fields, PendingChange};
        let (_dir, path, raw) = database_at(26);
        raw.execute_batch(
            "INSERT INTO projects (id, title, description, position, connector, external_id)
                 VALUES ('00000000-0000-4000-8000-000000000001', 'Shopping', '', 0, 'acme', 'p1');
             INSERT INTO tasks (id, project_id, title, description, done, due, position, connector, external_id, repeats) VALUES
                 ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Milk', 'two litres', 0, '2026-11-20', 0, 'acme', 't1', NULL),
                 ('00000000-0000-4000-8000-000000000003', NULL, 'Mine', 'only here', 0, NULL, 1, NULL, NULL, NULL);
             INSERT INTO subtasks (id, task_id, title, description, done, due, position, connector, external_id, repeats) VALUES
                 ('00000000-0000-4000-8000-000000000004', '00000000-0000-4000-8000-000000000002', 'Oat', '', 0, NULL, 0, 'acme', 's1', NULL);
             INSERT INTO pending_changes (write_key, connector, external_id, done, made_by, made_at, attempts, tried_key, tried_done) VALUES
                 ('k1', 'acme', 't1', 1, 'user', 10, 2, 'k1', 1),
                 ('k2', 'acme', 's1', 0, 'user', 11, 0, NULL, NULL);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let stored = store.pending_changes().unwrap();
        assert_eq!(
            stored
                .iter()
                .map(|c| (c.key.as_str(), c.change, c.attempts, c.tried.clone()))
                .collect::<Vec<_>>(),
            [
                ("k1", Change::Done(true), 2, Some(("k1".to_string(), true))),
                ("k2", Change::Done(false), 0, None)
            ]
        );
        let linked = store.linked("acme").unwrap();
        assert_eq!(
            linked.iter().map(|i| (i.external_id.as_str(), i.agreed.clone())).collect::<Vec<_>>(),
            [
                (
                    "t1",
                    Some(Fields {
                        title: "Milk".into(),
                        description: "two litres".into(),
                        due: "2026-11-20".parse().ok()
                    })
                ),
                ("s1", Some(Fields { title: "Oat".into(), description: String::new(), due: None }))
            ]
        );
        assert!(linked.iter().all(|i| i.replaced.is_empty()));
        let tasks = store.all_tasks().unwrap();
        assert_eq!(tasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Milk", "Mine"]);
        assert!(tasks[0].link.is_some() && tasks[1].link.is_none());
        let raw = Connection::open(&path).unwrap();
        let unlinked: Option<String> =
            raw.query_row("SELECT agreed_title FROM tasks WHERE title = 'Mine'", [], |r| r.get(0)).unwrap();
        assert_eq!(unlinked, None, "an item that is not linked has agreed on nothing");
        // One row per item and kind: an edit and a completion of one item wait together, two completions do not.
        let edit = PendingChange { change: Change::Edit, key: "k3".into(), ..stored[0].clone() };
        store.add_change(&edit).unwrap();
        assert!(store.add_change(&PendingChange { key: "k4".into(), ..stored[0].clone() }).is_err());
    }

    #[test]
    fn v28_keeps_the_linked_items_and_every_stored_change_of_a_database_of_v27_and_adds_the_notice() {
        use pa_application::port::outbound::SyncStore;
        use pa_domain::tasks::{Change, Notice, PendingChange};
        let (_dir, path, raw) = database_at(27);
        raw.execute_batch(
            "INSERT INTO projects (id, title, description, position, connector, external_id)
                 VALUES ('00000000-0000-4000-8000-000000000001', 'Shopping', '', 0, 'acme', 'p1');
             INSERT INTO tasks (id, project_id, title, description, done, due, position, connector, external_id, repeats,
                                agreed_title, agreed_description, agreed_due, replaced) VALUES
                 ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Milk', '', 0, NULL, 0, 'acme', 't1', NULL,
                  'Milk', '', NULL, '{\"title\":\"mine\"}'),
                 ('00000000-0000-4000-8000-000000000003', '00000000-0000-4000-8000-000000000001', 'Eggs', '', 0, NULL, 1, NULL, NULL, NULL,
                  NULL, NULL, NULL, NULL);
             INSERT INTO subtasks (id, task_id, title, description, done, due, position, connector, external_id, repeats) VALUES
                 ('00000000-0000-4000-8000-000000000004', '00000000-0000-4000-8000-000000000002', 'Oat', '', 0, NULL, 0, 'acme', 's1', NULL);
             INSERT INTO pending_changes (write_key, connector, external_id, kind, flag, made_by, made_at, attempts, tried_edit) VALUES
                 ('k1', 'acme', 't1', 'done', 1, 'user', 10, 2, NULL),
                 ('k2', 'acme', 't1', 'edit', NULL, 'user', 11, 0, '{\"title\":\"x\"}'),
                 ('k3', 'acme', '00000000-0000-4000-8000-000000000003', 'create', NULL, 'user', 12, 1, NULL),
                 ('k4', 'acme', 's1', 'delete', NULL, 'user', 13, 0, NULL);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let stored = store.pending_changes().unwrap();
        assert_eq!(
            stored.iter().map(|c| (c.key.as_str(), c.change, c.attempts)).collect::<Vec<_>>(),
            [
                ("k1", Change::Done(true), 2),
                ("k2", Change::Edit, 0),
                ("k3", Change::Create, 1),
                ("k4", Change::Delete, 0)
            ]
        );
        assert_eq!(stored[1].tried_edit.title.as_deref(), Some("x"));
        let tasks = store.all_tasks().unwrap();
        assert_eq!(tasks[0].link.as_ref().unwrap().replaced.title.as_deref(), Some("mine"));
        assert!(tasks.iter().all(|t| t.link.as_ref().is_none_or(|l| l.notice.is_none() && !l.deleting)));
        assert_eq!(store.linked("acme").unwrap().len(), 2);
        // The new column takes the notices and rejects any other text.
        store.set_notice("acme", "t1", Some(Notice::DeleteFailed)).unwrap();
        store.set_notice("acme", "s1", Some(Notice::ChangedAtConnector)).unwrap();
        assert_eq!(store.all_tasks().unwrap()[0].link.as_ref().unwrap().notice, Some(Notice::DeleteFailed));
        assert_eq!(
            store.all_subtasks().unwrap()[0].link.as_ref().unwrap().notice,
            Some(Notice::ChangedAtConnector)
        );
        let raw = Connection::open(&path).unwrap();
        assert!(raw.execute("UPDATE tasks SET notice = 'other'", []).is_err());
        let kinds: i64 = raw.query_row("SELECT count(*) FROM pending_changes", [], |r| r.get(0)).unwrap();
        assert_eq!(kinds, 4);
        let _ = PendingChange::new_key;
    }

    #[test]
    fn v26_lets_a_disclosure_belong_to_no_session_and_keeps_the_one_a_database_of_v25_had() {
        let (_dir, path, raw) = database_at(25);
        raw.execute_batch(
            "INSERT INTO sessions (id, opened_at) VALUES ('s1', 0);
             INSERT INTO disclosures (id, session_id, reply_id, connector, tool, arguments, approval_id, choice, disclosed_at) VALUES
                 ('00000000-0000-4000-8000-000000000001', 's1', '00000000-0000-4000-8000-000000000002', 'gmail', 'search', '{}', '00000000-0000-4000-8000-000000000003', 'ONCE', 5),
                 ('00000000-0000-4000-8000-000000000004', 's1', '00000000-0000-4000-8000-000000000005', 'gmail', 'get', '{}', '00000000-0000-4000-8000-000000000006', 'SESSION', 6);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let kept = DisclosureStore::all(&store).unwrap();
        assert_eq!(kept.iter().map(|d| d.tool.as_str()).collect::<Vec<_>>(), ["get", "search"]);
        assert!(kept.iter().all(|d| d.session_id == Some(SessionId("s1".into())) && d.reply_id.is_some()));
        let sent = Disclosure {
            id: DisclosureId::mint(),
            session_id: None,
            reply_id: None,
            connector: "acme".into(),
            tool: "item_close".into(),
            arguments: r#"{"id":"t1","title":"Milk"}"#.into(),
            destination: None,
            approval_id: ApprovalId::mint(),
            choice: ApprovalChoice::Always,
            disclosed_at: instant("2026-11-19T08:00:00Z"),
        };
        DisclosureStore::save(&store, &sent).unwrap();
        assert_eq!(DisclosureStore::all(&store).unwrap()[0], sent);
        assert!(store.exists_for(sent.approval_id).unwrap());
        assert_eq!(DisclosureStore::delete(&store, sent.id).unwrap(), Some(sent));
    }

    #[test]
    fn v32_keeps_the_mail_assist_rows_of_a_database_of_v31_with_no_origin_and_adds_the_run_log() {
        use pa_application::port::outbound::MailAssistStore;
        use pa_domain::mail::{MailAssistKind, MailAssistRun, MailRunOutcome};
        let (_dir, path, raw) = database_at(31);
        raw.execute(
            "INSERT INTO mail_assist (mail_id, thread_id, kind, body, created_at, updated_at) VALUES ('old', 't', 'summary', 'b', 0, 0)",
            [],
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let kept = MailAssistStore::find(&store, "old", MailAssistKind::Summary).unwrap().unwrap();
        assert_eq!((kept.body.as_str(), kept.origin), ("b", None));
        let run = MailAssistRun {
            task: "sweep".into(),
            started_at: instant("2026-11-19T08:00:00Z"),
            ended_at: instant("2026-11-19T08:00:01Z"),
            outcome: MailRunOutcome::Done,
            handled: 0,
            skipped: 0,
            deleted: 1,
            blanked: 0,
        };
        store.log_run(&run).unwrap();
        assert_eq!(store.run_log().unwrap(), [run]);
    }

    /// Every row of `table` with every column the table has, by rowid, as text.
    fn rows(raw: &Connection, table: &str, columns: &[String]) -> Vec<Vec<Option<String>>> {
        let sql = format!("SELECT {} FROM {table} ORDER BY rowid", columns.join(", "));
        let mut statement = raw.prepare(&sql).unwrap();
        statement
            .query_map([], |row| {
                (0..columns.len())
                    .map(|i| {
                        row.get::<_, rusqlite::types::Value>(i).map(|value| match value {
                            rusqlite::types::Value::Null => None,
                            rusqlite::types::Value::Integer(n) => Some(n.to_string()),
                            rusqlite::types::Value::Text(t) => Some(t),
                            other => Some(format!("{other:?}")),
                        })
                    })
                    .collect()
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn columns(raw: &Connection, table: &str) -> Vec<String> {
        let mut statement = raw.prepare(&format!("PRAGMA table_info({table})")).unwrap();
        statement.query_map([], |row| row.get::<_, String>(1)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    /// ADR 0066: V33 gives each standing Approval an origin, `model` for every grant made before, and lets
    /// `mail_assist` hold a proposal. The rebuild of `mail_assist` keeps every column of V32, `origin` included, and
    /// every value.
    #[test]
    fn v33_keeps_every_mail_assist_row_and_column_and_makes_the_old_grants_model_grants() {
        use pa_application::port::outbound::{ApprovalStore, MailAssistStore};
        use pa_domain::connector::ApprovalOrigin;
        use pa_domain::mail::{MailAssistEntry, MailAssistKind, MailAssistOrigin};
        let (_dir, path, raw) = database_at(32);
        raw.execute_batch(
            "INSERT INTO mail_assist (mail_id, thread_id, kind, body, model, created_at, updated_at, origin) VALUES
                 ('m1', 't1', 'summary', 'Sum', 'qwen', 10, 20, 'prefetch'),
                 ('m1', 't1', 'verdict', '{\"v\":1}', NULL, 11, 21, 'user'),
                 ('m2', 't2', 'draft', 'Dear', NULL, 12, 22, NULL);
             INSERT INTO mail_assist_runs (task, ran_at) VALUES ('sweep', 5);
             INSERT INTO sessions (id, opened_at) VALUES ('s1', 0);
             INSERT INTO standing_approvals (id, connector, tool, session_id, granted_at) VALUES
                 ('00000000-0000-4000-8000-0000000000b1', 'gmail', 'search_messages', NULL, 1),
                 ('00000000-0000-4000-8000-0000000000b2', 'gmail', 'modify_labels', 's1', 2);",
        )
        .unwrap();
        let before_columns = columns(&raw, "mail_assist");
        let before = rows(&raw, "mail_assist", &before_columns);
        let grants_before = rows(&raw, "standing_approvals", &columns(&raw, "standing_approvals"));
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let raw = Connection::open(&path).unwrap();
        let after_columns = columns(&raw, "mail_assist");
        assert_eq!(after_columns, before_columns, "no column of V32 is lost or moved");
        assert!(before_columns.contains(&"origin".to_string()));
        assert_eq!(rows(&raw, "mail_assist", &before_columns), before);
        let grant_columns = columns(&raw, "standing_approvals");
        assert_eq!(grant_columns.last().map(String::as_str), Some("origin"));
        let grants_after = rows(&raw, "standing_approvals", &grant_columns);
        assert_eq!(
            grants_after.iter().map(|row| row[..row.len() - 1].to_vec()).collect::<Vec<_>>(),
            grants_before
        );
        assert!(grants_after.iter().all(|row| row.last().unwrap().as_deref() == Some("model")));
        let indexes: Vec<String> = raw
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name IN ('mail_assist', 'standing_approvals') AND sql IS NOT NULL ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(indexes, ["mail_assist_by_age", "standing_approvals_scope"]);
        let versions: i64 =
            raw.query_row("SELECT max(version) FROM schema_history", [], |r| r.get(0)).unwrap();
        assert_eq!(versions, 51);

        let always = store.standing_always().unwrap();
        assert_eq!(always.len(), 1);
        assert_eq!(always[0].origin, ApprovalOrigin::Model);
        let kept = MailAssistStore::find(&store, "m1", MailAssistKind::Summary).unwrap().unwrap();
        assert_eq!((kept.model.as_deref(), kept.origin), (Some("qwen"), Some(MailAssistOrigin::Prefetch)));
        let proposal = MailAssistEntry {
            mail_id: "m2".into(),
            thread_id: "t2".into(),
            kind: MailAssistKind::Triage,
            body: r#"{"act":"archive","reason":"Done."}"#.into(),
            model: Some("qwen".into()),
            origin: Some(MailAssistOrigin::User),
            created_at: instant("2026-11-19T08:00:00Z"),
            updated_at: instant("2026-11-19T08:00:00Z"),
        };
        MailAssistStore::save(&store, &proposal).unwrap();
        assert_eq!(MailAssistStore::find(&store, "m2", MailAssistKind::Triage).unwrap(), Some(proposal));
    }

    #[test]
    fn v22_adds_subtasks_to_a_database_of_v21_and_keeps_its_projects_and_tasks() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "CREATE TABLE schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .unwrap();
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        for version in 1..=21 {
            let file = std::fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name().unwrap().to_string_lossy().starts_with(&format!("V{version}__"))
                })
                .unwrap();
            raw.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
            raw.execute("INSERT INTO schema_history (version, description) VALUES (?1, 'old')", [version])
                .unwrap();
        }
        raw.execute_batch(
            "INSERT INTO projects (id, title, description, position) VALUES ('00000000-0000-4000-8000-000000000001', 'Work', 'd', 0);
             INSERT INTO tasks (id, project_id, title, description, done, due, position) VALUES
                 ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Rent', 'pay', 1, '2026-11-20', 0),
                 ('00000000-0000-4000-8000-000000000003', NULL, 'Gas', '', 0, NULL, 1);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let tasks = store.all_tasks().unwrap();
        assert_eq!(tasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Rent", "Gas"]);
        assert_eq!((tasks[0].done, tasks[0].due.map(|d| d.to_string())), (true, Some("2026-11-20".into())));
        assert_eq!(store.projects().unwrap().len(), 1);
        assert!(store.all_subtasks().unwrap().is_empty());
        let subtask = Subtask {
            id: SubtaskId::mint(),
            task: tasks[1].id,
            title: "Meter".into(),
            description: String::new(),
            done: false,
            due: None,
            link: None,
            repeats: None,
            unsent: None,
            below: Vec::new(),
        };
        assert!(store.add_subtask(&subtask).unwrap());
        assert_eq!(store.all_subtasks().unwrap(), [subtask]);
    }

    #[test]
    fn v23_adds_archived_to_a_database_of_v22_and_keeps_its_projects_tasks_and_subtasks_not_archived() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "CREATE TABLE schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .unwrap();
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        for version in 1..=22 {
            let file = std::fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name().unwrap().to_string_lossy().starts_with(&format!("V{version}__"))
                })
                .unwrap();
            raw.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
            raw.execute("INSERT INTO schema_history (version, description) VALUES (?1, 'old')", [version])
                .unwrap();
        }
        raw.execute_batch(
            "INSERT INTO projects (id, title, description, position) VALUES ('00000000-0000-4000-8000-000000000001', 'Work', 'd', 0);
             INSERT INTO tasks (id, project_id, title, description, done, due, position) VALUES
                 ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Rent', 'pay', 1, '2026-11-20', 0);
             INSERT INTO subtasks (id, task_id, title, description, done, due, position) VALUES
                 ('00000000-0000-4000-8000-000000000003', '00000000-0000-4000-8000-000000000002', 'Call', '', 0, NULL, 0);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let projects = store.projects().unwrap();
        assert_eq!(
            projects.iter().map(|p| (p.title.as_str(), p.archived)).collect::<Vec<_>>(),
            [("Work", false)]
        );
        assert_eq!(store.all_tasks().unwrap().len(), 1);
        assert_eq!(store.all_subtasks().unwrap().len(), 1);
        assert!(store.set_project_archived(projects[0].id, true).unwrap().unwrap().archived);
        assert!(SqliteStore::open(&path).unwrap().projects().unwrap()[0].archived);
    }

    #[test]
    fn v24_adds_links_to_a_database_of_v23_and_keeps_its_projects_tasks_and_subtasks_not_linked() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "CREATE TABLE schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .unwrap();
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        for version in 1..=23 {
            let file = std::fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name().unwrap().to_string_lossy().starts_with(&format!("V{version}__"))
                })
                .unwrap();
            raw.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
            raw.execute("INSERT INTO schema_history (version, description) VALUES (?1, 'old')", [version])
                .unwrap();
        }
        raw.execute_batch(
            "INSERT INTO projects (id, title, description, position) VALUES ('00000000-0000-4000-8000-000000000001', 'Work', 'd', 0);
             INSERT INTO tasks (id, project_id, title, description, done, due, position) VALUES
                 ('00000000-0000-4000-8000-000000000002', '00000000-0000-4000-8000-000000000001', 'Rent', 'pay', 1, '2026-11-20', 0);
             INSERT INTO subtasks (id, task_id, title, description, done, due, position) VALUES
                 ('00000000-0000-4000-8000-000000000003', '00000000-0000-4000-8000-000000000002', 'Call', '', 0, NULL, 0);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let projects = store.projects().unwrap();
        assert_eq!(
            projects.iter().map(|p| (p.title.as_str(), p.link.clone())).collect::<Vec<_>>(),
            [("Work", None)]
        );
        let tasks = store.all_tasks().unwrap();
        assert_eq!(
            tasks
                .iter()
                .map(|t| (t.title.as_str(), t.done, t.link.clone(), t.repeats.clone()))
                .collect::<Vec<_>>(),
            [("Rent", true, None, None)]
        );
        assert_eq!(tasks[0].project, Some(projects[0].id));
        let subtasks = store.all_subtasks().unwrap();
        assert_eq!(
            subtasks.iter().map(|t| (t.title.as_str(), t.task, t.link.clone())).collect::<Vec<_>>(),
            [("Call", tasks[0].id, None)]
        );
    }

    fn migrated_up_to(path: &std::path::Path, last: i64) -> Connection {
        let raw = Connection::open(path).unwrap();
        raw.execute_batch(
            "CREATE TABLE schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .unwrap();
        let migrations = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        for version in 1..=last {
            let file = std::fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name().unwrap().to_string_lossy().starts_with(&format!("V{version}__"))
                })
                .unwrap();
            raw.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
            raw.execute("INSERT INTO schema_history (version, description) VALUES (?1, 'old')", [version])
                .unwrap();
        }
        raw
    }

    #[test]
    fn v30_builds_the_keyword_index_again_with_stems_for_every_current_and_superseded_fact() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = migrated_up_to(&path, 29);
        raw.execute_batch(
            "INSERT INTO facts (id, statement, subject_type, provenance, valid_from, valid_to, message_id) VALUES
                 ('00000000-0000-4000-8000-0000000000f1', 'Mijn fiets is vorige maand gestolen bij het station.', 'USER', 'ASSERTED', 0, NULL, '00000000-0000-4000-8000-0000000000a1'),
                 ('00000000-0000-4000-8000-0000000000f2', 'My car insurance renews on 1 November.', 'USER', 'ASSERTED', 0, 5, '00000000-0000-4000-8000-0000000000a2');
             INSERT INTO facts_fts (id, statement) VALUES
                 ('00000000-0000-4000-8000-0000000000f1', 'Mijn fiets is vorige maand gestolen bij het station.'),
                 ('00000000-0000-4000-8000-0000000000f2', 'My car insurance renews on 1 November.');",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();

        let found = |facts: Vec<Fact>| facts.into_iter().map(|f| f.id.to_string()).collect::<Vec<_>>();
        assert_eq!(
            found(store.search_by_keyword("fietsen", 10, 0.0).unwrap()),
            ["00000000-0000-4000-8000-0000000000f1"]
        );
        assert_eq!(
            found(store.search_history_by_keyword("insurances renewing", 10).unwrap()),
            ["00000000-0000-4000-8000-0000000000f2"]
        );
        let raw = Connection::open(&path).unwrap();
        let rows: i64 = raw.query_row("SELECT count(*) FROM facts_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 2);
        let secure_delete: i64 = raw
            .query_row("SELECT v FROM facts_fts_config WHERE k = 'secure-delete'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(secure_delete, 1);
    }

    #[test]
    fn v47_switches_off_the_built_in_modes_that_are_not_a_default_and_keeps_the_users_own() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        drop(SqliteStore::open(&path).unwrap());
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "DELETE FROM schema_history WHERE version = 47;
             INSERT INTO modes (id, position, name, symbol, description, command, prompt, retired) VALUES
                 ('SPARRING', 0, 'Sparring', '>', '', 'spar', 'p', 0),
                 ('BRAINDUMP', 1, 'Braindump', '=', '', 'dump', 'p', 0),
                 ('ANSWER', 2, 'Answer', '?', '', 'answer', 'p', 0),
                 ('PLAN', 3, 'Plan', '-', '', 'plan', 'p', 0),
                 ('DECIDE', 4, 'Decide', '<', '', 'decide', 'p', 0),
                 ('REFLECT', 5, 'Reflect', '~', '', 'reflect', 'p', 0),
                 ('c0ffee', 6, 'Coach', '!', '', 'coach', 'p', 0);
             INSERT INTO mode_defaults (id, session_mode, voice_note_mode) VALUES (1, 'PLAN', 'BRAINDUMP');",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();
        let catalog = store.mode_catalog().unwrap().unwrap();
        let on: Vec<&str> = catalog.modes.iter().filter(|m| !m.retired).map(|m| m.id.0.as_str()).collect();
        assert_eq!(on, ["SPARRING", "BRAINDUMP", "PLAN", "c0ffee"]);
    }

    #[test]
    fn v19_gives_a_message_stored_with_braindump_on_the_braindump_mode_and_every_other_message_sparring() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = migrated_up_to(&path, 18);
        raw.execute_batch(
            "INSERT INTO sessions (id, opened_at) VALUES ('s1', 0);
             INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled, braindump) VALUES
                 ('00000000-0000-4000-8000-000000000001', 's1', 'USER', 0, 'groceries', NULL, NULL, 1),
                 ('00000000-0000-4000-8000-000000000002', 's1', 'USER', 1, 'why though', NULL, NULL, 0);",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();
        let session = SessionRepository::find(&store, &SessionId("s1".into())).unwrap().unwrap();
        let modes: Vec<ModeId> = session.user_messages().map(|m| m.mode.clone()).collect();
        assert_eq!(modes, [Mode::Braindump.id(), Mode::Sparring.id()]);
    }

    #[test]
    fn v3_moves_each_sessions_intent_into_session_states_and_counts_no_chunks_of_a_pending_extraction_yet() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!("../migrations/V1__initial_schema.sql")).unwrap();
        raw.execute_batch(include_str!("../migrations/V2__thread_summaries.sql")).unwrap();
        raw.execute_batch(
            "CREATE TABLE flyway_schema_history (installed_rank INTEGER, version TEXT, description TEXT, success INTEGER);
             INSERT INTO flyway_schema_history VALUES (1, '1', 'initial schema', 1), (2, '2', 'thread summaries', 1);
             INSERT INTO sessions (id, opened_at, intent) VALUES ('s1', 0, 'Plan the move'), ('s2', 0, NULL);
             INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled)
                 VALUES ('00000000-0000-4000-8000-000000000001', 's1', 'ASSISTANT', 0, 'Go on.', '', '');
             INSERT INTO pending_extractions (reply_id) VALUES ('00000000-0000-4000-8000-000000000001');",
        )
        .unwrap();
        drop(raw);

        let store = SqliteStore::open(&path).unwrap();
        let state = SessionStateStore::find(&store, &SessionId("s1".into())).unwrap().unwrap();
        assert_eq!(state.intent.as_deref(), Some("Plan the move"));
        assert!(state.constraints.is_empty());
        assert_eq!(SessionStateStore::find(&store, &SessionId("s2".into())).unwrap(), None);
        let pending = store.pending_extractions().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(
            (pending[0].reply_id.to_string(), pending[0].chunks_done),
            ("00000000-0000-4000-8000-000000000001".to_string(), 0)
        );
        let raw = Connection::open(&path).unwrap();
        let columns: Vec<String> = raw
            .prepare("SELECT name FROM pragma_table_info('sessions')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(!columns.contains(&"intent".to_string()), "{columns:?}");
    }
}

mod mail_inbox_runs {
    use std::collections::HashSet;

    use pa_application::port::outbound::MailInboxRunStore;
    use pa_domain::mail::{InboxRowClosed, InboxRowState, InboxRunMail, InboxRunOrigin, MailRunOutcome};

    use super::*;

    fn at(hour: u32) -> DateTime<Utc> {
        format!("2026-11-01T{hour:02}:00:00Z").parse().unwrap()
    }

    fn mail(id: &str, run: i64, position: u32) -> InboxRunMail {
        InboxRunMail {
            mail_id: id.into(),
            run_id: run,
            thread_id: format!("t-{id}"),
            position,
            state: InboxRowState::Proposed,
            closed_as: None,
            closed_at: None,
            waiting_for: false,
        }
    }

    #[test]
    fn a_run_its_summary_and_its_mails_are_stored_and_a_mail_is_taken_once() {
        let db = db();
        let store = &db.store;
        let first = store.start(InboxRunOrigin::User, at(1), true).unwrap();
        store.add_mail(&mail("m1", first, 1)).unwrap();
        store.add_mail(&mail("m2", first, 2)).unwrap();
        store.end(first, MailRunOutcome::Done, Some("The batch."), at(2)).unwrap();
        let second = store.start(InboxRunOrigin::Schedule, at(3), false).unwrap();
        store.add_mail(&mail("m1", second, 1)).unwrap();
        store.add_mail(&mail("m3", second, 2)).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();

        let latest = reopened.latest().unwrap().unwrap();
        assert_eq!(
            (latest.id, latest.origin, latest.ended_at, latest.outcome),
            (second, InboxRunOrigin::Schedule, None, None)
        );
        let runs = reopened.runs().unwrap();
        assert_eq!(runs[0].summary.as_deref(), Some("The batch."));
        assert_eq!(
            (runs[0].outcome, runs[0].ended_at, runs[0].older_not_read),
            (Some(MailRunOutcome::Done), Some(at(2)), true)
        );
        let mails: Vec<(String, i64)> =
            reopened.mails().unwrap().into_iter().map(|m| (m.mail_id, m.run_id)).collect();
        assert_eq!(mails, [("m1".into(), first), ("m2".into(), first), ("m3".into(), second)]);
        assert_eq!(reopened.taken().unwrap(), HashSet::from(["m1".to_string(), "m2".into(), "m3".into()]));
    }

    #[test]
    fn trimming_counts_only_runs_that_have_mails() {
        let db = db();
        let store = &db.store;
        let old = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", old, 1)).unwrap();
        store.end(old, MailRunOutcome::Done, Some("Old."), at(2)).unwrap();
        let newer = store.start(InboxRunOrigin::User, at(3), false).unwrap();
        store.add_mail(&mail("m2", newer, 1)).unwrap();
        store.end(newer, MailRunOutcome::Done, Some("Newer."), at(4)).unwrap();
        // A run that took no mail does not use up a place.
        let empty = store.start(InboxRunOrigin::User, at(5), false).unwrap();
        store.end(empty, MailRunOutcome::Stopped, None, at(6)).unwrap();

        store.trim_runs(1).unwrap();

        let summaries: Vec<Option<String>> = store.runs().unwrap().into_iter().map(|r| r.summary).collect();
        assert_eq!(summaries, [None, Some("Newer.".to_string()), None]);
    }

    #[test]
    fn clearing_the_summaries_empties_every_run_summary_and_keeps_the_rows() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        store.end(run, MailRunOutcome::Done, Some("The batch."), at(2)).unwrap();

        store.clear_summaries().unwrap();

        let runs = store.runs().unwrap();
        assert_eq!((runs.len(), runs[0].summary.clone()), (1, None));
        assert_eq!(store.mails().unwrap().len(), 1);
    }

    #[test]
    fn closing_a_row_marks_it_and_undo_clears_only_an_archived_mark() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        store.add_mail(&mail("m2", run, 2)).unwrap();

        assert!(store.close("m1", Some(InboxRowClosed::Archived), at(2)).unwrap());
        assert!(store.close("m2", Some(InboxRowClosed::Kept), at(2)).unwrap());
        assert!(!store.close("m9", Some(InboxRowClosed::Skipped), at(2)).unwrap());
        assert!(store.close("m1", None, at(3)).unwrap());
        assert!(store.close("m2", None, at(3)).unwrap());

        let closed: Vec<(Option<InboxRowClosed>, bool)> =
            store.mails().unwrap().into_iter().map(|m| (m.closed_as, m.closed_at.is_some())).collect();
        assert_eq!(closed, [(None, false), (Some(InboxRowClosed::Kept), true)]);
    }

    #[test]
    fn a_draft_is_deleted_only_when_its_body_is_the_one_given() {
        use pa_application::port::outbound::MailAssistStore;
        use pa_domain::mail::{MailAssistEntry, MailAssistKind};
        let db = db();
        let entry = MailAssistEntry {
            mail_id: "m1".into(),
            thread_id: "t1".into(),
            kind: MailAssistKind::Draft,
            body: "Edited".into(),
            model: None,
            origin: None,
            created_at: at(1),
            updated_at: at(1),
        };
        MailAssistStore::save(&db.store, &entry).unwrap();

        let none =
            MailAssistStore::delete_if_body(&db.store, "m1", MailAssistKind::Draft, "Applied").unwrap();
        let one = MailAssistStore::delete_if_body(&db.store, "m1", MailAssistKind::Draft, "Edited").unwrap();

        assert_eq!((none, one), (0, 1));
        assert!(MailAssistStore::find(&db.store, "m1", MailAssistKind::Draft).unwrap().is_none());
    }

    #[test]
    fn an_applied_draft_is_stored_and_removed() {
        use pa_domain::mail::AppliedDraft;
        let db = db();
        let run = db.store.start(InboxRunOrigin::User, at(1), false).unwrap();
        db.store.add_mail(&mail("m1", run, 1)).unwrap();
        let draft =
            AppliedDraft { mail_id: "m1".into(), body: "Dear Anna".into(), created: true, applied_at: at(2) };
        db.store.add_draft(&draft).unwrap();

        let reopened = SqliteStore::open(&db.path).unwrap();

        assert_eq!(reopened.drafts().unwrap(), [draft]);
        reopened.remove_draft("m1").unwrap();
        assert!(reopened.drafts().unwrap().is_empty());
    }

    #[test]
    fn applied_acts_are_stored_in_order_and_removed_one_by_one() {
        use pa_domain::mail::{AppliedAct, ProposedAct};
        use pa_domain::model::TaskId;
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&InboxRunMail { waiting_for: true, ..mail("m1", run, 1) }).unwrap();
        let (a, b) = (TaskId::mint(), TaskId::mint());
        for (act, task_id) in [(ProposedAct::WaitingFor, a), (ProposedAct::Task, b)] {
            store.add_act(&AppliedAct { mail_id: "m1".into(), act, task_id, applied_at: at(2) }).unwrap();
        }

        let reopened = SqliteStore::open(&db.path).unwrap();

        let acts = reopened.acts().unwrap();
        assert_eq!(
            acts.iter().map(|x| (x.act, x.task_id)).collect::<Vec<_>>(),
            [(ProposedAct::WaitingFor, a), (ProposedAct::Task, b)]
        );
        assert!(reopened.mails().unwrap()[0].waiting_for);
        reopened.remove_act("m1", a).unwrap();
        assert_eq!(reopened.acts().unwrap().len(), 1);
    }

    #[test]
    fn an_inform_is_stored_once_for_a_mail_and_forgotten_after_its_undo() {
        use pa_domain::mail::AppliedInform;
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        let inform = AppliedInform {
            mail_id: "m1".into(),
            note: "Projects/House.md".into(),
            written: "\n\nOffer accepted.\n".into(),
            created: true,
            applied_at: at(2),
        };
        store.add_inform(&inform).unwrap();
        assert!(store.add_inform(&inform).is_err(), "one Inform for each mail");

        let reopened = SqliteStore::open(&db.path).unwrap();

        assert_eq!(reopened.informs().unwrap(), [inform]);
        reopened.remove_inform("m1").unwrap();
        assert!(reopened.informs().unwrap().is_empty());
    }

    #[test]
    fn an_applied_row_is_not_replaced_by_keep_or_skip_and_undo_all_opens_it() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        store.close("m1", Some(InboxRowClosed::Applied), at(2)).unwrap();

        store.close("m1", Some(InboxRowClosed::Kept), at(3)).unwrap();
        assert_eq!(store.mails().unwrap()[0].closed_as, Some(InboxRowClosed::Applied));
        store.close("m1", Some(InboxRowClosed::Archived), at(4)).unwrap();
        assert_eq!(store.mails().unwrap()[0].closed_as, Some(InboxRowClosed::Archived));
        store.close("m1", Some(InboxRowClosed::Applied), at(5)).unwrap();
        store.close("m1", None, at(6)).unwrap();
        assert_eq!(store.mails().unwrap()[0].closed_as, None);
    }

    #[test]
    fn migration_40_keeps_the_rows_of_runs_made_before_it() {
        use rusqlite::Connection;
        let db = db();
        let run = db.store.start(InboxRunOrigin::User, at(1), false).unwrap();
        let mut row = mail("m1", run, 1);
        row.closed_as = Some(InboxRowClosed::Kept);
        row.closed_at = Some(at(2));
        db.store.add_mail(&row).unwrap();
        // Back to the schema of V39: the table as it was, and the history without 40.
        let c = Connection::open(&db.path).unwrap();
        c.execute_batch(
            "DROP TABLE mail_inbox_run_acts;
             ALTER TABLE mail_inbox_run_mails RENAME TO v40;
             CREATE TABLE mail_inbox_run_mails (mail_id TEXT PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES mail_inbox_runs (id), thread_id TEXT NOT NULL, position INTEGER NOT NULL, state TEXT NOT NULL, closed_as TEXT CHECK (closed_as IN ('archived', 'kept', 'skipped', 'gone')), closed_at INTEGER);
             INSERT INTO mail_inbox_run_mails SELECT mail_id, run_id, thread_id, position, state, closed_as, closed_at FROM v40;
             DROP TABLE v40;
             DELETE FROM schema_history WHERE version = 40;",
        )
        .unwrap();
        drop(c);

        let migrated = SqliteStore::open(&db.path).unwrap();

        let kept = migrated.mails().unwrap().remove(0);
        assert_eq!(
            (kept.mail_id.as_str(), kept.closed_as, kept.waiting_for),
            ("m1", Some(InboxRowClosed::Kept), false)
        );
        migrated.close("m1", Some(InboxRowClosed::Applied), at(3)).unwrap();
    }

    #[test]
    fn the_latest_run_is_the_latest_that_took_a_mail() {
        let db = db();
        let store = &db.store;
        let first = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", first, 1)).unwrap();
        let empty = store.start(InboxRunOrigin::Schedule, at(2), false).unwrap();
        store.end(empty, MailRunOutcome::Stopped, None, at(3)).unwrap();

        assert_eq!(store.latest().unwrap().unwrap().id, first);
        assert_eq!(store.runs().unwrap().len(), 2);
    }

    #[test]
    fn keep_and_skip_leave_an_archived_row_alone_and_archive_replaces_them() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        store.close("m1", Some(InboxRowClosed::Archived), at(2)).unwrap();

        assert!(store.close("m1", Some(InboxRowClosed::Kept), at(3)).unwrap());
        let row = store.mails().unwrap().remove(0);
        assert_eq!((row.closed_as, row.closed_at), (Some(InboxRowClosed::Archived), Some(at(2))));

        store.close("m1", None, at(4)).unwrap();
        store.close("m1", Some(InboxRowClosed::Skipped), at(5)).unwrap();
        store.close("m1", Some(InboxRowClosed::Archived), at(6)).unwrap();
        assert_eq!(store.mails().unwrap()[0].closed_as, Some(InboxRowClosed::Archived));
    }

    #[test]
    fn keep_and_skip_leave_a_row_closed_as_spam_alone_and_undo_clears_it() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("m1", run, 1)).unwrap();
        store.close("m1", Some(InboxRowClosed::Spam), at(2)).unwrap();

        store.close("m1", Some(InboxRowClosed::Kept), at(3)).unwrap();
        store.close("m1", Some(InboxRowClosed::Skipped), at(4)).unwrap();
        store.close("m1", Some(InboxRowClosed::Gone), at(4)).unwrap();
        let row = store.mails().unwrap().remove(0);
        assert_eq!((row.closed_as, row.closed_at), (Some(InboxRowClosed::Spam), Some(at(2))));

        store.close("m1", None, at(5)).unwrap();
        assert_eq!(store.mails().unwrap()[0].closed_as, None);
    }

    /// ADR 0078: an applied row keeps its Tasks and its Undo all; Report spam would turn it into a row whose Undo opens it.
    #[test]
    fn a_row_closed_as_applied_is_not_closed_as_spam_and_a_kept_one_is_and_opens_again_with_undo() {
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("applied", run, 1)).unwrap();
        store.add_mail(&mail("kept", run, 2)).unwrap();
        store.close("applied", Some(InboxRowClosed::Applied), at(2)).unwrap();
        store.close("kept", Some(InboxRowClosed::Kept), at(2)).unwrap();

        store.close("applied", Some(InboxRowClosed::Spam), at(3)).unwrap();
        store.close("kept", Some(InboxRowClosed::Spam), at(3)).unwrap();

        let closed: Vec<_> = store.mails().unwrap().into_iter().map(|m| m.closed_as).collect();
        assert_eq!(closed, [Some(InboxRowClosed::Applied), Some(InboxRowClosed::Spam)]);
        store.close("kept", None, at(4)).unwrap();
        assert_eq!(store.mails().unwrap()[1].closed_as, None);
    }

    #[test]
    fn the_sweep_leaves_the_verdict_and_proposal_of_a_mail_in_an_open_row() {
        use pa_application::port::outbound::MailAssistStore;
        use pa_domain::mail::{MailAssistEntry, MailAssistKind, MailAssistOrigin};
        let db = db();
        let store = &db.store;
        let run = store.start(InboxRunOrigin::User, at(1), false).unwrap();
        store.add_mail(&mail("held", run, 1)).unwrap();
        let assist: &dyn MailAssistStore = store;
        for id in ["held", "free"] {
            for kind in [MailAssistKind::Verdict, MailAssistKind::Triage, MailAssistKind::Summary] {
                assist
                    .save(&MailAssistEntry {
                        mail_id: id.into(),
                        thread_id: format!("t-{id}"),
                        kind,
                        body: "b".into(),
                        model: None,
                        origin: Some(MailAssistOrigin::User),
                        created_at: at(1),
                        updated_at: at(1),
                    })
                    .unwrap();
            }
        }

        let gone = assist.delete_older_than(MailAssistKind::Verdict, at(9)).unwrap()
            + assist.delete_older_than(MailAssistKind::Triage, at(9)).unwrap()
            + assist.delete_older_than(MailAssistKind::Summary, at(9)).unwrap()
            + assist.delete_oldest_over(MailAssistKind::Verdict, 0).unwrap();

        // Both summaries and the free mail's verdict and Proposal; the held mail keeps its verdict and Proposal.
        assert_eq!(gone, 4);
        assert!(assist.find("held", MailAssistKind::Verdict).unwrap().is_some());
        assert!(assist.find("held", MailAssistKind::Triage).unwrap().is_some());
        store.close("held", Some(InboxRowClosed::Skipped), at(10)).unwrap();
        assert_eq!(assist.delete_older_than(MailAssistKind::Verdict, at(11)).unwrap(), 1);
    }
}
