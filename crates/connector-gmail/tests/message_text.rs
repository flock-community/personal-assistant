use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use pa_connector_gmail::message_text::{MAX_RAW_BODY_CHARS, body, strip_html, unsubscribe_link};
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

fn link(value: &str) -> Option<String> {
    unsubscribe_link(&json!({ "headers": [{ "name": "list-unsubscribe", "value": value }] }))
}

/// A host of exactly `len` characters: three labels of 63 and a last one that fills the rest.
fn host_of(len: usize) -> String {
    format!("{0}.{0}.{0}.{1}", "a".repeat(63), "b".repeat(len - 3 * 64))
}

#[test]
fn the_https_entry_of_the_list_unsubscribe_header_is_the_link() {
    assert_eq!(link("<https://news.example/u?id=1>").as_deref(), Some("https://news.example/u?id=1"));
    assert_eq!(
        link("<mailto:off@news.example?subject=x>, <https://news.example/u>").as_deref(),
        Some("https://news.example/u")
    );
    assert_eq!(link("  <https://Bücher.example/u>  ").as_deref(), Some("https://xn--bcher-kva.example/u"));
}

#[test]
fn the_first_https_entry_wins() {
    assert_eq!(
        link("<https://first.example/a>, <https://second.example/b>").as_deref(),
        Some("https://first.example/a")
    );
    assert_eq!(
        unsubscribe_link(&json!({ "headers": [
            { "name": "List-Unsubscribe", "value": "<https://first.example/a>" },
            { "name": "List-Unsubscribe", "value": "<https://second.example/b>" },
        ] }))
        .as_deref(),
        Some("https://first.example/a")
    );
}

#[test]
fn a_mail_without_the_header_or_with_only_mailto_has_no_link() {
    assert_eq!(unsubscribe_link(&json!({ "headers": [] })), None);
    assert_eq!(unsubscribe_link(&json!({})), None);
    assert_eq!(link("<mailto:off@news.example>"), None);
}

#[test]
fn a_value_that_is_not_a_clean_list_of_angle_bracket_entries_has_no_link() {
    for value in [
        "https://news.example/u",
        "<https://news.example/u",
        "https://news.example/u>",
        "(comment) <https://news.example/u>",
        "<https://news.example/u> junk",
        "<https://news.example/u>, junk",
        "",
    ] {
        assert_eq!(link(value), None, "{value:?}");
    }
}

#[test]
fn an_empty_entry_rejects_the_whole_value() {
    assert_eq!(link("<>"), None);
    assert_eq!(link("<>, <https://news.example/u>"), None);
}

#[test]
fn a_bracket_inside_an_entry_rejects_the_whole_value() {
    assert_eq!(link("<https://news.example/>x>"), None);
    assert_eq!(link("<<https://news.example/>, <https://other.example/>"), None);
}

#[test]
fn only_the_https_scheme_written_as_https_slash_slash_counts() {
    for value in
        ["<http://news.example/u>", "<ftp://news.example/u>", "<javascript:alert(1)>", "<//news.example/u>"]
    {
        assert_eq!(link(value), None, "{value:?}");
    }
    assert_eq!(link("<HTTPS://news.example/u>").as_deref(), Some("https://news.example/u"));
}

#[test]
fn a_third_slash_after_the_scheme_has_no_link() {
    assert_eq!(link("<https:///news.example/u>"), None);
    assert_eq!(link("<https:///u>"), None);
}

#[test]
fn a_backslash_has_no_link() {
    assert_eq!(link("<https://news.example\\@evil.example/>"), None);
    assert_eq!(link("<https://news.example/a\\b>"), None);
}

#[test]
fn a_user_name_or_a_password_has_no_link() {
    assert_eq!(link("<https://user@news.example/u>"), None);
    assert_eq!(link("<https://user:pw@news.example/u>"), None);
    assert_eq!(link("<https://:pw@news.example/u>"), None);
    assert_eq!(link("<https://news.example@evil.example/u>"), None);
}

#[test]
fn an_ip_address_as_host_has_no_link() {
    assert_eq!(link("<https://127.0.0.1/u>"), None);
    assert_eq!(link("<https://[::1]/u>"), None);
    assert_eq!(link("<https://2130706433/u>"), None);
}

#[test]
fn a_host_of_one_label_or_below_localhost_has_no_link() {
    assert_eq!(link("<https://intranet/u>"), None);
    assert_eq!(link("<https://localhost/u>"), None);
    assert_eq!(link("<https://localhost./u>"), None);
    assert_eq!(link("<https://app.localhost/u>"), None);
    assert_eq!(link("<https://APP.LOCALHOST/u>"), None);
    assert_eq!(link("<https://localhost.example/u>").as_deref(), Some("https://localhost.example/u"));
}

#[test]
fn a_host_longer_than_253_characters_has_no_link() {
    let (ok, long) = (host_of(253), host_of(254));
    assert_eq!(link(&format!("<https://{ok}/u>")), Some(format!("https://{ok}/u")));
    assert_eq!(link(&format!("<https://{long}/u>")), None);
}

#[test]
fn whitespace_inside_an_entry_has_no_link() {
    assert_eq!(link("<https://news.example/u v>"), None);
    assert_eq!(link("<https://news.example/u\u{a0}v>"), None);
}

#[test]
fn a_control_character_has_no_link() {
    for value in [
        "<https://news.example/u\u{0}>",
        "<https://news.example/u\u{7f}>",
        "<https://news.example/\tu>",
        "<https://news.example/\nu>",
    ] {
        assert_eq!(link(value), None, "{value:?}");
    }
}

#[test]
fn a_folded_value_is_unfolded_before_it_is_read() {
    assert_eq!(
        link("<mailto:off@news.example>,\r\n <https://news.example/u>").as_deref(),
        Some("https://news.example/u")
    );
    assert_eq!(
        link("<mailto:off@news.example>,\r\n\t<https://news.example/u>").as_deref(),
        Some("https://news.example/u")
    );
    assert_eq!(link("<https://news.example/u>\r\n "), link("<https://news.example/u>"));
    // A line break that is not followed by white space is not a fold.
    assert_eq!(link("<https://news.example/\r\nu>"), None);
}

#[test]
fn an_over_long_value_has_no_link() {
    assert_eq!(link(&format!("<https://news.example/{}>", "a".repeat(2_100))), None);
}
