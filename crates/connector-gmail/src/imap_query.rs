//! What a mail account at an IMAP server can be searched for: a part of Gmail's search words, as the user, the model and
//! the backend's own links write them. A query is read whole or refused; nothing in it is left out in silence.

use std::sync::LazyLock;

use regex::Regex;

use crate::imap_connection::Key;
use crate::imap_plain::{DAY, Place};

/// Where a search without `in:` looks.
const EVERYWHERE: [Place; 3] = [Place::Inbox, Place::Archive, Place::Sent];

static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new("^([A-Za-z_]+):").expect("a valid pattern"));
static DAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new("^([0-9]{1,5})d$").expect("a valid pattern"));

#[derive(Debug, PartialEq)]
pub(crate) struct Search {
    pub(crate) places: Vec<Place>,
    /// A mail matches one key of each group.
    pub(crate) keys: Vec<Vec<Key>>,
}

/// None for a query with a term this account does not take. `address` is what `me` stands for.
pub(crate) fn read(query: &str, address: &str, now: i64) -> Option<Search> {
    let query: String = query.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut place = None;
    let mut keys: Vec<Vec<Key>> = Vec::new();
    // Whether an OR can follow, and whether one was read that still needs its second term.
    let (mut can_join, mut joining) = (false, false);
    let mut rest = query.trim_start();
    while !rest.is_empty() {
        let term = Term::read(rest)?;
        rest = term.rest.trim_start();
        if term.name.is_none() && !term.quoted && term.value == "OR" {
            if !can_join {
                return None;
            }
            (can_join, joining) = (false, true);
            continue;
        }
        if term.name.as_deref() == Some("in") {
            if joining || place.is_some() {
                return None;
            }
            place = Some(folder(term.value)?);
            can_join = false;
            continue;
        }
        let key = term.key(address, now)?;
        match keys.last_mut() {
            Some(group) if joining => group.push(key),
            _ => keys.push(vec![key]),
        }
        (can_join, joining) = (true, false);
    }
    (!joining).then(|| Search { places: place.map_or(EVERYWHERE.to_vec(), |place| vec![place]), keys })
}

fn folder(name: &str) -> Option<Place> {
    Some(match name.to_ascii_lowercase().as_str() {
        "inbox" => Place::Inbox,
        "sent" => Place::Sent,
        "archive" => Place::Archive,
        "spam" => Place::Junk,
        "trash" => Place::Bin,
        _ => return None,
    })
}

/// `name:value` or a bare value, with the value in quotes or up to the next space.
struct Term<'a> {
    name: Option<String>,
    value: &'a str,
    quoted: bool,
    rest: &'a str,
}

impl<'a> Term<'a> {
    fn read(text: &'a str) -> Option<Self> {
        let named = NAME.captures(text);
        let name = named.as_ref().map(|found| found[1].to_ascii_lowercase());
        let text = &text[named.map_or(0, |found| found[0].len())..];
        let (value, quoted, rest) = match text.strip_prefix('"') {
            Some(text) => {
                let (value, rest) = text.split_once('"')?;
                (value.trim(), true, rest)
            }
            None => {
                let (value, rest) = text.split_at(text.find(char::is_whitespace).unwrap_or(text.len()));
                // Gmail reads these as more than text, so they are not searched for as text here.
                if value.starts_with('-') || value.contains(['"', '(', ')', '{', '}']) {
                    return None;
                }
                (value, false, rest)
            }
        };
        (!value.is_empty()).then_some(Self { name, value, quoted, rest })
    }

