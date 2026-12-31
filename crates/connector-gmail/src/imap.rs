//! The user's Gmail over IMAP with an app password (ADR 0089), behind the same nine tools as the Gmail API. It uses
//! Gmail's own IMAP extensions: the search syntax, message ids and labels are the same ones. Reading opens a folder
//! read-only. Writing changes labels and two flags, creates the one label "Assistant", and moves a mail into Spam or
//! from Spam to the inbox.

use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine as _;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use regex::Regex;
use tokio::sync::Mutex;

use crate::config::ImapConfig;
use crate::gmail::{
    ASSISTANT_LABEL, InboxChange, Label, LabelChange, MAX_BODY_CHARS, MessageDetail, MessageSummary,
    PAGE_TOKEN, SearchPage, SpamChange, label_names_accepted, named_labels,
};
use crate::imap_connection::{Command, Connection, Flag, Value, announces};
use crate::message_text::take;
use crate::raw_message::RawMessage;
use crate::server::Mailbox;
use crate::{Failure, invalid};

/// Less than the 30 s the backend gives a call, so the caller gets the reason.
const CALL_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 25 });

/// The system labels list_labels names. They are only listed: a change goes through `modify_labels`.
const SYSTEM_LABELS: [&str; 6] = ["INBOX", "STARRED", "IMPORTANT", "UNREAD", "SENT", "DRAFT"];

/// Gmail's own labels on the wire. A user label that starts with a backslash is not listed, so it cannot pass for one.
const INBOX_LABEL: &str = r"\Inbox";
const IMPORTANT_LABEL: &str = r"\Important";
const DRAFT_LABELS: [&str; 2] = [r"\Draft", r"\Drafts"];
pub(crate) const INBOX_FOLDER: &str = "INBOX";

static MESSAGE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[0-9a-f]{1,16}$").expect("a valid pattern"));

/// A search in Spam or Trash, which All Mail does not hold. The whole value must be the word: `label:"Trash day"` is a
/// label of the user.
static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:^|[\s({])(?:in|is|label):(?:"(spam|trash)"|(spam|trash)(?:[\s)}]|$))"#)
        .expect("a valid pattern")
});

/// The folders that hold every mail, each mail in one of them.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    AllMail,
    Junk,
    Bin,
}

impl Place {
    /// How the server marks the folder, whatever its name in the user's language.
    fn mark(self) -> &'static str {
        match self {
            Self::AllMail => r"\All",
            Self::Junk => r"\Junk",
            Self::Bin => r"\Trash",
        }
    }
}

pub(crate) struct Folder {
    pub(crate) marks: Vec<String>,
    pub(crate) name: String,
}

impl Folder {
    pub(crate) fn has_mark(&self, mark: &str) -> bool {
        self.marks.iter().any(|own| own.eq_ignore_ascii_case(mark))
    }
}

pub(crate) struct Session {
    connection: Connection,
    pub(crate) folders: Vec<Folder>,
    /// The name of the open folder, and whether it is open for writing.
    open: Option<(String, bool)>,
}

/// One connection, kept between calls. Calls come one at a time.
pub struct ImapMailbox {
    config: ImapConfig,
    session: Mutex<Option<Session>>,
}

impl ImapMailbox {
    pub fn new(config: ImapConfig) -> Self {
        Self { config, session: Mutex::new(None) }
    }

    /// Whether Google takes the address and the password, and shows the whole mailbox.
    pub async fn check(&self) -> Result<(), Failure> {
        self.with_session(async |session| session.folder(Place::AllMail).map(drop)).await
    }

    /// Whether the server of a mail account takes the address and the password. It reads no mail.
    pub async fn log_in(&self) -> Result<(), Failure> {
        self.with_session(async |_| Ok(())).await
    }

