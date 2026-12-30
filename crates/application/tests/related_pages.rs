//! A mail and the Notebook (ADR 0072): with a mail open, the pages about its sender and its topic; from a person, a
//! Gmail search for their addresses; from a Thread page, a Gmail search for its title. A mail is matched to a person
//! by an address the user gave, never by the display name, and nothing of the mail is stored.

mod support;

use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use pa_application::port::inbound::{
    AddressChange, MailMessage, MailSender, Notebook, RelatedReason, Relations,
};
use pa_application::port::outbound::{FactStore, PageSources, RelationStore, SessionRepository, WrittenPage};
use pa_application::testing::{Fakes, InMemoryFolder, Logs};
use pa_domain::model::{
    Fact, FactId, Message, MessageId, Provenance, Relation, RelationId, Session, SessionId, Subject, Thread,
    ThreadId, UserMessage,
};
use pa_domain::notebook::PageKind;
use support::{App, settings};

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn app() -> App {
    App::on(Fakes::new().with_folder().with_gmail(), settings())
}

fn mail(from: &str, subject: &str, body: &str) -> MailMessage {
    MailMessage {
        id: "m1".into(),
        thread_id: "t-m1".into(),
        from: from.into(),
        to: "me@example.com".into(),
        subject: subject.into(),
        date: "Tue, 22 Sep 2026 09:00:00 +0200".into(),
        body: body.into(),
        authentication_results: vec!["mx.google.com; dkim=pass; spf=pass; dmarc=pass (p=NONE)".into()],
        unsubscribe_link: None,
        truncated: false,
        in_inbox: true,
        archived: false,
        in_spam: false,
    }
}

impl App {
    fn folder(&self) -> &InMemoryFolder {
        self.fakes.folder.as_ref().unwrap()
    }

    fn thread(&self, name: &str) -> Thread {
        let thread = Thread { id: ThreadId::mint(), name: name.into() };
        pa_application::port::outbound::ThreadStore::save(self.fakes.store.as_ref(), &thread).unwrap();
        thread
    }

    fn person(&self, name: &str) -> Relation {
        self.fakes.store.named(name).unwrap()
    }

    /// A Session with one Message from the user, which Facts are written from.
    fn source_session(&self) -> Session {
        let store = self.fakes.store.as_ref();
        let id = store.open(&Session::new(SessionId::mint(), at("2026-09-20T07:00:00Z"), None)).unwrap();
        let message = UserMessage::new(MessageId::mint(), at("2026-09-20T07:01:00Z"), "About things");
        store.append(&id, &[Message::User(message)]).unwrap();
        SessionRepository::find(store, &id).unwrap().unwrap()
    }

    fn fact(&self, statement: &str, subject: Subject, thread: Option<&Thread>, session: &Session) -> Fact {
        self.save(statement, subject, thread, session, None)
    }

    fn save(
        &self,
        statement: &str,
        subject: Subject,
        thread: Option<&Thread>,
        session: &Session,
        linked_to: Option<RelationId>,
    ) -> Fact {
        let fact = Fact {
            id: FactId::mint(),
            statement: statement.into(),
            subject,
            provenance: Provenance::Asserted,
            valid_from: at("2026-09-20T07:01:00Z"),
            valid_to: None,
            thread_id: thread.map(|t| t.id),
            message_id: session.messages[0].id(),
            embedding: None,
            part: None,
            linked_to,
        };
        FactStore::save(self.fakes.store.as_ref(), &fact).unwrap();
        fact
    }

    fn link(&self, from: &Relation, to: &Relation, session: &Session) {
        let statement = format!("{} is {}", from.name, to.name);
        self.save(&statement, Subject::Relation(from.id), None, session, Some(to.id));
    }

    async fn related(&self, mail: &MailMessage) -> Vec<(String, PageKind, RelatedReason)> {
        let related = self.notebook.related(mail).await.unwrap();
        related.pages.into_iter().map(|p| (p.title, p.kind, p.reason)).collect()
    }
}

