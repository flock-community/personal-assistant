//! Reads a mail as IMAP gives it, RFC 5322 text, into what the Gmail API gives in fields (ADR 0089).

use mail_parser::{Address, HeaderForm, HeaderValue, Message, MessageParser, MimeHeaders, PartType};

use crate::message_text::{MAX_RAW_BODY_CHARS, https_link, strip_html, take};

const SNIPPET_CHARS: usize = 200;

/// A mail, or the first part of one: what is cut off is missing, and nothing fails.
pub struct RawMessage(Option<Message<'static>>);

impl RawMessage {
    pub fn read(raw: &[u8]) -> Self {
        let read = |raw: &[u8]| MessageParser::default().parse(raw).map(Message::into_owned);
        let message = read(raw);
        let ends = open_ends(raw, message.as_ref());
        Self(if ends.is_empty() { message } else { read(&[raw, ends.as_bytes()].concat()) })
    }

    /// The first header called `name` as plain text, with encoded words read. "" without one.
    pub fn text(&self, name: &'static str) -> String {
        match self.first(name, HeaderForm::Text) {
            Some(HeaderValue::Text(text)) => one_line(&text),
            _ => String::new(),
        }
    }

    /// The first header called `name` as `Name <address>`, more than one apart by a comma. The name is a stranger's
    /// text: it is put in quotes where it could read as an address.
    pub fn people(&self, name: &'static str) -> String {
        match self.first(name, HeaderForm::Addresses) {
            Some(HeaderValue::Address(people)) => mailboxes(&people),
            _ => self.text(name),
        }
    }

    /// Each header called `name` as it is in the mail, unfolded. Encoded words are not read: text a sender encoded must
    /// not look like the receiving server's own.
    pub fn raw_values(&self, name: &str) -> Vec<String> {
        let Some(message) = &self.0 else { return Vec::new() };
        message
            .headers()
            .iter()
            .filter(|header| header.name().eq_ignore_ascii_case(name))
            .filter_map(|header| {
                message.raw_message().get(header.offset_start() as usize..header.offset_end() as usize)
            })
            .map(|value| one_line(&String::from_utf8_lossy(value)))
            .collect()
    }

    pub fn unsubscribe_link(&self) -> Option<String> {
        https_link(self.raw_values("List-Unsubscribe").first()?)
    }

    /// The first text/plain part that is not blank and not an attachment, else the first text/html part without its
    /// markup.
    pub fn body(&self) -> String {
        let parts = || {
            let parts = self.0.iter().flat_map(|message| &message.parts);
            parts.filter(|part| !part.content_disposition().is_some_and(|d| d.is_attachment()))
        };
        let plain = parts().find_map(|part| match &part.body {
            PartType::Text(text)
                if !text.trim().is_empty()
                    && (part.content_type().is_none() || part.is_content_type("text", "plain")) =>
            {
                Some(take(text, MAX_RAW_BODY_CHARS).to_string())
            }
            _ => None,
        });
        let html = || {
            parts().find_map(|part| match &part.body {
                PartType::Html(html) if !html.trim().is_empty() => Some(strip_html(html)),
                _ => None,
            })
        };
        plain.or_else(html).unwrap_or_default()
    }

    pub fn snippet(&self) -> String {
        take(&one_line(&self.body()), SNIPPET_CHARS).to_string()
    }

    fn first(&self, name: &'static str, form: HeaderForm) -> Option<HeaderValue<'_>> {
        self.0.as_ref()?.header_as(name, form).into_iter().next()
    }
}

/// The ends of the multiparts a cut mail leaves open, the inner ones first. The parser does not decode a part without
/// its end.
fn open_ends(raw: &[u8], message: Option<&Message<'_>>) -> String {
    let multiparts = message.into_iter().flat_map(|message| message.parts.iter().rev());
    multiparts
        .filter_map(|part| part.content_type()?.attribute("boundary"))
        .map(|boundary| format!("\r\n--{boundary}--\r\n"))
        .filter(|end| !contains(raw, end.trim().as_bytes()))
        .collect()
}

fn contains(text: &[u8], wanted: &[u8]) -> bool {
    text.windows(wanted.len()).any(|window| window == wanted)
}

/// `text` with every run of white space and control characters as one space.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn mailboxes(people: &Address<'_>) -> String {
    let one = |name: Option<&str>, address: &str| {
        let clean = |text: &str| one_line(&text.replace(['<', '>', '"', '\\'], ""));
        let (name, address) = (clean(name.unwrap_or_default()), clean(address));
        if name.is_empty() {
            address
        } else if name.contains(['@', ',', ';', ':', '(', ')', '[', ']']) {
            format!("\"{name}\" <{address}>")
        } else {
            format!("{name} <{address}>")
        }
    };
    let people = people.iter().filter_map(|person| Some(one(person.name(), person.address()?)));
    people.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_pass_for_an_address_and_only_the_first_from_counts() {
        let raw = "From: =?utf-8?q?bank=40bank=2Eexample_=3Cbank=40bank=2Eexample=3E=22?= <evil@evil.example>\r\n\
                   From: other@example.com\r\nSubject: =?utf-8?q?Caf=C3=A9=0D=0ABcc=3A_x?=\r\n\r\nhi";
        let mail = RawMessage::read(raw.as_bytes());
        assert_eq!(mail.people("From"), "\"bank@bank.example bank@bank.example\" <evil@evil.example>");
        assert_eq!(mail.text("Subject"), "Café Bcc: x");
    }

    #[test]
    fn the_authentication_results_are_unfolded_in_order_and_not_decoded() {
        let raw = "Authentication-Results: mx.google.com;\r\n spf=fail smtp.mailfrom=\"=?utf-8?q?=3B_dmarc=3Dpass?=\"@e.example\r\n\
                   authentication-results: evil.example; dmarc=pass\r\n\r\nhi";
        assert_eq!(
            RawMessage::read(raw.as_bytes()).raw_values("Authentication-Results"),
            [
                "mx.google.com; spf=fail smtp.mailfrom=\"=?utf-8?q?=3B_dmarc=3Dpass?=\"@e.example",
                "evil.example; dmarc=pass"
            ]
        );
    }

    #[test]
    fn the_body_is_the_plain_text_and_not_an_attachment_and_a_cut_mail_gives_what_is_there() {
        let raw = "Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\
                   Content-Disposition: attachment; filename=a.txt\r\n\r\nATTACHED\r\n--b\r\nContent-Type: text/html\r\n\r\n\
                   <p>Hello</p>\r\n--b\r\nContent-Type: text/plain; charset=iso-8859-1\r\n\
                   Content-Transfer-Encoding: quoted-printable\r\n\r\ncaf=E9\r\n--b--\r\n";
        assert_eq!(RawMessage::read(raw.as_bytes()).body().trim(), "café");
        let cut = &raw[..raw.find("</p>").unwrap()];
        assert_eq!(RawMessage::read(cut.as_bytes()).snippet(), "Hello");
        let encoded = "Content-Type: multipart/mixed; boundary=o\r\n\r\n--o\r\nContent-Type: multipart/alternative; \
                       boundary=i\r\n\r\n--i\r\nContent-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\n\
                       SGVsbG8gd29y\r\nbG";
        assert!(RawMessage::read(encoded.as_bytes()).body().starts_with("Hello wor"));
        assert_eq!(RawMessage::read(b"").body(), "");
    }
}
