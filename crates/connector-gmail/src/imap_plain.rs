//! A mail account at any IMAP server, behind the tools that search and read, archive and report spam. The server has none of
//! Gmail's extensions, so the ids are made here: `mail-<name>_<seconds>-<hash>`, from the time the server received the
//! mail and from headers that hold something only that server wrote. An id is found again by reading the mails of those
//! days, so it needs no table, and it stays the same after a move or a restart. Reading opens a folder read-only.
//! A search without `in:` skips a folder the account does not have; one with `in:` for such a folder is refused.
//! Writing moves one mail between the inbox, the archive and Spam. It creates no folder, and it copies or deletes no mail.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::config::MailAccountConfig;
use crate::gmail::{InboxChange, MAX_BODY_CHARS, MessageDetail, MessageSummary, SearchPage, SpamChange};
use crate::imap::{Fetched, Folder, INBOX_FOLDER, ImapMailbox, Session, fetched, page_before, page_of};
use crate::imap_connection::{Command, IDENTITY_HEADERS, Key, announces, seconds};
use crate::imap_query;
use crate::message_text::take;
use crate::raw_message::RawMessage;
use crate::server::Mailbox;
use crate::{Failure, invalid};

/// The backend's adapter (`crates/adapters/src/outbound/connector/mail_imap.rs`) matches on these texts. Each reason for
/// not moving a mail is given before a command that changes something is sent.
const SEARCH_REFUSED: &str = "This mail account can be searched with words, \"a phrase\", from:, to:, subject:, \
is:unread, is:read, newer_than:7d, older_than:7d, OR, and in: with inbox, sent, archive, spam or trash. Without in:, it \
looks in the inbox, the archive and the sent mail.";
const SEARCH_TOO_SLOW: &str =
    "The search took too long. Make it smaller, for example with from:, subject: or newer_than:7d.";
pub(crate) const NOT_FOUND: &str = "That mail is not in this mail account any more.";
pub(crate) const NOT_OF_THIS_ACCOUNT: &str = "id is not a mail of this account";
const NO_FOLDER: &str = "the mail account has no folder for that";
const NO_MOVE: &str = "the mail account cannot move a mail";
const ELSEWHERE: &str = "the mail is in a folder it is not moved from";
const NOT_IN_SPAM: &str = "the mail is not in Spam";

pub(crate) const DAY: i64 = 24 * 60 * 60;
/// How many mails one command names, so its line stays short enough for every server.
const AT_ONCE: usize = 500;
/// The most mails of the days around an id that are read in one folder.
/// shortcut: a mail past them is not found, as after an import of a whole mailbox in one day. Upgrade by asking for its
/// Message-ID as well.
const MAX_SCANNED: usize = 5_000;

/// The part of an id after the name of the account.
static REST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^([0-9a-f]{1,9})-([0-9a-f]{32})$").expect("a valid pattern"));

/// A folder a mail can be in, in the order they are read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    Inbox,
    Archive,
    Junk,
    Sent,
    Drafts,
    Bin,
    All,
}

impl Place {
    /// Why a search in this folder is refused when the account does not have it.
    fn missing(self) -> &'static str {
        match self {
            Self::Archive => {
                "This mail account has no archive folder that the assistant knows, so in:archive does not work here."
            }
            Self::Junk => {
                "This mail account has no spam folder that the assistant knows, so in:spam does not work here."
            }
            Self::Sent => {
                "This mail account has no folder for sent mail that the assistant knows, so in:sent does not work here."
            }
            Self::Bin => {
                "This mail account has no trash folder that the assistant knows, so in:trash does not work here."
            }
            Self::Inbox | Self::Drafts | Self::All => NO_FOLDER,
        }
    }

    /// The mark of RFC 6154, and the names that count when no folder has the mark, the first one first.
    fn known_by(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Inbox => ("", &[INBOX_FOLDER]),
            Self::Archive => (r"\Archive", &["Archive", "Archives"]),
            Self::Junk => (r"\Junk", &["Junk", "Spam", "Junk E-mail", "Junk Email", "Bulk Mail"]),
            Self::Sent => (r"\Sent", &["Sent", "Sent Items", "Sent Messages", "Sent Mail"]),
            Self::Drafts => (r"\Drafts", &["Drafts"]),
            Self::Bin => (r"\Trash", &["Trash", "Deleted Items", "Deleted Messages", "Bin"]),
            Self::All => (r"\All", &[]),
        }
    }

    fn folder(self, folders: &[Folder]) -> Option<String> {
        if self == Self::Inbox {
            return Some(INBOX_FOLDER.into());
        }
        let (mark, names) = self.known_by();
        let usable = || folders.iter().filter(|f| !f.has_mark(r"\Noselect") && !f.has_mark(r"\NonExistent"));
        // Some servers keep every folder under the inbox.
        let is_called = |folder: &Folder, known: &str| {
            let inside = folder.name.split_once(['.', '/']);
            let inside = inside.filter(|(above, _)| above.eq_ignore_ascii_case(INBOX_FOLDER));
            inside.map_or(folder.name.as_str(), |(_, name)| name).eq_ignore_ascii_case(known)
        };
        usable()
            .find(|folder| folder.has_mark(mark))
            .or_else(|| names.iter().find_map(|known| usable().find(|folder| is_called(folder, known))))
            .map(|folder| folder.name.clone())
    }
}