#[tokio::test]
async fn a_mail_from_an_address_a_relation_holds_lists_the_page_of_that_person_first_also_for_a_linked_name()
{
    let app = app();
    let session = app.source_session();
    let (anna, anne) = (app.person("Anna"), app.person("Anne"));
    app.fact("Anna rows on Sundays.", Subject::Relation(anna.id), None, &session);
    app.link(&anna, &anne, &session);
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.notebook.update().await;
    app.relations.add_address(anne.id, "Anne@Example.com").await.unwrap();

    let related = app.notebook.related(&mail("Someone <anne@example.com>", "Utrecht", "")).await.unwrap();

    assert_eq!(related.sender.address.as_deref(), Some("anne@example.com"));
    assert_eq!(related.sender.relation, Some(anne));
    assert!(!related.sender.unconfirmed);
    let pages: Vec<_> = related.pages.into_iter().map(|p| (p.title, p.kind, p.reason)).collect();
    assert_eq!(
        pages,
        [
            ("Anna · Anne".to_string(), PageKind::Relation, RelatedReason::Sender),
            ("Moving".to_string(), PageKind::Thread, RelatedReason::Topic),
        ]
    );
}

#[tokio::test]
async fn a_thread_page_with_the_title_of_the_senders_page_is_listed_too() {
    let app = app();
    let session = app.source_session();
    let anna = app.person("Anna");
    app.fact("Anna rows on Sundays.", Subject::Relation(anna.id), None, &session);
    let trip = app.thread("Anna");
    app.fact("I visit Utrecht in May.", Subject::User, Some(&trip), &session);
    app.notebook.update().await;
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();

    let related = app.notebook.related(&mail("Anna <anna@example.com>", "Utrecht", "")).await.unwrap();

    let pages: Vec<_> = related.pages.into_iter().map(|p| (p.title, p.kind)).collect();
    assert_eq!(pages, [("Anna".to_string(), PageKind::Relation), ("Anna".to_string(), PageKind::Thread)]);
}

#[tokio::test]
async fn a_sender_dmarc_did_not_pass_for_matches_no_person_but_the_topic_pages_still_show() {
    let app = app();
    let session = app.source_session();
    let anna = app.person("Anna");
    app.fact("Anna rows on Sundays.", Subject::Relation(anna.id), None, &session);
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.notebook.update().await;
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();

    for auth in [vec!["mx.google.com; dmarc=fail (p=REJECT) header.from=example.com".to_string()], vec![]] {
        let forged =
            MailMessage { authentication_results: auth, ..mail("Anna <anna@example.com>", "Utrecht", "") };

        let related = app.notebook.related(&forged).await.unwrap();

        assert_eq!(
            related.sender,
            MailSender { address: None, relation: None, unconfirmed: true },
            "no person, no control to link one, and the client says why"
        );
        let pages: Vec<_> = related.pages.into_iter().map(|p| (p.title, p.reason)).collect();
        assert_eq!(pages, [("Moving".to_string(), RelatedReason::Topic)]);
    }
}

#[tokio::test]
async fn a_mail_whose_from_holds_no_address_is_not_called_unconfirmed() {
    let app = app();

    let related = app.notebook.related(&mail("Google", "Utrecht", "")).await.unwrap();

    assert_eq!(related.sender, MailSender { address: None, relation: None, unconfirmed: false });
}

#[tokio::test]
async fn the_same_display_name_with_another_address_matches_no_person() {
    let app = app();
    let session = app.source_session();
    let anna = app.person("Anna");
    app.fact("Anna rows on Sundays.", Subject::Relation(anna.id), None, &session);
    app.notebook.update().await;
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();

    let related = app.notebook.related(&mail("Anna <anna@attacker.test>", "Hello", "")).await.unwrap();

    assert_eq!(related.sender.address.as_deref(), Some("anna@attacker.test"));
    assert_eq!(related.sender.relation, None);
    assert!(related.pages.is_empty());
}