    /// A session that failed is dropped: what the server still had to say would be read as the next answer.
    pub(crate) async fn with_session<T>(
        &self,
        work: impl AsyncFnOnce(&mut Session) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let mut kept = self.session.lock().await;
        let waiting = kept.take();
        let run = async {
            let alive = match waiting {
                Some(session) => session.still_there().await,
                None => None,
            };
            let mut session = match alive {
                Some(session) => session,
                None => Session::start(&self.config).await?,
            };
            let done = work(&mut session).await;
            let clean = matches!(done, Ok(_) | Err(Failure::InvalidArguments(_) | Failure::Gmail(_)));
            Ok::<_, Failure>((done, clean.then_some(session)))
        };
        let (done, session) =
            tokio::time::timeout(CALL_TIMEOUT, run).await.map_err(|_| Failure::TimedOut)??;
        *kept = session;
        done
    }
}

impl Session {
    async fn start(config: &ImapConfig) -> Result<Self, Failure> {
        let mut session =
            Self { connection: Connection::open(config).await?, folders: Vec::new(), open: None };
        session.list().await?;
        Ok(session)
    }

    /// Gmail ends a connection that did nothing for some minutes.
    async fn still_there(mut self) -> Option<Self> {
        let answer = tokio::time::timeout(Duration::from_secs(3), self.connection.send(&Command::Noop)).await;
        matches!(answer, Ok(Ok(_))).then_some(self)
    }

    pub(crate) async fn run(&mut self, command: Command<'_>) -> Result<Vec<Vec<Value>>, Failure> {
        let answer = self.connection.send(&command).await?;
        if answer.refused.is_some() { Err(Failure::Unusable) } else { Ok(answer.lines) }
    }

    pub(crate) async fn list(&mut self) -> Result<(), Failure> {
        self.list_by(Command::List).await?;
        // Servers that give the marks in every list, as Gmail does, are not asked a second time.
        let marks = [r"\All", r"\Archive", r"\Drafts", r"\Junk", r"\Sent"];
        if self.folders.iter().any(|folder| marks.iter().any(|mark| folder.has_mark(mark))) {
            return Ok(());
        }
        let capabilities = self.run(Command::Capability).await?;
        if announces(&capabilities, "SPECIAL-USE") && announces(&capabilities, "LIST-EXTENDED") {
            self.list_by(Command::ListWithMarks).await?;
        }
        Ok(())
    }

    async fn list_by(&mut self, command: Command<'_>) -> Result<(), Failure> {
        let lines = self.run(command).await?;
        self.folders = lines
            .iter()
            .filter(|line| line.first().and_then(Value::text) == Some("LIST"))
            .filter_map(|line| {
                let marks = line.get(1)?.list().iter().filter_map(Value::text).map(str::to_string).collect();
                Some(Folder { marks, name: line.get(3)?.text()?.to_string() })
            })
            .collect();
        Ok(())
    }

    fn folder(&self, place: Place) -> Result<String, Failure> {
        self.folders.iter().find(|folder| folder.has_mark(place.mark())).map(|folder| folder.name.clone()).ok_or_else(|| {
            invalid(match place {
                Place::AllMail => {
                    "Gmail hides All Mail from this app; turn on \"Show in IMAP\" for All Mail in Gmail's label settings"
                }
                _ => "Gmail hides Spam or Trash from this app; turn on \"Show in IMAP\" for it in Gmail's label settings",
            })
        })
    }

    async fn open(&mut self, place: Place, write: bool) -> Result<(), Failure> {
        let folder = self.folder(place)?;
        self.open_folder(&folder, write).await
    }

    pub(crate) async fn open_folder(&mut self, folder: &str, write: bool) -> Result<(), Failure> {
        let wanted = Some((folder.to_string(), write));
        if self.open != wanted {
            self.open = None;
            self.run(Command::Open { folder, write }).await?;
            self.open = wanted;
        }
        Ok(())
    }

