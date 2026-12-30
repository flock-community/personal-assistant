//! A stand-in for `imap.gmail.com` on loopback, with Gmail's extensions (X-GM-RAW, X-GM-MSGID, X-GM-THRID,
//! X-GM-LABELS). All mail is invented. It keeps every command it got, without the tag and with the login left out. The
//! end-to-end test of `pa-app` uses it too. [`FakeImap::start_plain`] is a server without Gmail's extensions, with
//! folders that hold the mails: a command of Gmail's is one it does not know.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

pub const ADDRESS: &str = "test.person@gmail.com";
pub const APP_PASSWORD: &str = "abcdefghijklmnop";
/// Base64 of NUL, [`ADDRESS`], NUL, [`APP_PASSWORD`].
const LOGIN: &str = "AHRlc3QucGVyc29uQGdtYWlsLmNvbQBhYmNkZWZnaGlqa2xtbm9w";

pub const ALL: &str = "[Gmail]/Alle berichten";
pub const JUNK: &str = "[Gmail]/Spam";
pub const BIN: &str = "[Gmail]/Prullenbak";

#[derive(Clone)]
pub struct Mail {
    pub id: u64,
    pub uid: u32,
    pub folder: &'static str,
    /// As they are on the wire, without quotes.
    pub labels: Vec<String>,
    pub flags: Vec<String>,
    pub raw: String,
    /// INTERNALDATE, for a plain server only.
    pub received: String,
}

pub struct State {
    /// Not Gmail: no X-GM extensions, and folders with these marks and names.
    pub plain: Option<Vec<(&'static str, String)>>,
    /// A plain server that cannot move a mail.
    pub no_move: bool,
    pub login: String,
    /// What a refused login is answered with.
    pub refusal: String,
    pub mails: Vec<Mail>,
    pub user_labels: Vec<String>,
    /// The next command that starts with this is answered NO.
    pub refuse: Option<String>,
    /// Ends the connection before the next command is answered, once.
    pub hang_up: bool,
    pub commands: Vec<String>,
    pub logins: usize,
}

#[derive(Clone)]
pub struct FakeImap {
    port: u16,
    state: Arc<Mutex<State>>,
}

pub fn mail(id: u64, uid: u32, folder: &'static str, labels: &[&str]) -> Mail {
    Mail {
        id,
        uid,
        folder,
        labels: labels.iter().map(ToString::to_string).collect(),
        flags: Vec::new(),
        raw: format!(
            "Authentication-Results: mx.google.com;\r\n dmarc=pass header.from=example.invalid\r\n\
             Authentication-Results: evil.example; dmarc=fail\r\n\
             From: Fake Sender <fake.sender@example.invalid>\r\nTo: {ADDRESS}\r\nSubject: Invoice INV-{id}\r\n\
             Date: Mon, 5 Oct 2026 09:00:00 +0000\r\n\
             List-Unsubscribe: <mailto:off@example.invalid>,\r\n <https://example.invalid/u?u=1>\r\n\r\n\
             The invented invoice INV-{id} is due) on Friday.\r\n"
        ),
        received: String::new(),
    }
}

/// A mail at a plain server. `queue` is what only the receiving server wrote: its id for the delivery.
pub fn plain_mail(uid: u32, folder: &'static str, subject: &str, received: &str, queue: &str) -> Mail {
    Mail {
        id: 0,
        uid,
        folder,
        labels: Vec::new(),
        flags: Vec::new(),
        raw: format!(
            "Received: from mx.example.invalid by mail.example.org\r\n\twith ESMTPS id {queue};\r\n\
             Authentication-Results: mx.google.com; dmarc=pass header.from=example.invalid\r\n\
             From: Fake Sender <fake.sender@example.invalid>\r\nTo: {ADDRESS}\r\nSubject: {subject}\r\n\
             Message-ID: <{subject}@example.invalid>\r\nDate: Mon, 5 Oct 2026 09:00:00 +0000\r\n\
             List-Unsubscribe: <https://example.invalid/u?u=1>\r\n\r\n\
             The invented text of {subject} is due) on Friday.\r\n"
        ),
        received: received.into(),
    }
}

fn gmail_mails() -> Vec<Mail> {
    vec![
        mail(0x1a, 11, ALL, &["\\Inbox"]),
        mail(0x1b, 12, ALL, &["Paid"]),
        mail(0x1c, 13, ALL, &["\\Inbox", "\\Important"]),
        mail(0x1d, 14, ALL, &["\\Draft"]),
        mail(0x2a, 5, JUNK, &[]),
        mail(0x3a, 6, BIN, &[]),
    ]
}

impl FakeImap {
    pub async fn start() -> Self {
        Self::with(None, gmail_mails()).await
    }