    fn key(&self, address: &str, now: i64) -> Option<Key> {
        let text = || self.value.to_string();
        let person = || if self.value.eq_ignore_ascii_case("me") { address.to_string() } else { text() };
        let ago = || {
            let days: i64 = DAYS.captures(self.value)?[1].parse().ok()?;
            Some((now - days * DAY).max(0))
        };
        Some(match (self.name.as_deref(), self.value) {
            (None, "AND") if !self.quoted => return None,
            (None, _) => Key::Text(text()),
            (Some("from"), _) => Key::From(person()),
            (Some("to"), _) => Key::To(person()),
            (Some("subject"), _) => Key::Subject(text()),
            (Some("is"), "unread") => Key::Unread,
            (Some("is"), "read") => Key::Read,
            (Some("newer_than"), _) => Key::Since(ago()?),
            (Some("older_than"), _) => Key::Before(ago()?),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn keys(query: &str) -> Vec<Vec<Key>> {
        read(query, "me@example.org", NOW).unwrap_or_else(|| panic!("{query}")).keys
    }

    fn text(text: &str) -> Key {
        Key::Text(text.into())
    }

    /// `test.search-terms`
    #[test]
    fn each_term_is_read_and_terms_next_to_each_other_all_count() {
        for (query, key) in [
            ("from:anna@example.com", Key::From("anna@example.com".into())),
            ("FROM:\"Anna Bakker\"", Key::From("Anna Bakker".into())),
            ("to:me", Key::To("me@example.org".into())),
            ("subject:invoice", Key::Subject("invoice".into())),
            ("is:unread", Key::Unread),
            ("is:read", Key::Read),
            ("newer_than:7d", Key::Since(NOW - 7 * DAY)),
            ("older_than:30d", Key::Before(NOW - 30 * DAY)),
            ("older_than:99999d", Key::Before(0)),
            ("caf\u{e9}", text("caf\u{e9}")),
            ("10:30", text("10:30")),
        ] {
            assert_eq!(keys(query), [[key]], "{query}");
        }
        assert_eq!(
            keys("invoice \"due on Friday\" from:anna"),
            [[text("invoice")], [text("due on Friday")], [Key::From("anna".into())]]
        );
        assert!(keys("in:inbox").is_empty());
    }

    #[test]
    fn or_joins_the_terms_beside_it_as_the_search_for_a_persons_mail_does() {
        let (from, to) = (|a: &str| Key::From(a.into()), |a: &str| Key::To(a.into()));
        assert_eq!(
            keys("from:a@x.nl OR to:a@x.nl OR from:b@y.nl OR to:b@y.nl"),
            [[from("a@x.nl"), to("a@x.nl"), from("b@y.nl"), to("b@y.nl")]]
        );
        assert_eq!(keys("a b OR c d"), [vec![text("a")], vec![text("b"), text("c")], vec![text("d")]]);
        assert_eq!(keys("\"from:x OR y\""), [[text("from:x OR y")]]);
        assert_eq!(keys("a or b"), [[text("a")], [text("or")], [text("b")]]);
    }

    #[test]
    fn a_search_looks_in_the_folder_it_names_and_else_in_the_inbox_the_archive_and_sent() {
        let places = |query: &str| read(query, "", NOW).unwrap().places;
        assert!(places("anna") == EVERYWHERE);
        for (query, place) in [
            ("in:inbox", Place::Inbox),
            ("anna in:sent", Place::Sent),
            ("in:Archive anna", Place::Archive),
            ("in:spam", Place::Junk),
            ("is:unread in:trash", Place::Bin),
        ] {
            assert!(places(query) == [place], "{query}");
        }
    }

    #[test]
    fn a_query_with_a_term_that_is_not_taken_is_refused_whole() {
        for query in [
            "has:attachment",
            "anna label:x",
            "is:starred",
            "in:anywhere",
            "in:inbox in:sent",
            "newer_than:2m",
            "newer_than:+2d",
            "newer_than:d",
            "from:",
            "from: anna",
            "-anna",
            "from:-anna",
            "(a b)",
            "{a b}",
            "a AND b",
            "OR a",
            "a OR",
            "a OR OR b",
            "a OR in:sent",
            "in:sent OR a",
            "\"open",
            "\"\"",
            "a\"b",
            "https:x",
        ] {
            assert!(read(query, "", NOW).is_none(), "{query}");
        }
    }

    #[test]
    fn a_line_break_ends_a_word_and_not_more() {
        assert_eq!(keys("x\r\na9 LOGOUT"), [[text("x")], [text("a9")], [text("LOGOUT")]]);
        assert_eq!(keys("\"x\r\na9 LOGOUT\""), [[text("x  a9 LOGOUT")]]);
        assert_eq!(keys("a\\b"), [[text("a\\b")]]);
    }
}
