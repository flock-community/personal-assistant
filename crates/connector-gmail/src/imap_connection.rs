//! The one connection an IMAP way opens: to `imap.gmail.com` with an app password (ADR 0089) or to the server of a mail
//! account, over TLS with the certificate checked, or to a fake server on this machine in tests. [`Command`] is every
//! command it can send. No command deletes, purges, stores a mail or sends one. A move goes to the folder it is given,
//! and `imap.rs` gives only Spam and the inbox, `imap_plain.rs` only those and the archive.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mail_parser::DateTime;
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt as _;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::Failure;
use crate::config::{IMAP_PORT, ImapConfig};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// The most the server may answer to one command. The largest answers are one mail and the hits of a wide search.
const MAX_ANSWER_BYTES: usize = 32 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
const LOGIN: &str = "AUTHENTICATE PLAIN";

/// How much of one mail is read. Its text comes before its attachments in nearly every mail.
/// shortcut: text after 2 MB of attachments is not found. Upgrade by reading BODYSTRUCTURE and fetching the text part.
pub const MESSAGE_BYTES: usize = 2 * 1024 * 1024;
/// How much of each hit of a search is read, for its headers and its snippet.
const SUMMARY_BYTES: usize = 32 * 1024;
/// The headers that tell one mail from another. A sender writes all of them but the topmost `Received`, which is the
/// receiving server's own.
pub const IDENTITY_HEADERS: [&str; 5] = ["Received", "Message-ID", "From", "Subject", "Date"];
/// How much of [`IDENTITY_HEADERS`] is read. The server puts its own `Received` on top, so it is never cut off.
const IDENTITY_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy)]
pub enum Flag {
    Flagged,
    Seen,
}

