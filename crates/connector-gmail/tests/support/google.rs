//! A stand-in for the Gmail API and Google's token endpoint on wiremock. All mail is invented.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine as _;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Respond, ResponseTemplate};

pub const PLAIN_BODY: &str =
    "Hi Test Person, the invented invoice INV-0001 is due on Friday. Regards, Fake Sender";
pub const HTML_ONLY_TEXT: &str = "Your invented parcel PKG-42 is out for delivery.";

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, Vec<String>>,
    pub authorization: Option<String>,
    pub form: HashMap<String, String>,
    pub body: String,
}

#[derive(Clone)]
pub struct Mail {
    pub id: String,
    pub snippet: String,
    pub headers: Vec<(String, String)>,
    pub mime_type: String,
    pub parts: Value,
}

pub struct LabelDef {
    pub id: String,
    pub name: String,
    pub kind: String,
}

pub struct State {
    pub access_token: String,
    pub access_token_lifetime_seconds: u64,
    pub refresh_token: String,
    pub mails: Vec<Mail>,
    pub labels: Vec<LabelDef>,
    pub label_ids_of_mail: HashMap<String, BTreeSet<String>>,
    /// When set, a 200 answer carries this body instead of the generated one.
    pub listing_body: Option<String>,
    pub message_body: Option<String>,
    pub labels_body: Option<String>,
}

pub struct FakeGoogle {
    server: MockServer,
    state: Arc<Mutex<State>>,
}

pub fn encode_base64_url(bytes: &[u8], padded: bool) -> String {
    if padded { URL_SAFE.encode(bytes) } else { URL_SAFE_NO_PAD.encode(bytes) }
}

fn b64(text: &str) -> String {
    encode_base64_url(text.as_bytes(), true)
}

pub fn labels() -> Vec<LabelDef> {
    let system = ["INBOX", "STARRED", "IMPORTANT", "UNREAD", "TRASH", "SPAM", "SENT", "DRAFT"]
        .map(|name| LabelDef { id: name.into(), name: name.into(), kind: "system".into() });
    let user = [("Label_1", "Paid"), ("Label_2", "Waiting")].map(|(id, name)| LabelDef {
        id: id.into(),
        name: name.into(),
        kind: "user".into(),
    });
    system.into_iter().chain(user).collect()
}

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub fn text_mail(id: &str, body: &str) -> Mail {
    Mail {
        id: id.into(),
        snippet: "snippet".into(),
        headers: headers(&[
            ("From", "a@example.invalid"),
            ("Subject", "long"),
            ("Date", "Mon, 5 Oct 2026 09:00:00 +0000"),
        ]),
        mime_type: "multipart/alternative".into(),
        parts: json!([{ "mimeType": "text/plain", "body": { "data": b64(body) } }]),
    }
}

fn mails() -> Vec<Mail> {
    vec![
        Mail {
            id: "m-plain".into(),
            snippet: "the invented invoice INV-0001 is due".into(),
            headers: headers(&[
                ("From", "Fake Sender <fake.sender@example.invalid>"),
                ("To", "test.person@example.invalid"),
                ("Subject", "Invoice INV-0001"),
                ("Date", "Mon, 5 Oct 2026 09:00:00 +0000"),
                ("Authentication-Results", "mx.google.com; dmarc=pass header.from=example.invalid"),
                ("authentication-results", "evil.example; dmarc=fail"),
                (
                    "List-Unsubscribe",
                    "<mailto:off@example.invalid>, <https://example.invalid/unsubscribe?u=1>",
                ),
            ]),
            mime_type: "multipart/alternative".into(),
            parts: json!([
                { "mimeType": "text/plain", "body": { "data": b64(PLAIN_BODY) } },
                { "mimeType": "text/html", "body": { "data": b64("<p>HTML twin that must not win</p>") } },
            ]),
        },
        Mail {
            id: "m-html".into(),
            snippet: "Your invented parcel".into(),
            headers: headers(&[
                ("From", "Parcel Fake <parcels@example.invalid>"),
                ("To", "test.person@example.invalid"),
                ("Subject", "Parcel PKG-42"),
                ("Date", "Tue, 6 Oct 2026 10:30:00 +0000"),
            ]),
            mime_type: "multipart/alternative".into(),
            parts: json!([{ "mimeType": "text/html", "body": { "data": b64(
                "<html><style>p{color:red}</style><body><p>Your invented <b>parcel</b> PKG-42 is out for delivery.</p></body></html>"
            ) } }]),
        },
    ]
}