pub struct PlainMailbox {
    account: String,
    address: String,
    server: ImapMailbox,
}

/// What an id says about its mail.
#[derive(Clone, Debug, PartialEq)]
struct Identity {
    seconds: i64,
    hash: String,
}

impl PlainMailbox {
    pub fn new(config: MailAccountConfig) -> Self {
        Self {
            account: config.account,
            address: config.imap.address.clone(),
            server: ImapMailbox::new(config.imap),
        }
    }

    fn id(&self, identity: &Identity) -> String {
        format!("{}_{:x}-{}", self.account, identity.seconds, identity.hash)
    }

    fn identity(&self, id: &str) -> Result<Identity, Failure> {
        id.strip_prefix(&self.account)
            .and_then(|rest| REST.captures(rest.strip_prefix('_')?))
            .and_then(|parts| {
                Some(Identity { seconds: i64::from_str_radix(&parts[1], 16).ok()?, hash: parts[2].into() })
            })
            .ok_or_else(|| invalid(NOT_OF_THIS_ACCOUNT))
    }

    fn summary(&self, hit: &Fetched<'_>) -> Option<MessageSummary> {
        let (id, mail) = (self.id(&identity_of(hit)?), whole(hit)?);
        Some(MessageSummary {
            thread_id: self.thread_id(&mail, &id),
            id,
            from: mail.people("From"),
            subject: mail.text("Subject"),
            date: mail.text("Date"),
            snippet: mail.snippet(),
        })
    }

    /// Moves the mail to `to` from one of the folders of `from`; `elsewhere` is why not, for a mail in another folder. A
    /// mail that is there already is left as it is. The folders are listed again, as the user may have made one since.
    async fn move_to(
        &self,
        id: &str,
        from: &[Place],
        to: Place,
        elsewhere: &'static str,
    ) -> Result<(), Failure> {
        let wanted = self.identity(id)?;
        self.server
            .with_session(async |session| {
                session.list().await?;
                let folder = to.folder(&session.folders).ok_or_else(|| invalid(NO_FOLDER))?;
                if !announces(&session.run(Command::Capability).await?, "MOVE") {
                    return Err(invalid(NO_MOVE));
                }
                let (place, uid) = find(session, &wanted, true).await?;
                if place == to {
                    return Ok(());
                }
                if !from.contains(&place) {
                    return Err(invalid(elsewhere));
                }
                session.run(Command::MoveTo { uid, folder: &folder }).await.map(drop)
            })
            .await
    }

    /// The first mail of the thread names it: the start of References, else In-Reply-To, else the mail itself.
    fn thread_id(&self, mail: &RawMessage, id: &str) -> String {
        let first = |name| mail.raw_values(name).first().and_then(|value| message_id(value));
        match first("References").or_else(|| first("In-Reply-To")).or_else(|| first("Message-ID")) {
            Some(first) => format!("{}_{}", self.account, hash(&[first])),
            None => id.to_string(),
        }
    }
}

/// The first `<...>` of a header, or its first word.
fn message_id(header: &str) -> Option<String> {
    let bracketed = header.find('<').and_then(|at| Some(&header[at..=at + header[at..].find('>')?]));
    bracketed.or_else(|| header.split_whitespace().next()).map(str::to_string)
}

/// A mail a search found in the folder at `at` of the folders it looks in.
struct Hit {
    /// When this mail, or a newer one behind it in its folder, was received.
    newest: i64,
    received: i64,
    at: usize,
    uid: u32,
    /// None for a mail that could not be read. The pages go on after it.
    summary: Option<MessageSummary>,
}

