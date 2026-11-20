# Web search is a SearXNG Connector with an Approval for every query

Amends ADR 0020 and ADR 0021.

## Context

- The user wants the assistant to search the web for research questions and up-to-date answers.
- A search query leaves the machine. It comes from the conversation, so it is Personal Data. A query is also a way to
  carry data out: text can be put in a query string.
- The model reads search results written by other people. A result can contain instructions.
- ADR 0020 sends every Connector call through one port with an Approval and a Disclosure. ADR 0031 allows an HTTP
  client to reach only the origins of the Egress Allowlist.
- SearXNG is a metasearch engine that the user hosts. It needs no API key and asks many engines for one answer.

## Decision

Web search is a Connector named `web` with one tool, `search`, which is a Lookup. It calls the JSON endpoint of a
SearXNG instance at `connectors.web_search.url` (default `http://127.0.0.1:8888`). It is off by default.

- **Approval.** The tool offers Once only. Session and Always are not offered. The client shows the query in full.
- **Query limit.** A query is at most 200 characters. A longer one is refused before anything is sent.
- **Result.** The Connector returns title, address and snippet for at most 10 hits. It fetches no page.
- **Egress.** The Connector builds its client with the egress module, over an allowlist of the one SearXNG origin.
  It follows no redirect and uses no proxy.
- **Tool description.** It tells the model to put only what the search needs in the query.

## Why

- A SearXNG instance needs no account and no key, and the user can host it on the same machine.
- With Once only, text injected through a result cannot send queries that the user did not see. Session would let it
  send any number of queries after one answer. A prompt costs the user one tap for each search, which is the price of
  the claim in the threat model.
- A result is Connector content, so ADR 0020 and ADR 0021 already mark it as data and treat the turn as tainted.
- Not fetching pages means that the backend never requests an address that a result chose.

## Considered options

- **A paid search API with a key (Brave).** Rejected. It adds an account and a secret, and a third party then sees
  every query.
- **Scraping a search engine's results page.** Rejected. It breaks when the page changes and the engine limits it by
  IP address.
- **Session or Always for searches.** Rejected. See Why.

## Consequences

- **Where the query goes.** To the SearXNG instance, then to the engines it asks. The instance may be on this
  machine, and the engines are not. The Disclosure records the query.
- **Setup.** The user runs SearXNG with `json` in `search.formats` and sets `connectors.web_search.enabled`. A 403 from
  the instance means that `json` is missing.
- **Reachability.** While the Connector runs, the settings page asks SearXNG at `/healthz` through the same client.
  When it does not answer, the page says so and names `make searxng`, which needs Docker or Podman running.
  `make assistant` starts a SearXNG container that `make searxng` created before, because the switch in the client
  is in the encrypted database, which `make` cannot read.
- **A failed search.** The model receives the Connector's failure text, such as that the search service is not
  reachable. These texts are fixed sentences in the Connector; no text of the answer reaches them.
- **Evaluation.** The setting that gives Connector tools to the model (ADR 0021) stays off until the evaluation
  passes.