    pub(crate) async fn uids(&mut self, command: Command<'_>) -> Result<Vec<u32>, Failure> {
        let lines = self.run(command).await?;
        let hits = lines.iter().filter(|line| line.first().and_then(Value::text) == Some("SEARCH"));
        Ok(hits.flat_map(|line| &line[1..]).filter_map(|uid| uid.text()?.parse().ok()).collect())
    }

    /// Opens the folder that holds the mail and gives its UID there. A mail in no folder is answered as the Gmail API
    /// answers one.
    async fn find(&mut self, id: &str, write: bool) -> Result<(Place, u32), Failure> {
        let id = u64::from_str_radix(id, 16).map_err(|_| Failure::Unusable)?;
        for place in [Place::AllMail, Place::Junk, Place::Bin] {
            if place != Place::AllMail && self.folder(place).is_err() {
                continue;
            }
            self.open(place, write).await?;
            if let Some(uid) = self.uids(Command::Find(id)).await?.first() {
                return Ok((place, *uid));
            }
        }
        Err(Failure::Gmail(404))
    }

    async fn labels_of(&mut self, uid: u32) -> Result<Vec<String>, Failure> {
        let lines = self.run(Command::Labels(uid)).await?;
        Ok(answered(&lines, uid, LABELS)?.labels())
    }

    async fn store_labels(&mut self, uid: u32, add: bool, labels: &[String]) -> Result<(), Failure> {
        if labels.is_empty() {
            return Ok(());
        }
        self.run(Command::StoreLabels { uid, add, labels }).await.map(drop)
    }

    /// The labels the user sees, by the name on the wire as their id.
    fn labels(&self) -> Vec<Label> {
        let system =
            SYSTEM_LABELS.map(|name| Label { id: name.into(), name: name.into(), kind: "system".into() });
        let user = self.folders.iter().filter(|folder| is_user_label(folder)).filter_map(|folder| {
            Some(Label { id: folder.name.clone(), name: decode_name(&folder.name)?, kind: "user".into() })
        });
        system.into_iter().chain(user).collect()
    }
}

fn is_user_label(folder: &Folder) -> bool {
    const OWN: [&str; 8] =
        [r"\All", r"\Drafts", r"\Flagged", r"\Important", r"\Junk", r"\Sent", r"\Trash", r"\Noselect"];
    let own = folder.marks.iter().any(|mark| OWN.iter().any(|own| own.eq_ignore_ascii_case(mark)));
    let system_name = ["[Gmail]", "[Google Mail]", "\\"].iter().any(|start| folder.name.starts_with(start))
        || folder.name.eq_ignore_ascii_case(INBOX_FOLDER);
    !own && !system_name
}

/// One mail of a FETCH answer: names and values in turn.
pub(crate) struct Fetched<'a>(pub(crate) &'a [Value]);

pub(crate) fn fetched(lines: &[Vec<Value>]) -> impl Iterator<Item = Fetched<'_>> {
    lines
        .iter()
        .filter(|line| line.get(1).and_then(Value::text) == Some("FETCH"))
        .filter_map(|line| Some(Fetched(line.get(2)?.list())))
}

const LABELS: &str = "X-GM-LABELS";
const BODY: &str = "BODY[";

/// The line about the mail that holds `item`. The server may also send a line of its own, such as one about a flag that
/// just changed.
fn answered<'a>(lines: &'a [Vec<Value>], uid: u32, item: &str) -> Result<Fetched<'a>, Failure> {
    let mut mails = fetched(lines);
    mails.find(|mail| mail.uid() == Some(uid) && mail.get(item).is_some()).ok_or(Failure::Gmail(404))
}