#[tokio::test]
async fn thread_pages_match_the_subject_and_the_body_by_keyword_when_the_embedding_server_does_not_answer() {
    let app = app();
    let session = app.source_session();
    let (moving, work) = (app.thread("Moving"), app.thread("Work"));
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.fact("I work at Acme.", Subject::User, Some(&work), &session);
    app.notebook.update().await;

    let pages =
        app.related(&mail("x@example.com", "Viewing", "The house in Utrecht is free on Monday.")).await;

    assert_eq!(pages, [("Moving".to_string(), PageKind::Thread, RelatedReason::Topic)]);
}

#[tokio::test]
async fn thread_pages_match_by_vector_search_too_and_the_chat_model_is_never_called() {
    let app = app();
    let session = app.source_session();
    let work = app.thread("Work");
    let fact = app.fact("I work at Acme.", Subject::User, Some(&work), &session);
    app.fakes.store.set_embedding(fact.id, &[1.0, 0.0]).unwrap();
    app.notebook.update().await;
    app.fakes.model.embed_with(|text| if text.contains("salary") { vec![1.0, 0.0] } else { vec![0.0, 1.0] });
    let page_writes = app.fakes.model.page_prompts.lock().unwrap().len();

    let pages = app.related(&mail("x@example.com", "Your salary", "")).await;

    assert_eq!(pages, [("Work".to_string(), PageKind::Thread, RelatedReason::Topic)]);
    assert_eq!(app.fakes.model.page_prompts.lock().unwrap().len(), page_writes);
    assert!(app.fakes.model.contexts.lock().unwrap().is_empty(), "no chat-model call");
}

#[tokio::test]
async fn at_most_five_pages_are_listed() {
    let app = app();
    let session = app.source_session();
    for n in 0..8 {
        let thread = app.thread(&format!("Utrecht {n}"));
        app.fact(&format!("Utrecht plan number {n}."), Subject::User, Some(&thread), &session);
    }
    app.notebook.update().await;

    assert_eq!(app.related(&mail("x@example.com", "Utrecht", "")).await.len(), 5);
}

#[tokio::test]
async fn an_erased_fact_no_longer_matches() {
    use pa_application::port::inbound::Erase;
    let app = app();
    let session = app.source_session();
    let moving = app.thread("Moving");
    let erased = app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.fact("I pack boxes.", Subject::User, Some(&moving), &session);
    app.notebook.update().await;
    assert_eq!(app.related(&mail("x@example.com", "Utrecht", "")).await.len(), 1);

    app.erase.erase(erased.id).await.unwrap();

    assert!(app.related(&mail("x@example.com", "Utrecht", "")).await.is_empty());
}

#[tokio::test]
async fn the_subject_and_the_body_of_the_mail_are_neither_stored_nor_logged() {
    let app = app();
    let session = app.source_session();
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.notebook.update().await;
    let store = app.fakes.store.as_ref();
    let before = (store.facts(), SessionRepository::all(store).unwrap(), PageSources::all(store).unwrap());
    let files = app.folder().paths();

    let (logs, _guard) = Logs::capture();
    app.related(&mail("Qx <secretsender@example.com>", "Utrecht zorblax", "Body glimmerwort")).await;

    let after = (store.facts(), SessionRepository::all(store).unwrap(), PageSources::all(store).unwrap());
    assert_eq!(after, before);
    assert_eq!(app.folder().paths(), files);
    assert!(store.addresses().unwrap().is_empty());
    for line in logs.lines() {
        for secret in ["zorblax", "glimmerwort", "secretsender", "Utrecht"] {
            assert!(!line.contains(secret), "{line}");
        }
    }
}