    /// Three mails in the inbox, one in the archive and one in Junk.
    pub async fn start_plain() -> Self {
        let folders =
            [("\\Archive", "Archief"), ("\\Junk", "Ongewenst"), ("\\Sent", "Verzonden"), ("", "Vrienden")];
        let mails = vec![
            plain_mail(3, "INBOX", "first", "04-Oct-2026 23:30:00 -0500", "q1"),
            plain_mail(7, "INBOX", "second", " 5-Oct-2026 09:00:00 +0000", "q2"),
            plain_mail(9, "INBOX", "third", "06-Oct-2026 00:10:00 +0200", "q3"),
            plain_mail(4, "Archief", "older", "01-Sep-2026 10:00:00 +0000", "q4"),
            plain_mail(2, "Ongewenst", "prize", "02-Sep-2026 10:00:00 +0000", "q5"),
        ];
        Self::with(Some(folders.map(|(mark, name)| (mark, name.to_string())).to_vec()), mails).await
    }

    async fn with(plain: Option<Vec<(&'static str, String)>>, mails: Vec<Mail>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State {
            login: LOGIN.into(),
            refusal: "[AUTHENTICATIONFAILED] Invalid credentials (Failure)".into(),
            plain,
            no_move: false,
            mails,
            user_labels: vec!["Paid".into(), "Tom &- Co/Caf&AOk-".into(), "\\Trash".into()],
            refuse: None,
            hang_up: false,
            commands: Vec::new(),
            logins: 0,
        }));
        let shared = state.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move { serve(stream, state).await });
            }
        });
        Self { port, state }
    }

    pub fn url(&self) -> String {
        format!("imap://127.0.0.1:{}", self.port)
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn mail(&self, id: u64) -> Mail {
        self.state().mails.iter().find(|m| m.id == id).unwrap().clone()
    }

    /// The commands that can change something.
    pub fn writes(&self) -> Vec<String> {
        let reads = ["NOOP", "CAPABILITY", "LIST", "EXAMINE", "SELECT", "UID SEARCH", "UID FETCH"];
        let state = self.state();
        state.commands.iter().filter(|c| !reads.iter().any(|read| c.starts_with(read))).cloned().collect()
    }
}

async fn serve(stream: TcpStream, state: Arc<Mutex<State>>) -> Option<()> {
    let mut stream = BufReader::new(stream);
    let mut open = String::new();
    let mut writable = false;
    let mut logged_in = false;
    stream.write_all(b"* OK Gimap ready\r\n").await.ok()?;
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let line = line.trim_end_matches("\r\n").to_string();
        let (tag, mut command) = line.split_once(' ').map(|(t, c)| (t.to_string(), c.to_string()))?;
        if let Some((start, length)) = command.strip_suffix('}').and_then(|c| c.rsplit_once('{')) {
            let mut literal = vec![0; length.parse().unwrap()];
            let start = start.to_string();
            stream.write_all(b"+ go ahead\r\n").await.ok()?;
            stream.read_exact(&mut literal).await.ok()?;
            stream.read_line(&mut String::new()).await.ok()?;
            command = format!("{start}<{}>", String::from_utf8(literal).unwrap());
        }
        let answer = {
            let mut state = state.lock().unwrap();
            if std::mem::take(&mut state.hang_up) {
                return None;
            }
            if let Some(identity) = command.strip_prefix("AUTHENTICATE PLAIN ") {
                state.logins += 1;
                logged_in = identity == state.login;
                match logged_in {
                    true => "* CAPABILITY IMAP4rev1 X-GM-EXT-1\r\nTAG OK done\r\n".to_string(),
                    false => format!("TAG NO {}\r\n", state.refusal),
                }
            } else {
                assert!(logged_in, "a command before the login");
                state.commands.push(command.clone());
                if state.refuse.as_ref().is_some_and(|refused| command.starts_with(refused)) {
                    state.refuse = None;
                    "TAG NO [CANNOT] refused\r\n".into()
                } else if state.plain.is_some() {
                    answer_plain(&mut state, &mut open, &mut writable, &command)
                } else {
                    answer(&mut state, &mut open, &command)
                }
            }
        };
        stream.write_all(answer.replace("TAG ", &format!("{tag} ")).as_bytes()).await.ok()?;
    }
}

fn unquoted(text: &str) -> String {
    text.trim_matches('"').replace("\\\\", "\\")
}