impl<'a> Fetched<'a> {
    pub(crate) fn get(&self, name: &str) -> Option<&'a Value> {
        self.0
            .as_chunks::<2>()
            .0
            .iter()
            .find(|pair| pair[0].text().is_some_and(|n| n.starts_with(name)))
            .map(|pair| &pair[1])
    }

    pub(crate) fn uid(&self) -> Option<u32> {
        self.get("UID")?.text()?.parse().ok()
    }

    /// A Gmail id, in the form the Gmail API gives it.
    fn id(&self, name: &str) -> Option<String> {
        Some(format!("{:x}", self.get(name)?.text()?.parse::<u64>().ok()?))
    }

    fn labels(&self) -> Vec<String> {
        let labels = self.get(LABELS).map(Value::list).unwrap_or_default();
        labels.iter().filter_map(Value::text).map(str::to_string).collect()
    }

    fn mail(&self) -> RawMessage {
        RawMessage::read(self.get(BODY).and_then(Value::bytes).unwrap_or_default())
    }
}

pub(crate) fn is_message_id(id: &str) -> bool {
    MESSAGE_ID.is_match(id)
}

fn checked<'a>(id: &'a str, argument: &str) -> Result<&'a str, Failure> {
    if is_message_id(id) { Ok(id) } else { Err(invalid(format!("{argument} is not a Gmail message id"))) }
}

/// The UID the page before ended with, from its page token. Without one, more than any UID.
pub(crate) fn page_before(page_token: Option<&str>) -> Result<u32, Failure> {
    match page_token.filter(|token| !token.is_empty()) {
        None => Ok(u32::MAX),
        Some(token) if PAGE_TOKEN.is_match(token) => {
            token.parse().map_err(|_| invalid("page_token is not a Gmail page token"))
        }
        Some(_) => Err(invalid("page_token is not a Gmail page token")),
    }
}

/// The page of `uids` before the UID `before`, newest first, and the token of the page after it.
pub(crate) fn page_of(mut uids: Vec<u32>, before: u32, max_results: u32) -> (Vec<u32>, Option<String>) {
    uids.retain(|uid| *uid < before);
    uids.sort_unstable_by(|a, b| b.cmp(a));
    let more = uids.len() > max_results as usize;
    uids.truncate(max_results as usize);
    let next_page_token = uids.last().filter(|_| more).map(u32::to_string);
    (uids, next_page_token)
}

fn has(labels: &[String], wanted: &[&str]) -> bool {
    labels.iter().any(|label| wanted.iter().any(|w| w.eq_ignore_ascii_case(label)))
}