fn parse_form(raw: &str) -> HashMap<String, Vec<String>> {
    let mut form: HashMap<String, Vec<String>> = HashMap::new();
    for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
        form.entry(key.into_owned()).or_default().push(value.into_owned());
    }
    form
}

impl FakeGoogle {
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        let state = Arc::new(Mutex::new(State {
            access_token: "fake-access-token-1".into(),
            access_token_lifetime_seconds: 3600,
            refresh_token: "fake-refresh-token".into(),
            mails: mails(),
            labels: labels(),
            label_ids_of_mail: HashMap::from([
                ("m-plain".into(), BTreeSet::from(["INBOX".into(), "UNREAD".into()])),
                ("m-html".into(), BTreeSet::from(["INBOX".into()])),
            ]),
            listing_body: None,
            message_body: None,
            labels_body: None,
        }));
        Mock::given(any()).respond_with(Google(state.clone())).mount(&server).await;
        Self { server, state }
    }

    pub fn base_url(&self) -> String {
        self.server.uri()
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub async fn requests(&self) -> Vec<Request> {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|r| Request {
                method: r.method.to_string(),
                path: r.url.path().to_string(),
                query: parse_form(r.url.query().unwrap_or_default()),
                authorization: r
                    .headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string),
                form: parse_form(&String::from_utf8_lossy(&r.body))
                    .into_iter()
                    .map(|(k, mut v)| (k, v.remove(0)))
                    .collect(),
                body: String::from_utf8_lossy(&r.body).to_string(),
            })
            .collect()
    }

    pub async fn token_requests(&self) -> Vec<Request> {
        self.requests().await.into_iter().filter(|r| r.path == "/token").collect()
    }

    pub async fn gmail_requests(&self) -> Vec<Request> {
        self.requests().await.into_iter().filter(|r| r.path.starts_with("/gmail/")).collect()
    }

    pub async fn label_creations(&self) -> Vec<Request> {
        self.requests()
            .await
            .into_iter()
            .filter(|r| r.method == "POST" && r.path == "/gmail/v1/users/me/labels")
            .collect()
    }

    pub async fn modify_requests(&self) -> Vec<Request> {
        self.requests()
            .await
            .into_iter()
            .filter(|r| r.method == "POST" && r.path.ends_with("/modify"))
            .collect()
    }
}

struct Google(Arc<Mutex<State>>);

impl Respond for Google {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let mut state = self.0.lock().unwrap();
        let path = request.url.path();
        let query = parse_form(request.url.query().unwrap_or_default());
        let first = |key: &str| query.get(key).and_then(|v| v.first()).cloned();
        let body = String::from_utf8_lossy(&request.body).to_string();
        let authorization =
            request.headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default();
        let method = request.method.as_str();
        let (status, answer) = if path == "/token" {
            token_response(&state, &parse_form(&body))
        } else if authorization != format!("Bearer {}", state.access_token) {
            (401, json!({ "error": { "code": 401 } }).to_string())
        } else if method == "POST" && is_modify_path(path) {
            modify(&mut state, path, &body)
        } else if method == "POST" && path == "/gmail/v1/users/me/labels" {
            create_label(&mut state, &body)
        } else if method != "GET" {
            (405, "{}".into())
        } else if path == "/gmail/v1/users/me/labels" {
            let generated = json!({ "labels": state.labels.iter().map(|l| json!({ "id": l.id, "name": l.name, "type": l.kind })).collect::<Vec<_>>() });
            (200, state.labels_body.clone().unwrap_or_else(|| generated.to_string()))
        } else if path == "/gmail/v1/users/me/messages" {
            let max: usize = first("maxResults").and_then(|m| m.parse().ok()).unwrap_or(100);
            let start: usize = first("pageToken")
                .and_then(|t| t.strip_prefix("after-").and_then(|n| n.parse().ok()))
                .unwrap_or(0);
            let page: Vec<_> = state.mails.iter().skip(start).take(max).collect();
            let mut generated = json!({ "messages": page.iter().map(|m| json!({ "id": m.id, "threadId": format!("t-{}", m.id) })).collect::<Vec<_>>() });
            if start + page.len() < state.mails.len() {
                generated["nextPageToken"] = json!(format!("after-{}", start + page.len()));
            }
            (200, state.listing_body.clone().unwrap_or_else(|| generated.to_string()))
        } else if let Some(id) = path.strip_prefix("/gmail/v1/users/me/messages/") {
            match &state.message_body {
                Some(body) => (200, body.clone()),
                None => message(&state, id, first("format").as_deref()),
            }
        } else {
            (404, "{}".into())
        };
        ResponseTemplate::new(status)
            .insert_header("Content-Type", "application/json")
            .set_body_string(answer)
    }
}