fn answer(state: &mut State, open: &mut String, command: &str) -> String {
    let words: Vec<&str> = command.split(' ').collect();
    let mut data = String::new();
    match (words[0], words.get(1).copied().unwrap_or_default()) {
        ("NOOP", _) => data.push_str("* 1 EXISTS\r\n"),
        ("LIST", _) => {
            data.push_str("* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n");
            data.push_str("* LIST (\\HasChildren \\Noselect) \"/\" \"[Gmail]\"\r\n");
            for (mark, name) in [("\\All", ALL), ("\\Junk", JUNK), ("\\Trash", BIN)] {
                data.push_str(&format!("* LIST (\\HasNoChildren {mark}) \"/\" \"{name}\"\r\n"));
            }
            for name in &state.user_labels {
                let name = name.replace('\\', "\\\\");
                data.push_str(&format!("* LIST (\\HasNoChildren) \"/\" \"{name}\"\r\n"));
            }
        }
        ("SELECT" | "EXAMINE", _) => *open = unquoted(command.split_once(' ').unwrap().1),
        ("CREATE", _) => state.user_labels.push(unquoted(command.split_once(' ').unwrap().1)),
        ("UID", "SEARCH") => {
            let id = command.strip_prefix("UID SEARCH X-GM-MSGID ").map(|id| id.parse::<u64>().unwrap());
            let inbox = command.contains("<in:inbox>");
            let hits = state.mails.iter().filter(|m| {
                m.folder == open
                    && id.is_none_or(|id| m.id == id)
                    && (!inbox || m.labels.iter().any(|l| l == "\\Inbox"))
            });
            let uids: Vec<String> = hits.map(|m| m.uid.to_string()).collect();
            data = format!("* SEARCH {}\r\n", uids.join(" "));
        }
        ("UID", "FETCH") => {
            let uids: Vec<u32> = words[2].split(',').map(|uid| uid.parse().unwrap()).collect();
            for mail in state.mails.iter().filter(|m| m.folder == open && uids.contains(&m.uid)) {
                // Gmail may tell of a change of flags in between.
                data.push_str(&format!("* {} FETCH (UID {} FLAGS (\\Flagged))\r\n", mail.uid, mail.uid));
                let labels: Vec<String> =
                    mail.labels.iter().map(|l| format!("\"{}\"", l.replace('\\', "\\\\"))).collect();
                data.push_str(&format!(
                    "* {} FETCH (X-GM-THRID {} X-GM-MSGID {} X-GM-LABELS ({}) UID {}",
                    mail.uid,
                    mail.id + 0x100,
                    mail.id,
                    labels.join(" "),
                    mail.uid
                ));
                if command.contains("BODY.PEEK[]") {
                    data.push_str(&format!(" BODY[]<0> {{{}}}\r\n{}", mail.raw.len(), mail.raw));
                }
                data.push_str(")\r\n");
            }
        }
        ("UID", "STORE") => {
            let uid: u32 = words[2].parse().unwrap();
            let mail = state.mails.iter_mut().find(|m| m.folder == open && m.uid == uid).unwrap();
            let values = command.split_once('(').unwrap().1.trim_end_matches(')');
            let list = if words[3].contains("LABELS") { &mut mail.labels } else { &mut mail.flags };
            let values: Vec<String> = match values.contains('"') {
                true => values.trim_matches('"').split("\" \"").map(unquoted).collect(),
                false => values.split(' ').map(str::to_string).collect(),
            };
            list.retain(|value| !values.contains(value));
            if words[3].starts_with('+') {
                list.extend(values);
            }
        }
        ("UID", "MOVE") => {
            let uid: u32 = words[2].parse().unwrap();
            let target = unquoted(command.splitn(4, ' ').nth(3).unwrap());
            let next = state.mails.iter().map(|m| m.uid).max().unwrap() + 1;
            let mail = state.mails.iter_mut().find(|m| m.folder == open && m.uid == uid).unwrap();
            mail.uid = next;
            mail.labels.retain(|label| label != "\\Inbox");
            if target == "INBOX" {
                mail.folder = ALL;
                mail.labels.push("\\Inbox".into());
            } else {
                assert_eq!(target, JUNK);
                mail.folder = JUNK;
            }
            data.push_str("* 1 EXPUNGE\r\n");
        }
        _ => return "TAG BAD unknown command\r\n".into(),
    }
    data + "TAG OK done\r\n"
}

/// The day of an IMAP date, `5-Oct-2026`, in the order of the calendar.
fn day(date: &str) -> (u32, usize, u32) {
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<&str> = date.trim().split(' ').next().unwrap().split('-').collect();
    let month = MONTHS.iter().position(|month| *month == parts[1]).unwrap();
    (parts[2].parse().unwrap(), month, parts[0].parse().unwrap())
}

