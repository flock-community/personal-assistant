use std::sync::Arc;

use chrono::NaiveDate;
use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, TOKEN_KEY, TaskExtension};
use pa_application::testing::InMemoryStore;
use pa_domain::tasks::{NewTask, TaskChange, Was};
use pa_extension_jira::{JiraConfig, JiraExtension};
use serde_json::{Value, json};
use wiremock::matchers::{basic_auth, body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EMAIL: &str = "me@acme.example";
const TOKEN: &str = "test-token";
const SEARCH: &str = "/rest/api/3/search/jql";
const ISSUE: &str = "/rest/api/3/issue/1";
const TRANSITIONS: &str = "/rest/api/3/issue/1/transitions";
const CREATE: &str = "/rest/api/3/issue";
const TYPES: &str = "/rest/api/3/issue/createmeta/10/issuetypes";

struct Jira {
    server: MockServer,
    extension: JiraExtension,
}

impl Jira {
    /// Signed in as the account "me".
    async fn new() -> Self {
        let jira = Self::signed_out().await;
        jira.answer("GET", "/rest/api/3/myself", 200, json!({ "accountId": "me" })).await;
        jira
    }

    async fn signed_out() -> Self {
        let server = MockServer::start().await;
        let store = Arc::new(InMemoryStore::default());
        store.set("jira", TOKEN_KEY, TOKEN).unwrap();
        let config = JiraConfig { url: server.uri(), email: EMAIL.into() };
        let storage = ExtensionStorage::new(store.clone(), "jira");
        let extension = JiraExtension::new(&config, storage, store).unwrap();
        Self { server, extension }
    }

    async fn answer(&self, verb: &str, at: &str, status: u16, body: Value) {
        self.mount(verb, at, ResponseTemplate::new(status).set_body_json(body), None).await;
    }

    async fn once(&self, verb: &str, at: &str, status: u16, body: Value) {
        self.mount(verb, at, ResponseTemplate::new(status).set_body_json(body), Some(1)).await;
    }

    async fn mount(&self, verb: &str, at: &str, response: ResponseTemplate, times: Option<u64>) {
        let mock =
            Mock::given(method(verb)).and(path(at)).and(basic_auth(EMAIL, TOKEN)).respond_with(response);
        let mock = if let Some(times) = times { mock.up_to_n_times(times) } else { mock };
        mock.mount(&self.server).await;
    }

    /// The bodies sent to the address, in order.
    async fn sent(&self, verb: &str, at: &str) -> Vec<Value> {
        let requests = self.server.received_requests().await.unwrap();
        requests
            .iter()
            .filter(|r| r.method.as_str() == verb && r.url.path() == at)
            .map(|r| r.body_json().unwrap())
            .collect()
    }
}

fn issue(id: &str, category: &str) -> Value {
    json!({ "id": id, "key": format!("ABC-{id}"), "fields": {
        "summary": "Fix the login ",
        "description": doc(json!([paragraph("First"), paragraph("Second")])),
        "status": { "name": "Any", "statusCategory": { "key": category } },
        "issuetype": { "subtask": false },
        "project": { "id": "10", "key": "ABC", "name": "Apollo" },
        "parent": { "id": "7" },
        "duedate": "2026-12-30",
        "assignee": { "accountId": "me" }
    }})
}

fn doc(content: Value) -> Value {
    json!({ "type": "doc", "version": 1, "content": content })
}

fn paragraph(text: &str) -> Value {
    json!({ "type": "paragraph", "attrs": { "localId": "x" }, "content": [{ "type": "text", "text": text }] })
}

fn was<T: Default>(now: T) -> Option<Was<T>> {
    Some(Was { was: T::default(), now })
}

fn new_task(parent: Option<&str>) -> NewTask {
    NewTask {
        project_id: "10".into(),
        parent: parent.map(Into::into),
        title: "Fix the\nlogin".into(),
        description: String::new(),
        due: None,
    }
}

async fn issue_types(jira: &Jira) {
    let types = json!({ "issueTypes": [
        { "id": "1", "name": "Epic", "subtask": false, "hierarchyLevel": 1 },
        { "id": "2", "name": "Bug", "subtask": false, "hierarchyLevel": 0 },
        { "id": "3", "name": "Task", "subtask": false, "hierarchyLevel": 0 },
        { "id": "4", "name": "Sub-task", "subtask": true, "hierarchyLevel": -1 }
    ]});
    jira.answer("GET", TYPES, 200, types).await;
}

#[tokio::test]
async fn a_read_takes_every_page_and_an_epic_is_not_a_parent_while_the_parent_of_a_subtask_is() {
    let jira = Jira::new().await;
    Mock::given(path(SEARCH))
        .and(body_partial_json(json!({ "nextPageToken": "two" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "issues": [
            { "id": "2", "key": "ABC-2", "fields": {
                "summary": "Test", "status": { "statusCategory": { "key": "new" } },
                "issuetype": { "subtask": true }, "parent": { "id": "1" },
                "project": { "id": "10", "key": "ABC", "name": "Apollo" }
            }}
        ]})))
        .with_priority(1)
        .mount(&jira.server)
        .await;
    jira.answer("POST", SEARCH, 200, json!({ "issues": [issue("1", "new")], "nextPageToken": "two" })).await;

    let changes = jira.extension.changes(Some("all")).await.unwrap();

    assert!(changes.everything);
    assert_eq!(changes.projects.len(), 1);
    assert_eq!((changes.projects[0].id.as_str(), changes.projects[0].name.as_str()), ("10", "Apollo (ABC)"));
    let [login, test] = &changes.tasks[..] else { panic!("{:?}", changes.tasks) };
    assert_eq!((login.id.as_str(), login.title.as_str()), ("1", "ABC-1 Fix the login"));
    assert_eq!(login.description, "First\n\nSecond");
    assert_eq!(login.due, NaiveDate::from_ymd_opt(2026, 12, 30));
    assert_eq!((login.parent.as_deref(), test.parent.as_deref()), (None, Some("1")));
    assert_eq!(
        jira.sent("POST", SEARCH).await[0]["jql"],
        "assignee = currentUser() AND statusCategory != Done ORDER BY created ASC"
    );
}

#[tokio::test]
async fn a_read_that_is_not_complete_is_an_error() {
    let endless = json!({ "issues": [], "nextPageToken": "again", "isLast": false });
    for page in [endless, json!({ "issues": [], "isLast": false }), json!({}), json!({ "issues": [{}] })] {
        let jira = Jira::new().await;
        jira.answer("POST", SEARCH, 200, page.clone()).await;

        assert!(jira.extension.changes(None).await.is_err(), "{page}");
    }
}

#[tokio::test]
async fn an_answer_as_if_nobody_is_signed_in_is_a_refused_token_and_not_a_task_that_is_gone() {
    let jira = Jira::signed_out().await;
    jira.answer("GET", "/rest/api/3/myself", 401, json!({})).await;
    jira.answer("POST", SEARCH, 200, json!({ "issues": [], "isLast": true })).await;

    assert!(jira.extension.changes(None).await.unwrap_err().is_credentials_refused());
    assert!(jira.extension.task("1").await.unwrap_err().is_credentials_refused());
}

#[tokio::test]
async fn an_issue_that_is_deleted_or_went_to_someone_else_is_gone() {
    let jira = Jira::new().await;
    let mut other = issue("1", "new");
    other["fields"]["assignee"] = json!({ "accountId": "other" });
    jira.answer("GET", ISSUE, 200, other).await;

    assert_eq!(jira.extension.task("1").await.unwrap(), None);
    assert_eq!(jira.extension.task("2").await.unwrap(), None);
}

#[tokio::test]
async fn each_refusal_has_its_kind_and_no_error_carries_the_token_the_email_or_a_body() {
    let retry = ResponseTemplate::new(503).insert_header("retry-after", "5");
    for (template, on_search, on_issue) in [
        (ResponseTemplate::new(401), "credentials refused", "credentials refused"),
        (ResponseTemplate::new(403), "credentials refused", "status 403"),
        (ResponseTemplate::new(429), "asked to slow down", "asked to slow down"),
        (retry, "asked to slow down", "asked to slow down"),
        (ResponseTemplate::new(500), "status 500", "status 500"),
    ] {
        let jira = Jira::new().await;
        let template = template.set_body_string(format!("{TOKEN} {EMAIL}"));
        jira.mount("POST", SEARCH, template.clone(), None).await;
        jira.mount("GET", ISSUE, template, None).await;

        assert_eq!(jira.extension.changes(None).await.unwrap_err().0, on_search);
        assert_eq!(jira.extension.task("1").await.unwrap_err().0, on_issue);
    }
}

#[tokio::test]
async fn an_id_that_is_not_a_number_and_an_address_that_is_not_https_are_refused() {
    let jira = Jira::new().await;
    for id in ["", "1/../2", "ABC-1", "1?x"] {
        assert_eq!(jira.extension.task(id).await.unwrap_err().0, "not an id");
    }
    assert!(jira.server.received_requests().await.unwrap().is_empty());
    let store = Arc::new(InMemoryStore::default());
    for url in ["http://jira.example", "jira.example", "http://127.0.0.1.example"] {
        let config = JiraConfig { url: url.into(), email: EMAIL.into() };
        assert!(
            JiraExtension::new(&config, ExtensionStorage::new(store.clone(), "jira"), store.clone()).is_err()
        );
    }
}

#[tokio::test]
async fn completing_takes_the_transition_to_done_and_refuses_any_other_end() {
    let to = |id: &str, name: &str, category: &str| json!({ "id": id, "to": { "name": name, "statusCategory": { "key": category } } });
    let busy = to("1", "In progress", "indeterminate");
    let wont = to("2", "Won't do", "done");
    for (done, offered, chosen) in [
        (true, json!([busy, wont, to("3", "closed", "done"), to("4", "Done", "done")]), Some("4")),
        (true, json!([busy, wont, to("3", "closed", "done")]), Some("3")),
        (true, json!([busy, wont]), None),
        (true, json!([busy, to("5", "Shipped", "done")]), None),
        (true, json!([busy]), None),
        (false, json!([wont, busy, to("6", "To do", "new")]), Some("6")),
        (false, json!([wont, busy]), Some("1")),
    ] {
        let jira = Jira::new().await;
        let (before, after) = if done { ("new", "done") } else { ("done", "new") };
        jira.once("GET", ISSUE, 200, issue("1", before)).await;
        jira.answer("GET", ISSUE, 200, issue("1", after)).await;
        jira.answer("GET", TRANSITIONS, 200, json!({ "transitions": offered })).await;
        jira.mount("POST", TRANSITIONS, ResponseTemplate::new(204), None).await;

        let answer = jira.extension.complete("1", done, "key").await;

        let sent = jira.sent("POST", TRANSITIONS).await;
        match chosen {
            Some(id) => {
                assert_eq!(answer.unwrap().unwrap().task.done, done);
                assert_eq!(sent, [json!({ "transition": { "id": id } })]);
                // Sent again after a lost answer.
                jira.extension.complete("1", done, "key").await.unwrap();
                assert_eq!(jira.sent("POST", TRANSITIONS).await.len(), 1);
            }
            None => assert!(answer.is_err() && sent.is_empty(), "{offered}"),
        }
    }
}

#[tokio::test]
async fn a_read_leaves_out_an_issue_just_written_because_the_search_can_still_have_the_old_one() {
    let jira = Jira::new().await;
    jira.answer("POST", SEARCH, 200, json!({ "issues": [issue("1", "new"), issue("2", "new")] })).await;
    jira.answer("GET", ISSUE, 200, issue("1", "new")).await;
    let done = json!({ "id": "4", "to": { "name": "Done", "statusCategory": { "key": "done" } } });
    jira.answer("GET", TRANSITIONS, 200, json!({ "transitions": [done] })).await;
    jira.mount("POST", TRANSITIONS, ResponseTemplate::new(204), None).await;
    jira.mount("PUT", ISSUE, ResponseTemplate::new(204), None).await;
    let config = JiraConfig { url: jira.server.uri(), email: EMAIL.into() };
    for completes in [true, false] {
        let store = Arc::new(InMemoryStore::default());
        store.set("jira", TOKEN_KEY, TOKEN).unwrap();
        let storage = ExtensionStorage::new(store.clone(), "jira");
        let extension = JiraExtension::new(&config, storage, store).unwrap();
        assert_eq!(extension.changes(None).await.unwrap().tasks.len(), 2);

        if completes {
            extension.complete("1", true, "key").await.unwrap();
        } else {
            let change = TaskChange { title: was("New".into()), description: None, due: None };
            extension.change("1", &change, "key").await.unwrap();
        }

        let changes = extension.changes(None).await.unwrap();
        assert_eq!(changes.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["2"]);
        assert_eq!(changes.projects.len(), 1);
    }
}

#[tokio::test]
async fn a_change_writes_only_what_differs_and_the_title_without_the_key() {
    let jira = Jira::new().await;
    jira.answer("GET", ISSUE, 200, issue("1", "new")).await;
    jira.mount("PUT", ISSUE, ResponseTemplate::new(204), None).await;
    let same = TaskChange {
        title: was("ABC-1 Fix the login".into()),
        description: was("First\n\nSecond".into()),
        due: was(NaiveDate::from_ymd_opt(2026, 12, 30)),
    };
    jira.extension.change("1", &same, "key").await.unwrap().unwrap();
    assert!(jira.sent("PUT", ISSUE).await.is_empty());

    let change = TaskChange {
        title: was("ABC-1 Fix\nit".into()),
        description: was("One\ntwo\n\n\nthree".into()),
        due: was(None),
    };
    jira.extension.change("1", &change, "key").await.unwrap().unwrap();

    let text = |text: &str| json!({ "type": "text", "text": text });
    let description = doc(json!([
        { "type": "paragraph", "content": [text("One"), { "type": "hardBreak" }, text("two")] },
        { "type": "paragraph", "content": [text("three")] }
    ]));
    assert_eq!(
        jira.sent("PUT", ISSUE).await,
        [json!({ "fields": { "summary": "Fix it", "description": description, "duedate": null } })]
    );
}

#[tokio::test]
async fn a_description_with_anything_but_plain_text_is_kept_and_the_other_fields_are_written() {
    let bold = json!({ "type": "text", "text": "x", "marks": [{ "type": "strong" }] });
    let item = json!({ "type": "listItem", "content": [paragraph("x")] });
    for (content, plain) in [
        (json!([]), true),
        (json!([{ "type": "paragraph" }, paragraph("x")]), true),
        (json!([{ "type": "paragraph", "content": [bold] }]), false),
        (json!([{ "type": "bulletList", "content": [item] }]), false),
        (json!([{ "type": "mediaSingle", "content": [{ "type": "media", "attrs": { "id": "m" } }] }]), false),
    ] {
        let jira = Jira::new().await;
        let mut current = issue("1", "new");
        current["fields"]["description"] = doc(content.clone());
        jira.answer("GET", ISSUE, 200, current).await;
        jira.mount("PUT", ISSUE, ResponseTemplate::new(204), None).await;
        let change = TaskChange { title: was("New".into()), description: was("Mine".into()), due: None };

        let answer = jira.extension.change("1", &change, "key").await;

        assert_eq!(answer.is_ok(), plain, "{content}");
        let sent = &jira.sent("PUT", ISSUE).await[0]["fields"];
        assert_eq!((&sent["summary"], sent.get("description").is_some()), (&json!("New"), plain));
    }
}

#[tokio::test]
async fn a_create_is_a_task_assigned_to_the_user_and_the_same_key_again_makes_no_second_one() {
    let jira = Jira::new().await;
    issue_types(&jira).await;
    jira.answer("POST", CREATE, 201, json!({ "id": "1", "key": "ABC-1" })).await;
    jira.answer("GET", ISSUE, 200, issue("1", "new")).await;

    for _ in 0..2 {
        assert_eq!(jira.extension.create(&new_task(None), "key").await.unwrap().unwrap().id, "1");
    }
    jira.extension.create(&new_task(Some("1")), "another").await.unwrap();

    let fields = json!({
        "project": { "id": "10" }, "issuetype": { "id": "3" }, "assignee": { "id": "me" }, "summary": "Fix the login"
    });
    let mut below = fields.clone();
    below["issuetype"]["id"] = "4".into();
    below["parent"] = json!({ "id": "1" });
    assert_eq!(jira.sent("POST", CREATE).await, [json!({ "fields": fields }), json!({ "fields": below })]);
}

#[tokio::test]
async fn a_create_whose_answer_is_lost_is_not_sent_again_and_one_that_was_refused_is() {
    for (status, sends) in [(500, 1), (408, 1), (400, 2), (429, 2)] {
        let jira = Jira::new().await;
        issue_types(&jira).await;
        jira.once("POST", CREATE, status, json!({})).await;
        jira.answer("POST", CREATE, 201, json!({ "id": "1" })).await;
        jira.answer("GET", ISSUE, 200, issue("1", "new")).await;

        assert!(jira.extension.create(&new_task(None), "key").await.is_err());
        let again = jira.extension.create(&new_task(None), "key").await;

        assert_eq!(again.is_ok(), sends == 2, "{status}");
        assert_eq!(jira.sent("POST", CREATE).await.len(), sends, "{status}");
    }
}

#[tokio::test]
async fn a_create_in_a_project_or_under_a_parent_that_is_gone_is_none_and_a_delete_sends_nothing() {
    let jira = Jira::new().await;
    assert_eq!(jira.extension.create(&new_task(None), "a").await.unwrap(), None);
    assert_eq!(jira.extension.create(&new_task(Some("7")), "b").await.unwrap(), None);
    assert!(jira.sent("POST", CREATE).await.is_empty());

    let before = jira.server.received_requests().await.unwrap().len();
    assert!(jira.extension.delete("1", "key").await.is_err());
    assert_eq!(jira.server.received_requests().await.unwrap().len(), before);
}