impl Mailbox for ImapMailbox {
    /// Newest first, by when the mail came into the folder. The page token is the UID of the last mail of the page
    /// before, so mail that arrives in between moves nothing.
    async fn search_page(
        &self,
        query: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<SearchPage, Failure> {
        let before = page_before(page_token)?;
        let place = match ELSEWHERE.captures(query) {
            None => Place::AllMail,
            Some(named) if named[0].to_ascii_lowercase().contains("trash") => Place::Bin,
            Some(_) => Place::Junk,
        };
        let query: String = query.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        self.with_session(async |session| {
            session.open(place, false).await?;
            let found = session.uids(Command::Search(&query)).await?;
            let (uids, next_page_token) = page_of(found, before, max_results);
            if uids.is_empty() {
                return Ok(SearchPage { messages: Vec::new(), next_page_token });
            }
            let lines = session.run(Command::Summaries(&uids)).await?;
            let mut hits: Vec<(u32, MessageSummary)> = fetched(&lines)
                .filter_map(|hit| {
                    let mail = hit.mail();
                    let summary = MessageSummary {
                        id: hit.id("X-GM-MSGID")?,
                        thread_id: hit.id("X-GM-THRID")?,
                        from: mail.people("From"),
                        subject: mail.text("Subject"),
                        date: mail.text("Date"),
                        snippet: mail.snippet(),
                    };
                    Some((hit.uid()?, summary))
                })
                .collect();
            hits.sort_unstable_by_key(|(uid, _)| std::cmp::Reverse(*uid));
            Ok(SearchPage { messages: hits.into_iter().map(|(_, hit)| hit).collect(), next_page_token })
        })
        .await
    }

    async fn get(&self, id: &str) -> Result<MessageDetail, Failure> {
        checked(id, "id")?;
        self.with_session(async |session| {
            let (place, uid) = session.find(id, false).await?;
            let lines = session.run(Command::Message(uid)).await?;
            let found = answered(&lines, uid, BODY)?;
            let (mail, labels) = (found.mail(), found.labels());
            let body = mail.body();
            let kept = take(&body, MAX_BODY_CHARS);
            let in_inbox = place == Place::AllMail && has(&labels, &[INBOX_LABEL]);
            Ok(MessageDetail {
                id: id.to_string(),
                thread_id: found.id("X-GM-THRID").unwrap_or_default(),
                from: mail.people("From"),
                to: mail.people("To"),
                subject: mail.text("Subject"),
                date: mail.text("Date"),
                authentication_results: mail.raw_values("Authentication-Results"),
                unsubscribe_link: mail.unsubscribe_link(),
                truncated: kept.len() < body.len() || mail.misses_text(),
                body: kept.to_string(),
                in_inbox,
                archived: place == Place::AllMail && !in_inbox && !has(&labels, &DRAFT_LABELS),
                in_spam: place == Place::Junk,
            })
        })
        .await
    }

    async fn list_labels(&self) -> Result<Vec<Label>, Failure> {
        self.with_session(async |session| {
            session.list().await?;
            Ok(session.labels())
        })
        .await
    }

    /// Every check is made before the first change. IMAP has no single command for the whole change, so a failure can
    /// leave a part of it, and is never reported as a refusal.
    async fn modify_labels(
        &self,
        message_id: &str,
        add: &[String],
        remove: &[String],
    ) -> Result<LabelChange, Failure> {
        checked(message_id, "message_id")?;
        label_names_accepted(add, remove)?;
        self.with_session(async |session| {
            session.list().await?;
            let (adding, removing) = named_labels(session.labels(), add, remove)?;
            let (_, uid) = session.find(message_id, true).await?;
            for (labels, add) in [(&adding, true), (&removing, false)] {
                let on_the_wire: Vec<String> = labels
                    .iter()
                    .filter_map(|label| match (label.kind.as_str(), label.name.as_str()) {
                        ("user", _) => Some(label.id.clone()),
                        (_, "IMPORTANT") => Some(IMPORTANT_LABEL.to_string()),
                        _ => None,
                    })
                    .collect();
                session.store_labels(uid, add, &on_the_wire).await?;
                let system = |name: &str| labels.iter().any(|l| l.kind == "system" && l.name == name);
                if system("STARRED") {
                    session.run(Command::StoreFlag { uid, add, flag: Flag::Flagged }).await?;
                }
                if system("UNREAD") {
                    session.run(Command::StoreFlag { uid, add: !add, flag: Flag::Seen }).await?;
                }
            }
            let names = |labels: Vec<Label>| labels.into_iter().map(|l| l.name).collect();
            Ok(LabelChange { id: message_id.to_string(), added: names(adding), removed: names(removing) })
        })
        .await
    }

    /// As over the Gmail API: the label is looked up on every call and created when it is missing. A label the user
    /// hid from IMAP is not listed; the server then says that it exists, and it is applied.
    async fn label_assistant(&self, message_id: &str) -> Result<LabelChange, Failure> {
        checked(message_id, "message_id")?;
        self.with_session(async |session| {
            let (_, uid) = session.find(message_id, true).await?;
            session.list().await?;
            let existing = session
                .labels()
                .into_iter()
                .find(|label| label.kind == "user" && label.name.eq_ignore_ascii_case(ASSISTANT_LABEL));
            let label = match existing {
                Some(label) => label.id,
                None => {
                    let created = session.connection.send(&Command::CreateLabel(ASSISTANT_LABEL)).await?;
                    if created.refused.is_some_and(|why| !why.contains("ALREADYEXISTS")) {
                        return Err(Failure::Unusable);
                    }
                    ASSISTANT_LABEL.to_string()
                }
            };
            session.store_labels(uid, true, &[label]).await?;
            Ok(LabelChange {
                id: message_id.to_string(),
                added: vec![ASSISTANT_LABEL.to_string()],
                removed: Vec::new(),
            })
        })
        .await
    }

    async fn archive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        checked(message_id, "message_id")?;
        self.with_session(async |session| {
            let (_, uid) = session.find(message_id, true).await?;
            session.store_labels(uid, false, &[INBOX_LABEL.to_string()]).await?;
            Ok(InboxChange { id: message_id.to_string(), in_inbox: false })
        })
        .await
    }

