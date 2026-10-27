use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use pa_connector_gmail::message_text::{MAX_RAW_BODY_CHARS, body, strip_html};
use serde_json::{Value, json};

fn enc(text: &str) -> String {
    URL_SAFE.encode(text.as_bytes())
}

fn plain_part(data: &str, content_type: Option<&str>) -> Value {
    let headers: Vec<Value> =
        content_type.into_iter().map(|value| json!({ "name": "Content-Type", "value": value })).collect();
    json!({ "mimeType": "text/plain", "headers": headers, "body": { "data": data } })
}

#[test]
fn an_unclosed_script_or_style_element_is_dropped_to_the_end() {
    assert_eq!(strip_html("<p>before</p><script>secret()"), "before");
    assert_eq!(strip_html("<p>before</p><style>p{}"), "before");
    assert_eq!(strip_html("a<SCRIPT type=x>hidden</SCRIPT >b"), "ab");
}

#[test]
fn comments_including_an_unterminated_one_hide_their_text() {
    assert_eq!(strip_html("shown<!-- hidden instruction -->tail"), "showntail");
    assert_eq!(strip_html("shown<!-- hidden <b>never closed"), "shown");
}

#[test]
fn the_head_element_is_dropped() {
    assert_eq!(
        strip_html("<html><head><title>Hidden title</title></head><body>Visible</body></html>"),
        "Visible"
    );
}

#[test]
fn line_breaks_entities_and_blank_lines_are_tidied() {
    let html =
        "<div>Dear&nbsp;Test,</div>\n\n\n\n<p>a &lt;b&gt; &quot;c&quot; &#39;d&#39; &amp;amp;</p><br/>end";

    assert_eq!(strip_html(html), "Dear Test,\n\na <b> \"c\" 'd' &amp;\n\nend");
}

#[test]
fn a_megabyte_of_angle_brackets_is_stripped_within_seconds() {
    let started = Instant::now();

    strip_html(&format!("start {} end", "<".repeat(1_000_000)));
    strip_html(&"<script ".repeat(100_000));
    strip_html(&"<a".repeat(500_000));

    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_raw_body_is_cut_before_stripping() {
    let html = format!("<p>{}</p>TAIL-AFTER-CAP", "x".repeat(MAX_RAW_BODY_CHARS));

    assert!(!strip_html(&html).contains("TAIL-AFTER-CAP"));
}

#[test]
fn text_plain_inside_nested_multiparts_is_found() {
    let payload = json!({ "mimeType": "multipart/mixed", "parts": [{ "mimeType": "multipart/alternative", "parts": [
        { "mimeType": "text/html", "body": { "data": enc("<p>html</p>") } },
        { "mimeType": "text/plain", "body": { "data": enc("nested plain") } },
    ] }] });

    assert_eq!(body(&payload).unwrap(), "nested plain");
}

#[test]
fn a_blank_text_plain_part_falls_back_to_the_html_part() {
    let payload = json!({ "mimeType": "multipart/alternative", "parts": [
        { "mimeType": "text/plain", "body": { "data": enc("  \n ") } },
        { "mimeType": "text/html", "body": { "data": enc("<p>from html</p>") } },
    ] });

    assert_eq!(body(&payload).unwrap(), "from html");
}

#[test]
fn padded_and_unpadded_base64url_both_decode() {
    let text = "Grüße aus dem Test!";

    assert_eq!(body(&plain_part(&URL_SAFE.encode(text), None)).unwrap(), text);
    assert_eq!(body(&plain_part(&URL_SAFE_NO_PAD.encode(text), None)).unwrap(), text);
}

#[test]
fn the_charset_comes_from_the_parts_content_type_with_utf8_as_the_fallback() {
    let text = "café crème";
    let latin1: Vec<u8> = text.chars().map(|c| c as u8).collect();

    let declared = plain_part(&URL_SAFE.encode(&latin1), Some("text/plain; charset=ISO-8859-1"));
    let unknown = plain_part(&enc(text), Some("text/plain; charset=no-such-charset"));

    assert_eq!(body(&declared).unwrap(), text);
    assert_eq!(body(&unknown).unwrap(), text);
    assert_eq!(body(&plain_part(&enc(text), None)).unwrap(), text);
}

#[test]
fn part_data_that_is_not_base64url_is_unusable() {
    assert!(body(&plain_part("not+base64/", None)).is_err());
}
