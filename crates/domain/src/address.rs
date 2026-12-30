//! The mail addresses the user gave a Relation (ADR 0072), and the mail searches built from them. A
//! mail account other than Gmail takes a part of Gmail's search words (`imap_query.rs` of the Connector): a search here uses
//! only those. An address is not a
//! Fact: it never reaches the model, Recall or the Notebook.

use std::sync::LazyLock;

use regex::Regex;

use crate::mail::{AuthResult, mail_auth};

// Only characters that cannot end a Gmail search term or start an operator, so an address stays one term.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9._%+-]+@[a-z0-9-]+(\.[a-z0-9-]+)+$").expect("valid pattern"));
static SENDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?s)(.*?)\s*<([^<>]+)>$").expect("valid pattern"));

/// The address in lower case, or None when it is not one this backend stores.
pub fn mail_address(text: &str) -> Option<String> {
    let address = text.trim().to_lowercase();
    (address.len() <= 254 && ADDRESS.is_match(&address)).then_some(address)
}

/// The address of a `From` header, by the rule of the Mail tab's `parseSender`: the part between `<` and `>`, or the
/// whole header when it is a bare address. The display name is never read.
pub fn sender_address(from: &str) -> Option<String> {
    let text = from.trim();
    match SENDER.captures(text) {
        Some(parts) => mail_address(&parts[2]),
        None => mail_address(text),
    }
}

/// The sender's address when Gmail's own `Authentication-Results` header says DMARC passed for its domain, else None.
/// A forged `From` must not show a known person's name and page (ADR 0072). [`mail_auth`] reads only the topmost
/// header, the one Gmail added.
pub fn verified_sender(from: &str, authentication_results: &[String]) -> Option<String> {
    let auth = mail_auth(authentication_results);
    let address = sender_address(from)?;
    let domain = address.rsplit('@').next()?;
    let aligned = auth.domain.as_deref().is_none_or(|checked| checked.eq_ignore_ascii_case(domain));
    (auth.result == AuthResult::Pass && aligned).then_some(address)
}

/// A search for the mail from or to any of the addresses. Each address passed [`mail_address`].
pub fn mail_query(addresses: &[String]) -> String {
    addresses.iter().map(|a| format!("from:{a} OR to:{a}")).collect::<Vec<_>>().join(" OR ")
}

/// A search for the text as one phrase: its own quotes go, so an operator in it stays text.
pub fn phrase_query(text: &str) -> String {
    format!("\"{}\"", text.replace('"', ""))
}