    async fn unarchive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        checked(message_id, "message_id")?;
        self.with_session(async |session| {
            let (place, uid) = session.find(message_id, true).await?;
            if place != Place::AllMail || has(&session.labels_of(uid).await?, &DRAFT_LABELS) {
                return Err(invalid("the mail is in Trash, Spam or Drafts, not archived"));
            }
            session.store_labels(uid, true, &[INBOX_LABEL.to_string()]).await?;
            Ok(InboxChange { id: message_id.to_string(), in_inbox: true })
        })
        .await
    }

    /// Google counts a mail moved into the Spam folder as a report.
    async fn report_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        checked(message_id, "message_id")?;
        self.with_session(async |session| {
            let folder = session.folder(Place::Junk)?;
            let (place, uid) = session.find(message_id, true).await?;
            if place != Place::Junk {
                session.run(Command::MoveTo { uid, folder: &folder }).await?;
            }
            Ok(SpamChange { id: message_id.to_string(), in_spam: true })
        })
        .await
    }

    async fn unreport_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        checked(message_id, "message_id")?;
        self.with_session(async |session| {
            let (place, uid) = session.find(message_id, true).await?;
            if place != Place::Junk {
                return Err(invalid("the mail is not in Spam"));
            }
            session.run(Command::MoveTo { uid, folder: INBOX_FOLDER }).await?;
            Ok(SpamChange { id: message_id.to_string(), in_spam: false })
        })
        .await
    }
}

/// A folder name of the wire, in IMAP's modified UTF-7 (RFC 3501, 5.1.3). None when it is malformed.
fn decode_name(name: &str) -> Option<String> {
    let mut decoded = String::new();
    let mut rest = name;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        let end = at + rest[at..].find('-')?;
        let encoded = &rest[at + 1..end];
        if encoded.is_empty() {
            decoded.push('&');
        } else {
            let config = GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::RequireNone);
            let bytes = GeneralPurpose::new(&IMAP_MUTF7, config).decode(encoded).ok()?;
            let units: Vec<u16> =
                bytes.chunks(2).map(|pair| pair.iter().fold(0, |n, b| n << 8 | u16::from(*b))).collect();
            decoded.push_str(&String::from_utf16(&units).ok()?);
        }
        rest = &rest[end + 1..];
    }
    decoded.push_str(rest);
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_name_is_read_from_modified_utf_7() {
        assert_eq!(decode_name("Tom &- Co/Caf&AOk-").as_deref(), Some("Tom & Co/Café"));
        assert_eq!(decode_name("&2D3cSw-").as_deref(), Some("\u{1f44b}"));
        assert_eq!(decode_name("broken &AOk"), None);
    }

    #[test]
    fn only_a_search_that_asks_for_spam_or_trash_leaves_all_mail() {
        for query in ["in:spam", "x label:Spam", "(in:\"trash\" y)", "IS:Spam"] {
            assert!(ELSEWHERE.is_match(query), "{query}");
        }
        for query in [
            "-in:spam",
            "in:spammers",
            "spam",
            "subject:in:spam",
            "label:\"Spam filter\"",
            "label:trash-day",
            "label:spam/old",
        ] {
            assert!(!ELSEWHERE.is_match(query), "{query}");
        }
    }
}
