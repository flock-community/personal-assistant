# A Proposal Unsubscribe is the https link of the mail, and the user opens it in the browser

## Context

- A newsletter or a notice carries an unsubscribe link in its `List-Unsubscribe` header. The header is text that the
  sender wrote. A stranger can write any value (ADR 0038).
- The Connector did not return that header before this decision.
- A request from the assistant to the link would tell the sender that the address is read, and it would run on a URL
  that a stranger chose.
- A Mail Inbox Run only reads and proposes (ADR 0074).

## Decision

The `get_message` tool of the Gmail Connector returns `unsubscribe_link`: a string, or null. The Connector parses the
first `List-Unsubscribe` header and unfolds it first (a line break followed by white space becomes one space, RFC 5322).
The link is set only when all of these hold:

- The value has at most 2000 characters and no control character.
- The value is a comma-separated list of `<...>` entries, and nothing else is in it. An entry that has whitespace, a
  second bracket or no brackets makes the whole value invalid.
- The first entry that passes every check below is the link: the scheme `https`, written as `https://` and then a host. Entries with
  another scheme, such as `mailto:`, are skipped.
- The parsed URL has a domain host and no user name or password. An IP address as host is refused. The host has at
  least two labels, is not below `.localhost` and has at most 253 characters.

The value that the Connector returns is the parsed URL, with the host in punycode. The model never writes the link. It
is not in what the model reads: the backend removes `unsubscribe_link` from a `get_message` result before it wraps the
result as Connector content for a chat, so the Session does not store it either.

A Mail Inbox Run Report row has the Proposal `UNSUBSCRIBE` with that link when the mail has one, its verdict is stored
and does not flag the mail, the sender check passed, and the row is not closed as `spam`. A mail without a verdict, a
flagged mail, a mail whose sender check failed or has no result, and a mail with a row closed as spam has no such
Proposal.
The Proposal is not stored and is not applied: it adds no Task, no Approval and no Disclosure.

The client shows the host of the parsed link, cut at its start when it has more than 40 characters, so the end that
names the site stays on screen. It shows the link on every row that has the Proposal, open or closed, as an ordinary
`<a>` with `target="_blank"` and `rel="noopener noreferrer"`, and only when the link parses as https. The assistant makes no request to the link. There
is nothing to undo.

## Why

- The user decides in the browser, where they can see the page, and nothing in the assistant runs on a URL from a
  stranger.
- One parser in the Connector is the only place that reads the header, so the application and the client receive a value
  that is already checked.
- The host that the client shows comes from a parser, so a link such as `https://news.example@evil.example/` cannot
  show the first name.

## Considered options

- **The assistant sends the unsubscribe request, or the `mailto:` mail.** Rejected. It is an act outside the machine on
  the word of a stranger, and a mail is a send (ADR 0074).
- **The model picks the link from the body.** Rejected. Body text is untrusted, and the header is the one place that
  declares the unsubscribe address.
- **Accept `http` links.** Rejected. The page that the user opens would be open to change on the way.

## Consequences

- A mail with only a `mailto:` address, or a header that does not pass the parser, has no Proposal Unsubscribe.
- The link is not a sign that the mail is not spam. The report offers it only after the verdict and a passed sender check.
- The header is read from the mail again each time the report is read. A cached row text keeps the link while a run
  goes.
