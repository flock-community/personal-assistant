//! The Atlassian Document Format of a description, to and from plain text.

use serde_json::{Value, json};

/// Blank lines separate paragraphs; a single line break becomes a hard break.
pub fn from_text(text: &str) -> Value {
    let text = text.replace("\r\n", "\n");
    let paragraphs: Vec<Value> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .map(|block| {
            let mut content = Vec::new();
            for (index, line) in block.split('\n').enumerate() {
                if index > 0 {
                    content.push(json!({ "type": "hardBreak" }));
                }
                content.push(json!({ "type": "text", "text": line }));
            }
            json!({ "type": "paragraph", "content": content })
        })
        .collect();
    json!({ "type": "doc", "version": 1, "content": paragraphs })
}

/// The readable text of a document. What has no text, such as an image, is left out.
pub fn to_text(doc: &Value) -> String {
    blocks(doc).join("\n\n").trim().to_string()
}

/// Whether writing the document's text back gives the same document, so that a write of new text loses nothing.
pub fn is_plain(doc: &Value) -> bool {
    doc.is_null() || bare(doc) == bare(&from_text(&to_text(doc)))
}

/// The document without what the editor adds and nobody wrote: `localId` attributes and empty paragraphs.
fn bare(node: &Value) -> Value {
    let mut node = node.clone();
    if let Some(attrs) = node.get_mut("attrs").and_then(Value::as_object_mut) {
        attrs.remove("localId");
        if attrs.is_empty() {
            node.as_object_mut().expect("a node with attrs").remove("attrs");
        }
    }
    let content: Vec<Value> =
        children(&node).iter().map(bare).filter(|child| *child != json!({ "type": "paragraph" })).collect();
    if let Some(fields) = node.as_object_mut() {
        fields.remove("content");
        if !content.is_empty() {
            fields.insert("content".into(), content.into());
        }
    }
    node
}

fn children(node: &Value) -> &[Value] {
    node["content"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn blocks(node: &Value) -> Vec<String> {
    let text = match node["type"].as_str() {
        Some("paragraph" | "heading" | "codeBlock" | "taskItem" | "decisionItem") => {
            children(node).iter().map(inline).collect()
        }
        Some(kind @ ("bulletList" | "orderedList")) => children(node)
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let marker = if kind == "bulletList" { "-".into() } else { format!("{}.", index + 1) };
                format!("{marker} {}", blocks(item).join("\n"))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return children(node).iter().flat_map(blocks).collect(),
    };
    if text.trim().is_empty() { Vec::new() } else { vec![text] }
}

fn inline(node: &Value) -> String {
    let attribute = |name: &str| node["attrs"][name].as_str();
    match node["type"].as_str() {
        Some("text") => node["text"].as_str().unwrap_or_default().into(),
        Some("hardBreak") => "\n".into(),
        // A mention and an emoji have a text, a link card has an address.
        _ => attribute("text").or(attribute("url")).unwrap_or_default().into(),
    }
}