/// The UID each folder's pages so far ended with, from the page token.
fn ends(page_token: Option<&str>, folders: usize) -> Result<Vec<u32>, Failure> {
    let Some(token) = page_token.filter(|token| !token.is_empty()) else {
        return Ok(vec![u32::MAX; folders]);
    };
    let ends = token.split('-').map(|end| page_before(Some(end))).collect::<Result<Vec<_>, _>>()?;
    if ends.len() == folders { Ok(ends) } else { Err(invalid("page_token is not of this search")) }
}

/// 128 bits. The parts hold no line break, so two lists of parts never read the same.
fn hash(parts: &[String]) -> String {
    let digest = Sha256::digest(parts.join("\n").as_bytes());
    digest[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// None for a mail without a time that can be read.
fn received(mail: &Fetched<'_>) -> Option<i64> {
    Some(seconds(mail.get("INTERNALDATE")?.text()?)?.max(0))
}

/// Of the headers in a fixed order and unfolded, so it is the same whatever order the server gives them in.
fn identity_of(mail: &Fetched<'_>) -> Option<Identity> {
    // The item is `BODY[HEADER.FIELDS (...)]<0>`: its names are a list, so its value follows what closes the item.
    let headers = RawMessage::read(mail.get("]")?.bytes()?);
    let parts: Vec<String> = IDENTITY_HEADERS
        .iter()
        .flat_map(|name| headers.raw_values(name).into_iter().map(move |value| format!("{name}: {value}")))
        .collect();
    Some(Identity { seconds: received(mail)?, hash: hash(&parts) })
}

fn whole(mail: &Fetched<'_>) -> Option<RawMessage> {
    Some(RawMessage::read(mail.get("BODY[]")?.bytes()?))
}

/// Opens the folder that holds the mail, for writing when `write` is set, and gives its UID there. Of mails that are the same in all of the identity, the
/// first one counts.
async fn find(session: &mut Session, wanted: &Identity, write: bool) -> Result<(Place, u32), Failure> {
    let places =
        [Place::Inbox, Place::Archive, Place::Junk, Place::Sent, Place::Drafts, Place::Bin, Place::All];
    for place in places {
        let Some(folder) = place.folder(&session.folders) else { continue };
        session.open_folder(&folder, write).await?;
        // The server takes a day in its own time zone, so the days next to it count too.
        let days = Command::ReceivedOn { from: wanted.seconds - DAY, before: wanted.seconds + 2 * DAY };
        let mut uids = session.uids(days).await?;
        uids.sort_unstable();
        uids.truncate(MAX_SCANNED);
        for uids in uids.chunks(AT_ONCE) {
            let lines = session.run(Command::Received(uids)).await?;
            let mut then: Vec<u32> = fetched(&lines)
                .filter(|mail| received(mail) == Some(wanted.seconds))
                .filter_map(|mail| mail.uid())
                .collect();
            if then.is_empty() {
                continue;
            }
            then.sort_unstable();
            let lines = session.run(Command::Identities(&then)).await?;
            let same = fetched(&lines).filter(|mail| identity_of(mail).as_ref() == Some(wanted));
            if let Some(uid) = same.filter_map(|mail| mail.uid()).min() {
                return Ok((place, uid));
            }
        }
    }
    Err(invalid(NOT_FOUND))
}

impl Mailbox for PlainMailbox {
    /// Newest first by when the mail was received. A page takes the newest mails of all folders that are searched, and its
    /// token holds, for each of them, the UID the pages so far ended with: mail that arrives in between moves nothing.
    async fn search_page(
        &self,
        query: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<SearchPage, Failure> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let search = imap_query::read(query, &self.address, now).ok_or_else(|| invalid(SEARCH_REFUSED))?;
        let mut before = ends(page_token, search.places.len())?;
        let has_words = search.keys.iter().flatten().any(|key| matches!(key, Key::Text(_)));
        let searching = Cell::new(false);
        let found = self
            .server
            .with_session(async |session| {
                if let [place] = search.places[..]
                    && place.folder(&session.folders).is_none()
                {
                    // The user may have made it since the last list.
                    session.list().await?;
                    if place.folder(&session.folders).is_none() {
                        return Err(invalid(place.missing()));
                    }
                }
                let (mut found, mut more) = (Vec::new(), false);
                for (at, place) in search.places.iter().enumerate() {
                    let Some(folder) = place.folder(&session.folders) else { continue };
                    session.open_folder(&folder, false).await?;
                    searching.set(true);
                    let hits = session.uids(Command::PlainSearch(&search.keys)).await?;
                    let (uids, next) = page_of(hits, before[at], max_results);
                    more |= next.is_some();
                    if uids.is_empty() {
                        continue;
                    }
                    let lines = session.run(Command::PlainSummaries(&uids)).await?;
                    // A mail that was moved here has a higher UID than newer ones. It counts as new as the newest after
                    // it, so it does not hold those back from the page.
                    let mut newest = 0;
                    let mut of_folder: Vec<Hit> = Vec::new();
                    for uid in uids.into_iter().rev() {
                        let mail =
                            fetched(&lines).find(|hit| hit.uid() == Some(uid) && hit.get("]").is_some());
                        let received = mail.as_ref().and_then(received).unwrap_or(0);
                        newest = received.max(newest);
                        let summary = mail.and_then(|mail| self.summary(&mail));
                        of_folder.push(Hit { newest, received, at, uid, summary });
                    }
                    found.extend(of_folder.into_iter().rev());
                }
                // The sort keeps the order inside a folder, so a token never skips a mail that was not taken.
                found.sort_by_key(|hit| std::cmp::Reverse(hit.newest));
                more |= found.len() > max_results as usize;
                found.truncate(max_results as usize);
                for hit in &found {
                    before[hit.at] = hit.uid;
                }
                found.sort_by_key(|hit| std::cmp::Reverse(hit.received));
                // The same mail twice in one folder has one id, and is one mail to read.
                let mut seen = HashSet::new();
                let mut messages: Vec<MessageSummary> =
                    found.into_iter().filter_map(|hit| hit.summary).collect();
                messages.retain(|hit| seen.insert(hit.id.clone()));
                let token = before.iter().map(u32::to_string).collect::<Vec<_>>().join("-");
                Ok(SearchPage { messages, next_page_token: more.then_some(token) })
            })
            .await;
        match found {
            Err(Failure::TimedOut) if has_words && searching.get() => Err(invalid(SEARCH_TOO_SLOW)),
            found => found,
        }
    }

    /// `authentication_results` stays empty: only Gmail's own header is trusted, and here a sender can write one that
    /// looks like it. The unsubscribe link is for the Mail Inbox Run, which reads Gmail only.
    async fn get(&self, id: &str) -> Result<MessageDetail, Failure> {
        let wanted = self.identity(id)?;
        self.server
            .with_session(async |session| {
                let (place, uid) = find(session, &wanted, false).await?;
                let lines = session.run(Command::PlainMessage(uid)).await?;
                let mail =
                    fetched(&lines).filter(|mail| mail.uid() == Some(uid)).find_map(|mail| whole(&mail));
                let mail = mail.ok_or_else(|| invalid(NOT_FOUND))?;
                let body = mail.body();
                let kept = take(&body, MAX_BODY_CHARS);
                Ok(MessageDetail {
                    id: id.to_string(),
                    thread_id: self.thread_id(&mail, id),
                    from: mail.people("From"),
                    to: mail.people("To"),
                    subject: mail.text("Subject"),
                    date: mail.text("Date"),
                    authentication_results: Vec::new(),
                    unsubscribe_link: None,
                    truncated: kept.len() < body.len() || mail.misses_text(),
                    body: kept.to_string(),
                    in_inbox: place == Place::Inbox,
                    // Move to inbox applies to it: a mail in Sent or in another folder is not moved.
                    archived: place == Place::Archive,
                    in_spam: place == Place::Junk,
                })
            })
            .await
    }

    async fn archive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        self.move_to(message_id, &[Place::Inbox], Place::Archive, ELSEWHERE).await?;
        Ok(InboxChange { id: message_id.to_string(), in_inbox: false })
    }

    async fn unarchive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        self.move_to(message_id, &[Place::Archive], Place::Inbox, ELSEWHERE).await?;
        Ok(InboxChange { id: message_id.to_string(), in_inbox: true })
    }

    async fn report_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        self.move_to(message_id, &[Place::Inbox, Place::Archive], Place::Junk, ELSEWHERE).await?;
        Ok(SpamChange { id: message_id.to_string(), in_spam: true })
    }

    async fn unreport_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        self.move_to(message_id, &[Place::Junk], Place::Inbox, NOT_IN_SPAM).await?;
        Ok(SpamChange { id: message_id.to_string(), in_spam: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ImapConfig;
    use crate::imap_connection::Value;

    fn mailbox() -> PlainMailbox {
        let imap = ImapConfig {
            host: "imap.example.org".into(),
            address: String::new(),
            password: String::new(),
            loopback_port: None,
        };
        PlainMailbox::new(MailAccountConfig { account: "mail-abcdefghijkl".into(), imap })
    }

    fn text(text: &str) -> Value {
        Value::Text(text.as_bytes().to_vec())
    }

    /// As the server answers it, received at `date` with these headers.
    fn answered(date: &str, headers: &str) -> Vec<Value> {
        let names = Value::List(IDENTITY_HEADERS.map(text).to_vec());
        vec![
            text("BODY[HEADER.FIELDS"),
            names,
            text("]<0>"),
            text(&format!("{headers}\r\n")),
            text("INTERNALDATE"),
            text(date),
        ]
    }

    const OWN: &str = "Received: by mail.example.org id q1\r\n";
    const SENT: &str = "From: a@example.com\r\nSubject: Hi\r\nDate: Mon, 5 Oct 2026 09:00:00 +0000\r\nMessage-ID: <1@example.com>\r\n";
    const AT: &str = "05-Oct-2026 09:00:00 +0000";

    fn id(date: &str, headers: &str) -> String {
        mailbox().id(&identity_of(&Fetched(&answered(date, headers))).unwrap())
    }

    #[test]
    fn a_copy_that_differs_only_in_what_the_server_wrote_has_another_id() {
        let own = id(AT, &format!("{OWN}{SENT}"));
        assert_ne!(own, id(AT, &format!("{}{SENT}", OWN.replace("q1", "q2"))));
        assert_ne!(own, id("05-Oct-2026 09:00:01 +0000", &format!("{OWN}{SENT}")));
        // A sender cannot move a header of its own into the place of another.
        assert_ne!(own, id(AT, &format!("{OWN}{}", SENT.replace("Subject: Hi", "Subject: From: Hi"))));
    }

    #[test]
    fn the_id_does_not_depend_on_the_zone_the_order_or_the_folds_the_server_answers_with() {
        let own = id(AT, &format!("{OWN}{SENT}"));
        assert_eq!(own, id("05-Oct-2026 11:00:00 +0200", &format!("{SENT}{OWN}")));
        assert_eq!(own, id(AT, &format!("{}{SENT}", OWN.replace(" id", "\r\n\tid"))));
        assert!(own.len() <= 64, "{own}");
        assert_eq!(mailbox().id(&mailbox().identity(&own).unwrap()), own);
    }

    /// The server never answers the search. The next search logs in again.
    #[tokio::test]
    async fn a_search_for_a_word_that_takes_too_long_says_so_and_a_list_keeps_the_general_error() {
        use crate::fake_imap::{ADDRESS, APP_PASSWORD, FakeImap};
        let server = FakeImap::start_plain().await;
        let port = server.url().rsplit_once(':').unwrap().1.parse().unwrap();
        let account = || {
            let imap = ImapConfig {
                host: "imap.example.org".into(),
                address: ADDRESS.into(),
                password: APP_PASSWORD.into(),
                loopback_port: Some(port),
            };
            PlainMailbox::new(MailAccountConfig { account: "mail-work".into(), imap })
        };
        let mailbox = account();
        server.state().stall = Some("UID SEARCH".into());
        for (query, error) in
            [("invoice", invalid(SEARCH_TOO_SLOW)), ("in:inbox is:unread", Failure::TimedOut)]
        {
            assert_eq!(mailbox.search_page(query, 10, None).await.err(), Some(error), "{query}");
        }
        server.state().stall = Some("NOOP".into());
        assert_eq!(mailbox.search_page("in:inbox text", 10, None).await.unwrap().messages.len(), 3);
        server.state().stall = Some("LIST".into());
        let slow_start = account().search_page("invoice", 10, None).await.err();
        assert_eq!(slow_start, Some(Failure::TimedOut), "the search did not start");
    }

    #[test]
    fn a_reply_is_in_the_thread_of_the_first_mail() {
        let thread = |headers: &str| {
            mailbox().thread_id(&RawMessage::read(format!("{headers}\r\n\r\nhi").as_bytes()), "own")
        };
        let first = thread("Message-ID: <1@x>");
        assert!(first.starts_with("mail-abcdefghijkl_"));
        assert_eq!(thread("Message-ID: <2@x>\r\nIn-Reply-To: <1@x>"), first);
        assert_eq!(thread("Message-ID: <3@x>\r\nIn-Reply-To: <2@x>\r\nReferences: <1@x>\r\n <2@x>"), first);
        assert_ne!(thread("Message-ID: <4@x>"), first);
        assert_eq!(thread("Subject: none"), "own");
    }
}
