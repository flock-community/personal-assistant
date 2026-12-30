use pa_domain::address::{mail_address, mail_query, phrase_query, sender_address, verified_sender};

#[test]
fn the_sender_address_is_read_from_the_from_header_by_the_rule_of_the_mail_tab() {
    // The samples of parseSender in client/src/ui/mail.test.ts.
    assert_eq!(sender_address(r#""Vries, Anna" <anna@example.com>"#).as_deref(), Some("anna@example.com"));
    assert_eq!(sender_address("Anna <anna@example.com>").as_deref(), Some("anna@example.com"));
    assert_eq!(sender_address("<anna@example.com>").as_deref(), Some("anna@example.com"));
    assert_eq!(sender_address("anna@example.com").as_deref(), Some("anna@example.com"));
    assert_eq!(sender_address("Google"), None);
}

#[test]
fn the_display_name_never_gives_the_address() {
    assert_eq!(
        sender_address("anna@example.com <evil@attacker.test>").as_deref(),
        Some("evil@attacker.test")
    );
    assert_eq!(sender_address("Anna Example"), None);
}

#[test]
fn an_address_is_lower_cased_and_refused_when_it_could_change_a_gmail_search() {
    assert_eq!(
        mail_address("  Anna.de-Vries+work@Example.COM ").as_deref(),
        Some("anna.de-vries+work@example.com")
    );
    for refused in [
        "",
        "anna",
        "anna@",
        "@example.com",
        "anna@example",
        "anna@@example.com",
        "anna smit@example.com",
        "anna@example.com OR from:x@y.nl",
        "\"anna\"@example.com",
        "anna@example.com)",
        "{anna@example.com}",
        "anna@exa_mple.com",
    ] {
        assert_eq!(mail_address(refused), None, "{refused}");
    }
    assert_eq!(mail_address(&format!("{}@example.com", "a".repeat(250))), None);
}

#[test]
fn the_mail_of_a_person_is_a_search_for_mail_from_or_to_each_of_their_addresses() {
    assert_eq!(
        mail_query(&["anna@example.com".into(), "a.smit@work.nl".into()]),
        "from:anna@example.com OR to:anna@example.com OR from:a.smit@work.nl OR to:a.smit@work.nl"
    );
}

#[test]
fn a_title_is_searched_as_one_quoted_phrase_without_its_own_quotes() {
    assert_eq!(phrase_query("Move to Utrecht"), "\"Move to Utrecht\"");
    assert_eq!(phrase_query("from:x OR \"y\""), "\"from:x OR y\"");
}

fn headers(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

#[test]
fn a_sender_is_verified_only_when_gmails_own_header_says_dmarc_pass() {
    let from = "Anna <anna@example.com>";
    let pass = "mx.google.com; dkim=pass; spf=pass; dmarc=pass (p=NONE) header.from=example.com";

    assert_eq!(verified_sender(from, &headers(&[pass])).as_deref(), Some("anna@example.com"));
    for unverified in [
        headers(&["mx.google.com; dmarc=fail (p=REJECT) header.from=example.com"]),
        headers(&["mx.google.com; spf=pass smtp.mailfrom=example.com; dkim=pass header.i=@example.com"]),
        headers(&["mx.google.com; dmarc=none header.from=example.com"]),
        headers(&[]),
    ] {
        assert_eq!(verified_sender(from, &unverified), None, "{unverified:?}");
    }
}

#[test]
fn a_header_the_sender_wrote_never_verifies_the_sender() {
    let from = "Anna <anna@example.com>";
    // Gmail adds its header on top; the second one came with the mail.
    let forged = headers(&[
        "mx.google.com; spf=fail smtp.mailfrom=attacker.test; dmarc=fail header.from=example.com",
        "mx.google.com; dmarc=pass header.from=example.com",
    ]);
    assert_eq!(verified_sender(from, &forged), None);
    assert_eq!(verified_sender(from, &headers(&["evil.test; dmarc=pass header.from=example.com"])), None);
    assert_eq!(
        verified_sender(from, &headers(&["mx.google.com; dmarc=pass header.from=attacker.test"])),
        None,
        "DMARC passed for another domain than the sender's"
    );
}

#[test]
fn a_dmarc_pass_without_a_header_from_domain_verifies_the_sender() {
    let pass = headers(&["mx.google.com; dkim=pass; spf=pass; dmarc=pass (p=NONE)"]);

    assert_eq!(verified_sender("Anna <anna@example.com>", &pass).as_deref(), Some("anna@example.com"));
}

#[test]
fn the_domain_dmarc_passed_for_is_compared_ignoring_case() {
    let pass = headers(&["mx.google.com; dmarc=pass header.from=Example.COM"]);

    assert_eq!(verified_sender("Anna <Anna@EXAMPLE.com>", &pass).as_deref(), Some("anna@example.com"));
}