/// The commands a server with nothing but RFC 3501 and folder marks knows, as far as this Connector reads.
fn answer_plain(state: &mut State, open: &mut String, writable: &mut bool, command: &str) -> String {
    let folders = state.plain.clone().unwrap();
    let words: Vec<&str> = command.split(' ').collect();
    let known = |name: &str| -> Option<&'static str> {
        let own = std::iter::once("INBOX".to_string()).chain(folders.iter().map(|(_, own)| own.clone()));
        own.into_iter().find(|own| own == name).map(|name| &*name.leak())
    };
    let here = || state.mails.iter().filter(|mail| mail.folder == open.as_str());
    let mut data = String::new();
    match (words[0], words.get(1).copied().unwrap_or_default()) {
        ("NOOP", _) => {}
        // Only here: as at Dovecot, the answer to the login does not name MOVE.
        ("CAPABILITY", _) => {
            data = format!("* CAPABILITY IMAP4rev1 UIDPLUS{}\r\n", if state.no_move { "" } else { " MOVE" });
        }
        ("UID", "MOVE") => {
            assert!(*writable, "a move from a folder that is open read-only");
            let target = unquoted(command.splitn(4, ' ').nth(3).unwrap());
            let Some(folder) = known(&target) else { return "TAG NO [TRYCREATE] no such folder\r\n".into() };
            let next = state.mails.iter().map(|m| m.uid).max().unwrap() + 1;
            let uid: u32 = words[2].parse().unwrap();
            let mail = state.mails.iter_mut().find(|m| m.folder == open.as_str() && m.uid == uid).unwrap();
            (mail.folder, mail.uid) = (folder, next);
            data = "* OK [COPYUID 1 1 1] moved\r\n* 1 EXPUNGE\r\n".into();
        }
        ("LIST", _) => {
            data.push_str(
                "* LIST (\\HasNoChildren) \".\" INBOX\r\n* LIST (\\Noselect \\Trash) \".\" \"Weg\"\r\n",
            );
            for (mark, name) in &folders {
                data.push_str(&format!("* LIST (\\HasNoChildren {mark}) \".\" \"{name}\"\r\n"));
            }
        }
        ("EXAMINE" | "SELECT", _) => {
            let name = unquoted(command.split_once(' ').unwrap().1);
            if known(&name).is_none() {
                return "TAG NO [NONEXISTENT] no such folder\r\n".into();
            }
            *open = name;
            *writable = words[0] == "SELECT";
        }
        ("UID", "SEARCH") => {
            let hits = here().filter(|mail| match words[2..] {
                ["ALL"] => true,
                ["SINCE", since, "BEFORE", before] => {
                    (day(since)..day(before)).contains(&day(&mail.received))
                }
                _ => panic!("a search this server does not know: {command}"),
            });
            data = hits.fold("* SEARCH".into(), |line, mail| format!("{line} {}", mail.uid)) + "\r\n";
        }
        ("UID", "FETCH") => {
            let uids: Vec<u32> = words[2].split(',').map(|uid| uid.parse().unwrap()).collect();
            assert!(!command.contains("X-GM"), "not a Gmail server: {command}");
            for mail in here().filter(|mail| uids.contains(&mail.uid)) {
                data.push_str(&format!("* {} FETCH (FLAGS ()", mail.uid));
                if let Some((_, fields)) = command.split_once("BODY.PEEK[HEADER.FIELDS (") {
                    let names: Vec<&str> = fields.split_once(')').unwrap().0.split(' ').collect();
                    let headers = mail.raw.split_once("\r\n\r\n").unwrap().0.replace("\r\n\t", "\u{0}");
                    let kept: String = headers
                        .split("\r\n")
                        .filter(|line| {
                            names.iter().any(|n| line.split(':').next().unwrap().eq_ignore_ascii_case(n))
                        })
                        .map(|line| line.replace('\u{0}', "\r\n\t") + "\r\n")
                        .collect();
                    data.push_str(&format!(
                        " BODY[HEADER.FIELDS ({})]<0> {{{}}}\r\n{kept}\r\n",
                        names.join(" "),
                        kept.len() + 2
                    ));
                }
                if command.contains("BODY.PEEK[]") {
                    data.push_str(&format!(" BODY[]<0> {{{}}}\r\n{}", mail.raw.len(), mail.raw));
                }
                if command.contains("INTERNALDATE") {
                    data.push_str(&format!(" INTERNALDATE \"{}\"", mail.received));
                }
                data.push_str(&format!(" UID {})\r\n", mail.uid));
            }
        }
        _ => return "TAG BAD unknown command\r\n".into(),
    }
    data + "TAG OK done\r\n"
}