/// Every command the Connector can send after its login. Folder and label names are the wire names of the server.
pub enum Command<'a> {
    Noop,
    /// What the server can do. Many servers name `MOVE` only after the login.
    Capability,
    List,
    /// As `List`, for a server that gives the marks of the folders only when asked (RFC 6154).
    ListWithMarks,
    Open {
        folder: &'a str,
        write: bool,
    },
    /// The UIDs in the open folder that match a Gmail search.
    Search(&'a str),
    /// The UID in the open folder of the mail with this Gmail id.
    Find(u64),
    Summaries(&'a [u32]),
    Message(u32),
    /// The UIDs in the open folder of the mails that match one key of each group; every UID without a group.
    PlainSearch(&'a [Vec<Key>]),
    /// The UIDs the server received on the days from one time to before another, in seconds since 1970. The server
    /// takes a day in a time zone of its own.
    ReceivedOn {
        from: i64,
        before: i64,
    },
    /// When the server received each mail.
    Received(&'a [u32]),
    /// What tells each mail from another: when it was received, and [`IDENTITY_HEADERS`].
    Identities(&'a [u32]),
    /// As `Summaries`, with the identities in place of Gmail's ids.
    PlainSummaries(&'a [u32]),
    /// As `Message`, without Gmail's items.
    PlainMessage(u32),
    Labels(u32),
    StoreLabels {
        uid: u32,
        add: bool,
        labels: &'a [String],
    },
    StoreFlag {
        uid: u32,
        add: bool,
        flag: Flag,
    },
    MoveTo {
        uid: u32,
        folder: &'a str,
    },
    CreateLabel(&'a str),
}

/// What a search asks of a mail. A time is in seconds since 1970 and counts as its day.
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    From(String),
    To(String),
    Subject(String),
    /// Anywhere in the mail, its headers included.
    Text(String),
    Unread,
    Read,
    Since(i64),
    Before(i64),
}

impl Key {
    fn text(&self) -> Option<(&str, &str)> {
        Some(match self {
            Self::From(text) => ("FROM", text),
            Self::To(text) => ("TO", text),
            Self::Subject(text) => ("SUBJECT", text),
            Self::Text(text) => ("TEXT", text),
            Self::Unread | Self::Read | Self::Since(_) | Self::Before(_) => return None,
        })
    }
}

/// A command line without its tag, and the literals in it, each with the text that follows it.
type Written = (String, Vec<(Vec<u8>, String)>);

/// The texts go in quotes, and one that is not ASCII as a literal, whose length is announced.
fn plain_search(groups: &[Vec<Key>]) -> Result<Written, Failure> {
    let mut texts = groups.iter().flatten().filter_map(Key::text);
    let charset = if texts.all(|(_, text)| text.is_ascii()) { "" } else { " CHARSET UTF-8" };
    let mut line = format!("UID SEARCH{charset}");
    let mut literals: Vec<(Vec<u8>, String)> = Vec::new();
    if groups.is_empty() {
        line.push_str(" ALL");
    }
    for group in groups {
        for (at, key) in group.iter().enumerate() {
            let end = literals.last_mut().map_or(&mut line, |(_, after)| after);
            if at + 1 < group.len() {
                end.push_str(" OR");
            }
            match (key.text(), key) {
                (Some((name, text)), _) if text.is_ascii() => {
                    end.push_str(&format!(" {name} {}", quoted(text)?));
                }
                (Some((name, text)), _) => {
                    end.push_str(&format!(" {name}"));
                    literals.push((text.as_bytes().to_vec(), String::new()));
                }
                (None, Key::Since(at)) => end.push_str(&format!(" SINCE {}", day(*at))),
                (None, Key::Before(at)) => end.push_str(&format!(" BEFORE {}", day(*at))),
                (None, Key::Read) => end.push_str(" SEEN"),
                (None, _) => end.push_str(" UNSEEN"),
            }
        }
    }
    Ok((line, literals))
}

impl Command<'_> {
    /// The command line without its tag. The free text of a search goes as a string or as a literal, whose length is
    /// announced, so nothing in it is read as a command.
    fn line(&self) -> Result<Written, Failure> {
        let sign = |add: &bool| if *add { '+' } else { '-' };
        Ok((
            match self {
                Self::Noop => "NOOP".into(),
                Self::Capability => "CAPABILITY".into(),
                Self::List => r#"LIST "" "*""#.into(),
                Self::ListWithMarks => r#"LIST "" "*" RETURN (SPECIAL-USE)"#.into(),
                Self::Open { folder, write: true } => format!("SELECT {}", quoted(folder)?),
                Self::Open { folder, write: false } => format!("EXAMINE {}", quoted(folder)?),
                Self::Search(query) => {
                    let literal = (query.as_bytes().to_vec(), String::new());
                    return Ok(("UID SEARCH CHARSET UTF-8 X-GM-RAW".into(), vec![literal]));
                }
                Self::Find(id) => format!("UID SEARCH X-GM-MSGID {id}"),
                Self::Summaries(uids) => {
                    format!(
                        "UID FETCH {} (UID X-GM-MSGID X-GM-THRID BODY.PEEK[]<0.{SUMMARY_BYTES}>)",
                        joined(uids)
                    )
                }
                Self::Message(uid) => {
                    format!("UID FETCH {uid} (UID X-GM-THRID X-GM-LABELS BODY.PEEK[]<0.{MESSAGE_BYTES}>)")
                }
                Self::PlainSearch(groups) => return plain_search(groups),
                Self::ReceivedOn { from, before } => {
                    format!("UID SEARCH SINCE {} BEFORE {}", day(*from), day(*before))
                }
                Self::Received(uids) => format!("UID FETCH {} (UID INTERNALDATE)", joined(uids)),
                Self::Identities(uids) => format!("UID FETCH {} {})", joined(uids), identity()),
                Self::PlainSummaries(uids) => {
                    format!("UID FETCH {} {} BODY.PEEK[]<0.{SUMMARY_BYTES}>)", joined(uids), identity())
                }
                Self::PlainMessage(uid) => format!("UID FETCH {uid} (UID BODY.PEEK[]<0.{MESSAGE_BYTES}>)"),
                Self::Labels(uid) => format!("UID FETCH {uid} (UID X-GM-LABELS)"),
                Self::StoreLabels { uid, add, labels } => {
                    let labels = labels.iter().map(|l| quoted(l)).collect::<Result<Vec<_>, _>>()?;
                    format!("UID STORE {uid} {}X-GM-LABELS.SILENT ({})", sign(add), labels.join(" "))
                }
                Self::StoreFlag { uid, add, flag } => {
                    let flag = match flag {
                        Flag::Flagged => r"\Flagged",
                        Flag::Seen => r"\Seen",
                    };
                    format!("UID STORE {uid} {}FLAGS.SILENT ({flag})", sign(add))
                }
                Self::MoveTo { uid, folder } => format!("UID MOVE {uid} {}", quoted(folder)?),
                Self::CreateLabel(name) => format!("CREATE {}", quoted(name)?),
            },
            Vec::new(),
        ))
    }
}

fn joined(uids: &[u32]) -> String {
    uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

/// The items of an identity, with the list left open.
fn identity() -> String {
    format!("(UID INTERNALDATE BODY.PEEK[HEADER.FIELDS ({})]<0.{IDENTITY_BYTES}>", IDENTITY_HEADERS.join(" "))
}

const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The day of a time, in UTC, as a search names it.
fn day(seconds: i64) -> String {
    let at = DateTime::from_timestamp(seconds);
    format!("{}-{}-{}", at.day, MONTHS[usize::from(at.month.clamp(1, 12)) - 1], at.year)
}

/// An INTERNALDATE, `17-Jul-1996 02:44:25 -0700`, in seconds since 1970. None when it is something else.
pub fn seconds(internal_date: &str) -> Option<i64> {
    let mut parts = internal_date.split_whitespace();
    let (date, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let mut date = date.split('-');
    let (day, month, year) = (date.next()?.parse().ok()?, date.next()?, date.next()?.parse().ok()?);
    let mut time = time.split(':').map(|part| part.parse::<u8>().ok());
    let at = DateTime {
        year,
        month: MONTHS.iter().position(|name| name.eq_ignore_ascii_case(month))? as u8 + 1,
        day,
        hour: time.next()??,
        minute: time.next()??,
        second: time.next()??,
        tz_before_gmt: zone.starts_with('-'),
        tz_hour: zone.get(1..3)?.parse().ok()?,
        tz_minute: zone.get(3..5)?.parse().ok()?,
    };
    at.is_valid().then(|| at.to_timestamp())
}

/// A quoted string. A wire name holds printable ASCII only; anything else, such as a line break, is refused.
fn quoted(name: &str) -> Result<String, Failure> {
    if name.is_empty() || !name.chars().all(|c| matches!(c, ' '..='~')) {
        return Err(Failure::Unusable);
    }
    Ok(format!("\"{}\"", name.replace('\\', r"\\").replace('"', "\\\"")))
}

/// A part of an answer: an atom, string or literal, or a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(Vec<u8>),
    List(Vec<Value>),
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(bytes) => std::str::from_utf8(bytes).ok(),
            Self::List(_) => None,
        }
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Text(bytes) => Some(bytes),
            Self::List(_) => None,
        }
    }

    pub fn list(&self) -> &[Value] {
        match self {
            Self::List(items) => items,
            Self::Text(_) => &[],
        }
    }
}

/// What the server answered: the data lines, and the reason when it said no.
pub struct Answer {
    pub lines: Vec<Vec<Value>>,
    pub refused: Option<String>,
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub struct Connection {
    stream: BufReader<Box<dyn Stream>>,
    commands: u32,
}

/// One line of the server, with its literals apart: a literal is never read as syntax.
type Line = Vec<Piece>;

enum Piece {
    Plain(Vec<u8>),
    Literal(Vec<u8>),
}

impl Connection {
    /// Connects and logs in.
    pub async fn open(config: &ImapConfig) -> Result<Self, Failure> {
        let connect = async {
            Ok::<Box<dyn Stream>, std::io::Error>(match config.loopback_port {
                Some(port) => Box::new(TcpStream::connect(("127.0.0.1", port)).await?),
                None => {
                    let tcp = TcpStream::connect((config.host.as_str(), IMAP_PORT)).await?;
                    let name = ServerName::try_from(config.host.clone()).map_err(std::io::Error::other)?;
                    let tls = tls_config().map_err(std::io::Error::other)?;
                    Box::new(tokio_rustls::TlsConnector::from(Arc::new(tls)).connect(name, tcp).await?)
                }
            })
        };
        let stream = tokio::time::timeout(CONNECT_TIMEOUT, connect)
            .await
            .map_err(|_| Failure::Unreachable)?
            .map_err(|_| Failure::Unreachable)?;
        let mut connection = Self { stream: BufReader::new(stream), commands: 0 };
        if !starts_with(&connection.line(&mut 0).await?, b"* OK") {
            return Err(Failure::Unreachable);
        }
        connection.login(&config.address, &config.password).await?;
        Ok(connection)
    }

    /// The address and the password go base64 encoded, so nothing in them is read as a command. They go when the server
    /// asks for them: not every server takes them on the line of the command (SASL-IR).
    async fn login(&mut self, address: &str, password: &str) -> Result<(), Failure> {
        if !announces(&self.send(&Command::Capability).await?.lines, "AUTH=PLAIN") {
            return Err(Failure::PasswordNotTaken);
        }
        let identity = STANDARD.encode(format!("\0{address}\0{password}"));
        let tag = self.tag();
        self.write(format!("{tag} {LOGIN}\r\n").as_bytes()).await?;
        let answer = self.answer(&tag, vec![(identity.into_bytes(), String::new())]).await?;
        match answer.refused {
            None => Ok(()),
            // Servers have no fixed list. These say "later"; every other refusal is about the account or the password.
            Some(why)
                if ["UNAVAILABLE", "LIMIT", "INUSE", "Too many"].iter().any(|later| why.contains(later)) =>
            {
                Err(Failure::Unreachable)
            }
            Some(_) => Err(Failure::SignInRefused),
        }
    }

    pub async fn send(&mut self, command: &Command<'_>) -> Result<Answer, Failure> {
        let (line, literals) = command.line()?;
        self.exchange(&line, literals).await
    }

    fn tag(&mut self) -> String {
        self.commands += 1;
        format!("a{}", self.commands)
    }

    async fn exchange(&mut self, line: &str, literals: Vec<(Vec<u8>, String)>) -> Result<Answer, Failure> {
        let tag = self.tag();
        self.write(format!("{tag} {line}{}", ending(literals.first())).as_bytes()).await?;
        self.answer(&tag, literals).await
    }

    /// Reads the answer to the command with this tag, and sends each of `parts` when the server asks for it.
    async fn answer(&mut self, tag: &str, parts: Vec<(Vec<u8>, String)>) -> Result<Answer, Failure> {
        let mut parts = parts.into_iter().peekable();
        let mut size = 0;
        let mut lines = Vec::new();
        loop {
            let line = self.line(&mut size).await?;
            if starts_with(&line, b"+") {
                // The server waits for the next part, or, after a refused login, for an empty line.
                let (mut next, after) = parts.next().unwrap_or_default();
                next.extend(format!("{after}{}", ending(parts.peek())).bytes());
                self.write(&next).await?;
            } else if starts_with(&line, b"* BYE") {
                return Err(Failure::Unreachable);
            } else if starts_with(&line, b"*") {
                if let Some(data) = data(line)? {
                    lines.push(data);
                }
            } else {
                let text: Vec<u8> =
                    line.into_iter().flat_map(|(Piece::Plain(b) | Piece::Literal(b))| b).collect();
                let text = String::from_utf8_lossy(&text).to_string();
                let status = text.strip_prefix(&format!("{tag} ")).ok_or(Failure::Unusable)?;
                return match status.split_once(' ').unwrap_or((status, "")) {
                    ("OK", _) => Ok(Answer { lines, refused: None }),
                    ("NO", why) => Ok(Answer { lines, refused: Some(why.to_string()) }),
                    _ => Err(Failure::Unusable),
                };
            }
        }
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        self.stream.write_all(bytes).await.map_err(|_| Failure::Unreachable)?;
        self.stream.flush().await.map_err(|_| Failure::Unreachable)
    }

    /// Reads one line with its literals. `size` counts the bytes of the whole answer.
    async fn line(&mut self, size: &mut usize) -> Result<Line, Failure> {
        let mut pieces = Vec::new();
        loop {
            let mut plain = Vec::new();
            let left = MAX_ANSWER_BYTES - *size;
            (&mut self.stream)
                .take(left as u64)
                .read_until(b'\n', &mut plain)
                .await
                .map_err(|_| Failure::Unreachable)?;
            *size += plain.len();
            if !plain.ends_with(b"\n") {
                return Err(if *size >= MAX_ANSWER_BYTES { Failure::Unusable } else { Failure::Unreachable });
            }
            plain.pop();
            if plain.ends_with(b"\r") {
                plain.pop();
            }
            let Some(length) = announced_literal(&plain) else {
                pieces.push(Piece::Plain(plain));
                return Ok(pieces);
            };
            if length > MAX_ANSWER_BYTES - *size {
                return Err(Failure::Unusable);
            }
            plain.truncate(plain.iter().rposition(|b| *b == b'{').unwrap_or_default());
            pieces.push(Piece::Plain(plain));
            let mut literal = vec![0; length];
            self.stream.read_exact(&mut literal).await.map_err(|_| Failure::Unreachable)?;
            *size += length;
            pieces.push(Piece::Literal(literal));
        }
    }
}

/// The end of a line before `next`: the server asks for a literal once it read the line up to its length.
fn ending(next: Option<&(Vec<u8>, String)>) -> String {
    match next {
        Some((literal, _)) => format!(" {{{}}}\r\n", literal.len()),
        None => "\r\n".to_string(),
    }
}

/// Whether the answer to `Capability` names this one.
pub fn announces(capabilities: &[Vec<Value>], name: &str) -> bool {
    capabilities
        .iter()
        .filter(|line| line.first().and_then(Value::text) == Some("CAPABILITY"))
        .flatten()
        .filter_map(Value::text)
        .any(|own| own.eq_ignore_ascii_case(name))
}

fn tls_config() -> Result<ClientConfig, rustls::Error> {
    Ok(ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_platform_verifier()?
        .with_no_client_auth())
}

fn starts_with(line: &Line, prefix: &[u8]) -> bool {
    matches!(line.first(), Some(Piece::Plain(bytes)) if bytes.starts_with(prefix))
}

/// The length of the literal a line that ends with `{n}` announces.
fn announced_literal(line: &[u8]) -> Option<usize> {
    let open = line.iter().rposition(|b| *b == b'{')?;
    std::str::from_utf8(line[open + 1..].strip_suffix(b"}")?).ok()?.parse().ok()
}

/// The values of a FETCH, LIST, SEARCH or CAPABILITY line, without its `*`. None for every other line, which nothing reads.
fn data(line: Line) -> Result<Option<Vec<Value>>, Failure> {
    let Some(Piece::Plain(first)) = line.first() else { return Ok(None) };
    let start = String::from_utf8_lossy(&first[..first.len().min(40)]).to_string();
    let mut words = start.split(' ').skip(1);
    let (first, second) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    if !["LIST", "SEARCH", "CAPABILITY"].contains(&first) && second != "FETCH" {
        return Ok(None);
    }
    let mut open: Vec<Vec<Value>> = vec![Vec::new()];
    for piece in line {
        match piece {
            Piece::Literal(bytes) => open.last_mut().ok_or(Failure::Unusable)?.push(Value::Text(bytes)),
            Piece::Plain(bytes) => read_plain(&bytes, &mut open)?,
        }
    }
    let values = open.pop().filter(|_| open.is_empty()).ok_or(Failure::Unusable)?;
    Ok(Some(values.into_iter().skip(1).collect()))
}

fn read_plain(bytes: &[u8], open: &mut Vec<Vec<Value>>) -> Result<(), Failure> {
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b' ' => at += 1,
            b'(' if open.len() < MAX_DEPTH => {
                open.push(Vec::new());
                at += 1;
            }
            b')' if open.len() > 1 => {
                let list = open.pop().ok_or(Failure::Unusable)?;
                open.last_mut().ok_or(Failure::Unusable)?.push(Value::List(list));
                at += 1;
            }
            b'(' | b')' => return Err(Failure::Unusable),
            b'"' => {
                let mut text = Vec::new();
                at += 1;
                loop {
                    match bytes.get(at) {
                        Some(b'"') => break,
                        Some(b'\\') => {
                            at += 1;
                            text.push(*bytes.get(at).ok_or(Failure::Unusable)?);
                        }
                        Some(byte) => text.push(*byte),
                        None => return Err(Failure::Unusable),
                    }
                    at += 1;
                }
                at += 1;
                open.last_mut().ok_or(Failure::Unusable)?.push(Value::Text(text));
            }
            _ => {
                let length =
                    bytes[at..].iter().position(|b| b" ()\"".contains(b)).unwrap_or(bytes.len() - at);
                open.last_mut().ok_or(Failure::Unusable)?.push(Value::Text(bytes[at..at + length].to_vec()));
                at += length;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(command: &Command<'_>) -> String {
        command.line().unwrap().0
    }

    #[test]
    fn a_name_cannot_end_its_string_or_its_line_and_a_search_is_a_literal() {
        let folder = "a\" b\\";
        assert_eq!(line(&Command::Open { folder, write: false }), r#"EXAMINE "a\" b\\""#);
        for folder in ["a\r\na2 LOGOUT", "caf\u{e9}", "\0", ""] {
            assert!(Command::Open { folder, write: true }.line().is_err());
            assert!(Command::CreateLabel(folder).line().is_err());
            assert!(Command::MoveTo { uid: 1, folder }.line().is_err());
            let labels = [folder.to_string()];
            assert!(Command::StoreLabels { uid: 1, add: true, labels: &labels }.line().is_err());
        }
        let search = Command::Search("x\r\na2 LOGOUT");
        assert_eq!(search.line().unwrap().1, [(b"x\r\na2 LOGOUT".to_vec(), String::new())]);
        assert!(!line(&search).contains("LOGOUT"));
        assert!(Command::PlainSearch(&[vec![Key::Text("x\r\na2 LOGOUT".into())]]).line().is_err());
    }

    #[test]
    fn an_answer_is_read_into_values_and_a_literal_is_never_syntax() {
        let read = |pieces| data(pieces).unwrap().unwrap();
        let text = |text: &str| Value::Text(text.as_bytes().to_vec());
        let fetch = read(vec![
            Piece::Plain(br#"* 7 FETCH (UID 9 X-GM-LABELS (\Inbox "\\Sent" "a \"b\"") BODY[]<0> "#.to_vec()),
            Piece::Literal(b") * BYE (".to_vec()),
            Piece::Plain(b")".to_vec()),
        ]);
        assert_eq!(fetch[2].list()[1], text("9"));
        assert_eq!(fetch[2].list()[3], Value::List(vec![text(r"\Inbox"), text(r"\Sent"), text("a \"b\"")]));
        assert_eq!(fetch[2].list()[5], text(") * BYE ("));
        assert!(data(vec![Piece::Plain(b"* OK [X (] \"odd".to_vec())]).unwrap().is_none());
        for broken in ["* LIST (", "* LIST )", "* LIST \"x", &format!("* LIST {}", "(".repeat(100))] {
            assert!(data(vec![Piece::Plain(broken.as_bytes().to_vec())]).is_err(), "{broken}");
        }
    }

    #[test]
    fn a_time_of_the_server_is_read_in_its_zone_and_a_search_names_days() {
        assert_eq!(seconds("17-Jul-1996 02:44:25 -0700"), Some(837_596_665));
        assert_eq!(seconds(" 7-Jul-1996 09:44:25 +0000"), Some(836_732_665));
        for broken in ["", "17-Jul-1996", "17-Foo-1996 02:44:25 -0700", "17-Jul-1996 02:44 -0700", "x y z"] {
            assert_eq!(seconds(broken), None, "{broken}");
        }
        let command = Command::ReceivedOn { from: 837_596_665 - 86_400, before: 837_596_665 + 2 * 86_400 };
        assert_eq!(line(&command), "UID SEARCH SINCE 16-Jul-1996 BEFORE 19-Jul-1996");
    }

    #[test]
    fn the_tls_configuration_checks_certificates_with_the_platforms_verifier() {
        assert!(tls_config().is_ok());
    }
}