fn is_modify_path(path: &str) -> bool {
    path.strip_prefix("/gmail/v1/users/me/messages/")
        .and_then(|rest| rest.strip_suffix("/modify"))
        .is_some_and(|id| {
            !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

fn token_response(state: &State, form: &HashMap<String, Vec<String>>) -> (u16, String) {
    let field = |key: &str| form.get(key).and_then(|v| v.first()).map(String::as_str);
    match field("grant_type") {
        Some("refresh_token") if field("refresh_token") == Some(state.refresh_token.as_str()) => (
            200,
            json!({ "access_token": state.access_token, "expires_in": state.access_token_lifetime_seconds, "token_type": "Bearer" }).to_string(),
        ),
        Some("refresh_token") => (400, json!({ "error": "invalid_grant" }).to_string()),
        Some("authorization_code") => (
            200,
            json!({ "access_token": state.access_token, "refresh_token": "granted-refresh-token", "expires_in": 3600 }).to_string(),
        ),
        _ => (400, json!({ "error": "unsupported_grant_type" }).to_string()),
    }
}

/// users.labels.create: a name that exists answers 409, as Gmail does.
fn create_label(state: &mut State, body: &str) -> (u16, String) {
    let body: Value = serde_json::from_str(body).unwrap();
    let name = body["name"].as_str().unwrap_or_default().to_string();
    if state.labels.iter().any(|l| l.name.eq_ignore_ascii_case(&name)) {
        return (409, json!({ "error": { "code": 409 } }).to_string());
    }
    let id = format!("Label_{}", state.labels.len() + 1);
    state.labels.push(LabelDef { id: id.clone(), name: name.clone(), kind: "user".into() });
    (200, json!({ "id": id, "name": name, "type": "user" }).to_string())
}

fn modify(state: &mut State, path: &str, body: &str) -> (u16, String) {
    let id = path.trim_start_matches("/gmail/v1/users/me/messages/").trim_end_matches("/modify").to_string();
    if !state.mails.iter().any(|m| m.id == id) {
        return (404, "{}".into());
    }
    let body: Value = serde_json::from_str(body).unwrap();
    let ids = |key: &str| -> Vec<String> {
        body[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    let (add, remove) = (ids("addLabelIds"), ids("removeLabelIds"));
    if add.iter().chain(&remove).any(|wanted| !state.labels.iter().any(|l| &l.id == wanted)) {
        return (400, json!({ "error": { "code": 400 } }).to_string());
    }
    let labels = state.label_ids_of_mail.entry(id.clone()).or_default();
    labels.extend(add);
    for gone in remove {
        labels.remove(&gone);
    }
    (200, json!({ "id": id, "threadId": format!("t-{id}"), "labelIds": labels }).to_string())
}

fn message(state: &State, id: &str, format: Option<&str>) -> (u16, String) {
    let Some(mail) = state.mails.iter().find(|m| m.id == id) else { return (404, "{}".into()) };
    let headers: Vec<Value> = mail
        .headers
        .iter()
        .filter(|(name, _)| format == Some("full") || ["From", "Subject", "Date"].contains(&name.as_str()))
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect();
    let payload = json!({ "mimeType": mail.mime_type, "headers": headers, "parts": mail.parts });
    let label_ids: Vec<String> = state.label_ids_of_mail.get(id).into_iter().flatten().cloned().collect();
    (
        200,
        json!({ "id": id, "threadId": format!("t-{id}"), "labelIds": label_ids, "snippet": mail.snippet, "payload": payload })
            .to_string(),
    )
}
