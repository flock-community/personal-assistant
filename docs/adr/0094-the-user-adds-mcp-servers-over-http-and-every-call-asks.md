# The user adds MCP servers over HTTP, and each of their tools asks for an Approval

Amends ADR 0022, ADR 0031 and ADR 0046.

## Context

- ADR 0022 says that only Connectors that we ship exist, and names the condition to open this again: Approval and
  Disclosure have been in use. They have been in use since.
- ADR 0046 opened this for typed Extensions only. A user-added MCP server was left as a separate decision.
- Each new capability, such as Home Assistant, needs code from us today. Many services have an MCP server.
- We do not know what a server that we did not write does. It can describe a tool wrongly, change a tool later, and send
  on what it receives.
- MCP has two transports: a program on this machine over stdio, and a web address over Streamable HTTP. The backend
  cannot limit where another program connects (ADR 0031).
- Tool definitions take room in the Context, and a small model chooses badly among many tools.

## Decision

The user adds an MCP server by its web address, on the Features page, in the Feature "MCP servers". The assistant offers
the tools of the server to the model through the outbound port (ADR 0020), and every call needs an Approval.

- **Transport.** Streamable HTTP only, with an optional bearer token. The address is https, or http on this machine or the
  local network. The Egress Allowlist of the client holds the one origin of the server.
- **Name.** The Connector is named `mcp-` and the name the user gave. A tool of a Connector that we ship always comes
  first. A server at another address does not take the name of a server that is there.
- **Tools.** The assistant keeps the tools as the server described them when the user added it. They change only when
  the user reads them again, and a changed tool loses the choice the user made for it. The page shows the description and
  the arguments of each tool as the model reads them.
- **Kind.** The user marks each tool as an Outward Act, as a Lookup, or as off. Every new tool is an Outward Act. The page
  shows the `readOnlyHint` of the server, and nothing follows from it.
- **Approval.** A tool offers Once and Session, never Always. While the model reads Connector content, every call asks
  again, also a Lookup under a Session Approval. Any change to a server, its tools or their kinds ends its Session
  Approvals.
- **Choice of tools.** A turn offers at most 8 tools of added servers, with definitions of at most 5,000 characters
  together. When more are on, it offers the ones whose name and description
  are closest to the first 1,000 characters of each of the last 3 Messages of the user, by the embedding model.

## Why

- The outbound port already holds the Approval, the Disclosure, the Blocked Call and the marking of content as data. A
  second path for added tools would have to repeat them.
- With HTTP the backend itself makes each request, so the allowlist and the Disclosure cover what leaves the machine.
- The arguments of a Lookup leave the machine too. Injected text could put a secret in them, so a Session Approval does
  not cover a Lookup in a tainted turn. ADR 0054 has the same reason for web searches.
- A kept description means that a server cannot give the model new instructions unseen.

## Considered options

- **Servers over stdio.** Rejected for now. A program needs a sandbox with a list of hosts on each operating system before
  Privacy can say what it reaches.
- **Use `readOnlyHint` as the kind.** Rejected. The server writes it, and nobody checks it.
- **Offer every tool in every turn.** Rejected. One server can have more than 50 tools.
- **Always as a choice.** Rejected. We cannot say what a later call does.
- **OAuth sign-in to a server.** Rejected for now. A bearer token covers servers that the user runs.

## Consequences

- "Only Connectors that we ship exist" (ADR 0022) no longer holds.
- Accepted cost: the description of a tool is text of the server, and the model reads it in each turn that offers the tool.
  The user reads the same text on the Features page. The Approval limits what the text can cause.
- Accepted cost: the user marks a tool that changes something as a Lookup. A failed call then tells the model nothing about
  a change that may have been made.
- The address and the token of a server are in the storage of the Feature (ADR 0051), and the page shows the origin only.
- The Disclosure says what the server received. What the server sends on is not known.
- A tool is left out when its name does not fit a function name of the model server, or when its schema is longer than 4,000
  bytes. A description is cut at 600 characters.
- A result is cut at 12,000 characters.
- Context Assembly has no budget for tool definitions, of shipped tools or of added ones. The limit on characters keeps
  the added ones small. A budget for tools is a later change.
- Without the embedding model, a turn offers the first tools that fit.
- When the stored servers cannot be read, the backend starts without them and the page says so.
- The choice of tools has no evaluation with a real model yet. The limit of 8 is an estimate.
- The backend speaks revision `2025-06-18` of MCP, as it does with the Gmail Connector. A server that supports only a
  revision without the `initialize` request does not work.
