//! Reads the text of the documents the user attaches (ADR 0044): a PDF with pdf-extract, a Word document from the
//! XML of its body. Both run on the bytes in memory; nothing leaves the process.

use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};

use pa_application::port::outbound::DocumentReader;
use pa_domain::attachment::DocumentFormat;

/// The most bytes of a Word document's body that are read: a small file can unpack to far more.
const MAX_DOCX_XML: u64 = 64 * 1024 * 1024;

pub struct DocumentText;

impl DocumentReader for DocumentText {
    fn text(&self, format: DocumentFormat, bytes: &[u8]) -> Option<String> {
        // A malformed file can make a parser panic; it is a file without readable text, not a failed upload.
        let text = catch_unwind(AssertUnwindSafe(|| match format {
            DocumentFormat::Pdf => pdf_extract::extract_text_from_mem(bytes).ok(),
            DocumentFormat::Docx => docx_text(bytes),
        }))
        .ok()
        .flatten()?;
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

fn docx_text(bytes: &[u8]) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut xml = String::new();
    archive.by_name("word/document.xml").ok()?.take(MAX_DOCX_XML).read_to_string(&mut xml).ok()?;
    Some(xml_text(&xml))
}

/// The text of WordprocessingML: a paragraph or a break ends a line, a tab is a tab, every other tag is dropped.
fn xml_text(xml: &str) -> String {
    let mut text = String::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        text.push_str(&unescape(&rest[..start]));
        let Some(end) = rest[start..].find('>') else { break };
        let tag = &rest[start + 1..start + end];
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or_default();
        match name {
            "w:p" if tag.starts_with('/') => text.push('\n'),
            "w:br" | "w:cr" => text.push('\n'),
            "w:tab" => text.push('\t'),
            _ => {}
        }
        rest = &rest[start + end + 1..];
    }
    text
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::xml_text;

    #[test]
    fn paragraphs_breaks_and_entities_become_text() {
        let xml = r#"<w:document><w:body><w:p><w:r><w:t>Fish &amp; chips</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>&#233;t&#xE9;</w:t></w:r></w:p></w:body></w:document>"#;

        assert_eq!(xml_text(xml), "Fish & chips\na\tb\nété\n");
    }
}