#[tokio::test]
async fn related_pages_answer_within_a_second_on_500_pages() {
    let app = app();
    let session = app.source_session();
    let store = app.fakes.store.as_ref();
    for n in 0..500 {
        let thread = app.thread(&format!("Topic {n}"));
        let fact =
            app.fact(&format!("Utrecht topic {n} holds a plan."), Subject::User, Some(&thread), &session);
        PageSources::save(
            store,
            &WrittenPage {
                path: format!("Threads/Topic {n}.md"),
                title: format!("Topic {n}"),
                content: format!("# Topic {n}\n"),
                source_hash: None,
                sources: vec![fact.id],
                from_sources_only: false,
                pending_edit: None,
            },
        )
        .unwrap();
    }

    let started = Instant::now();
    let pages = app.related(&mail("x@example.com", "Utrecht plan", "topic")).await;
    let took = started.elapsed();

    assert_eq!(pages.len(), 5);
    println!("related pages on 500 pages took {took:?}");
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[tokio::test]
async fn the_notebook_view_links_each_thread_page_to_a_mail_search_and_reading_it_asks_gmail_nothing() {
    let app = app();
    let session = app.source_session();
    let anna = app.person("Anna");
    app.fact("Anna rows on Sundays.", Subject::Relation(anna.id), None, &session);
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    app.notebook.update().await;
    let gmail = app.fakes.gmail.clone().unwrap();
    let file = app.folder().get("Threads/Moving.md").unwrap();
    let pages = PageSources::all(app.fakes.store.as_ref()).unwrap();

    let view = app.notebook.read().await.unwrap();

    let searches: Vec<_> = view
        .pages
        .iter()
        .filter_map(|page| Some((page.title.as_str(), page.mail_query.as_deref()?)))
        .collect();
    assert_eq!(searches, [("Moving", "\"Moving\"")]);
    assert_eq!(view.markdown, "# Notebook\n");
    assert!(!view.whole().contains("#/mail"), "no page text holds an address of the client");
    assert!(gmail.calls().is_empty(), "opening the Notebook view sends nothing to Gmail");
    assert_eq!(app.folder().get("Threads/Moving.md").unwrap(), file, "the page file is not changed");
    assert_eq!(PageSources::all(app.fakes.store.as_ref()).unwrap(), pages);
}

#[tokio::test]
async fn without_gmail_no_thread_page_has_the_link_and_no_person_a_mail_search() {
    let app = App::on(Fakes::new().with_folder(), settings());
    let session = app.source_session();
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    let anna = app.person("Anna");
    app.notebook.update().await;
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();

    assert!(app.notebook.read().await.unwrap().pages.iter().all(|page| page.mail_query.is_none()));
    let listed = app.relations.list().await.unwrap();
    assert_eq!(listed[0].addresses, ["anna@example.com"]);
    assert_eq!(listed[0].mail_query, None);
}

#[tokio::test]
async fn a_person_is_searched_by_their_addresses_and_those_of_the_names_linked_to_them() {
    let app = app();
    let session = app.source_session();
    let (anna, anne) = (app.person("Anna"), app.person("Anne"));
    app.person("Bob");
    app.link(&anna, &anne, &session);
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();
    app.relations.add_address(anne.id, "a.smit@work.nl").await.unwrap();

    let listed = app.relations.list().await.unwrap();

    let query = |name: &str| listed.iter().find(|l| l.relation.name == name).unwrap().mail_query.clone();
    assert_eq!(
        query("Anna").as_deref(),
        Some("from:a.smit@work.nl OR to:a.smit@work.nl OR from:anna@example.com OR to:anna@example.com")
    );
    assert_eq!(query("Anne"), query("Anna"));
    assert_eq!(query("Bob"), None, "no address, no search");
}

#[tokio::test]
async fn an_address_is_checked_lower_cased_refused_for_another_person_and_removed() {
    let app = app();
    let (anna, bob) = (app.person("Anna"), app.person("Bob"));

    let added = app.relations.add_address(anna.id, " Anna@Example.com ").await.unwrap();
    let AddressChange::Changed(listing) = added else { panic!("added: {added:?}") };
    assert_eq!(listing.addresses, ["anna@example.com"]);
    assert_eq!(
        app.relations.add_address(bob.id, "anna@EXAMPLE.com").await.unwrap(),
        AddressChange::Taken(anna.clone())
    );
    assert_eq!(
        app.relations.add_address(bob.id, "anna OR from:x@y.nl").await.unwrap(),
        AddressChange::Invalid
    );
    assert_eq!(
        app.relations.add_address(pa_domain::model::RelationId::mint(), "x@y.nl").await.unwrap(),
        AddressChange::Unknown
    );
    assert_eq!(
        app.relations.remove_address(bob.id, "anna@example.com").await.unwrap(),
        AddressChange::NotHeld
    );

    let removed = app.relations.remove_address(anna.id, "ANNA@example.com").await.unwrap();

    let AddressChange::Changed(listing) = removed else { panic!("removed: {removed:?}") };
    assert!(listing.addresses.is_empty());
}

#[tokio::test]
async fn an_address_never_reaches_a_prompt_recall_or_a_notebook_file() {
    let app = app();
    app.fakes.model.extraction(Ok(support::extraction(
        "Family",
        vec![ExtractedAbout::about("Anna", support::says(0, "Anna rows on Sundays."))],
    )));
    app.send(None, "Anna rows on Sundays").await;
    let anna = app.fakes.store.named("Anna").unwrap();
    app.relations.add_address(anna.id, "zz.anna.addr@example.com").await.unwrap();

    app.send(None, "What does Anna do on Sundays?").await;
    app.notebook.update().await;

    let prompts: Vec<String> = app
        .fakes
        .model
        .contexts
        .lock()
        .unwrap()
        .iter()
        .flat_map(|c| {
            std::iter::once(c.system.clone()).chain(c.messages.iter().map(|m| m.text().to_string()))
        })
        .chain(
            app.fakes
                .model
                .page_prompts
                .lock()
                .unwrap()
                .iter()
                .map(|p| format!("{}{}", p.instruction, p.input)),
        )
        .collect();
    assert!(!prompts.is_empty());
    assert!(prompts.iter().all(|p| !p.contains("zz.anna.addr")));
    assert!(app.recalled_statements().contains(&"Anna rows on Sundays.".to_string()), "Recall ran over Anna");
    assert!(app.folder().paths().iter().any(|p| p.starts_with("Relations/")));
    for path in app.folder().paths() {
        assert!(!app.folder().get(&path).unwrap().contains("zz.anna.addr"), "{path}");
    }
}

struct ExtractedAbout;

impl ExtractedAbout {
    fn about(
        name: &str,
        statement: pa_domain::extraction::ExtractedStatement,
    ) -> pa_domain::extraction::ExtractedStatement {
        pa_domain::extraction::ExtractedStatement { about: name.into(), ..statement }
    }
}

impl App {
    fn recalled_statements(&self) -> Vec<String> {
        let facts = self.fakes.store.facts();
        SessionRepository::all(self.fakes.store.as_ref())
            .unwrap()
            .iter()
            .flat_map(|s| s.messages.clone())
            .filter_map(|m| match m {
                Message::Assistant(reply) => Some(reply.recalled),
                _ => None,
            })
            .flatten()
            .filter_map(|id| facts.iter().find(|f| f.id == id).map(|f| f.statement.clone()))
            .collect()
    }
}

/// A mail account that is not Gmail is searched for the same terms, so the links are there without Gmail too.
#[tokio::test]
async fn with_another_mail_account_and_no_gmail_a_thread_page_and_a_person_have_their_mail_search() {
    let work = pa_application::testing::StubConnector::with_tools("mail-work", Vec::new());
    let app = App::on(Fakes::new().with_folder().with_connector(work), settings());
    let session = app.source_session();
    let moving = app.thread("Moving");
    app.fact("I move to Utrecht in May.", Subject::User, Some(&moving), &session);
    let anna = app.person("Anna");
    app.notebook.update().await;
    app.relations.add_address(anna.id, "anna@example.com").await.unwrap();

    let pages = app.notebook.read().await.unwrap().pages;
    assert_eq!(pages.iter().find_map(|page| page.mail_query.as_deref()), Some("\"Moving\""));
    let listed = app.relations.list().await.unwrap();
    assert_eq!(listed[0].mail_query.as_deref(), Some("from:anna@example.com OR to:anna@example.com"));
}
