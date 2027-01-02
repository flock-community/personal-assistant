# Every call that leaves the machine goes through one port, with an Approval and a Disclosure

Amended by ADR 0039: an Outward Act the user starts with a button offers "always".
Amended by ADR 0047: the read of a Sync is a fixed Lookup with no Approval.
Amended by ADR 0048: a listing of Linked Tasks does not stop the task tools.
Amended by ADR 0049: a Disclosure can belong to no Session.
Amended by ADR 0065: in a tainted turn a task write asks for an Approval instead of being refused.
Amended by ADR 0070: the task writes of one turn wait as one group, and the turn goes on once the user answered each.
Amended by ADR 0085: a new Message leaves a waiting request open.
Amended by ADR 0103: an external agent gets a Brief through the same port, after an Approval each time.

## Context

- ADR 0002 sends all model traffic through one outbound port. The egress test checks that only the model adapters
  open network connections, and only to loopback.
- The first Connector is the user's mail (ADR 0022). A Lookup sends search words to it. An Outward Act, such as a
  label, changes something there. Both leave the Custody Boundary.
- The claim now reads: "Nothing leaves it unless you let it, and you can see everything that did." Each part needs
  a mechanism: an Approval before a call leaves, and a Disclosure for each call that left.
- The model can ask for a call, but it reads text that it did not write, such as mail. That text can contain
  instructions. ADR 0013 already keeps an irreversible act out of the model's hands: the user confirms in a control
  that the model cannot trigger.
- The user is often on the phone, and the laptop that runs the backend sleeps (ADR 0011). The user can answer a
  request hours later, on either device.
- Other agent harnesses show the choices: approve once, for a session, or always, or refuse. Claude Code and opencode
  wait for the answer in memory. Odysseus ends the run and resumes it from a stored request bound to its exact
  arguments.

## Decision

Every call that leaves the machine goes through one outbound port: model calls and Connector calls. The port refuses a
Connector call that has no Approval for that exact request. Before the call is sent, the port writes a Disclosure.

An Approval is given in the client, in a control that the model cannot trigger. The user can allow once, allow for the
Session, allow always, or refuse. A refusal can carry a reason.

## Why

- One port is one place to enforce the rule and one place to test it, as ADR 0002 intended for model traffic.
- An Approval outside the model means that an instruction hidden in mail cannot send anything by itself.
- A Disclosure is what makes "you can see everything that did" true. It records the request, the Connector, the time
  and the Approval.
- A later Delegated Capability is a call that leaves the machine. It lands at the same port, under the same rule.

## Considered options

- **A second port for Connectors, next to the model port.** Rejected. Two places to enforce one rule, and two places
  for the egress test to check.
- **Enforcement inside the MCP client.** Rejected. The rule then depends on one protocol. A Connector that does not
  use MCP would not be covered.
- **No Approval for Lookups, only for Outward Acts.** Rejected. A Lookup sends search words, which come from the
  conversation and are Personal Data.

## Consequences

- **What an Approval is bound to.** The Session, the Connector, the tool and the exact arguments. The client shows the
  arguments in full, never shortened. If any of them changes between the prompt and the call, the port refuses the
  call. The client's copy of the request is for display only. The backend never reads it back as authority.
- **Standing Approvals.** "For the Session" ends when the Session closes. "Always" is keyed by Connector and tool,
  not by arguments. Privacy Status lists every "always" Approval, and the user can revoke each one. A revoke applies
  to the next call.
- **Which choices a tool offers.** Each Connector tool declares its choices in code. A Lookup offers all four. An
  Outward Act does not offer "always" until it has been in use for a while. Sending mail never offers "always".
- **Untrusted content.** In a turn in which Connector content entered the model's context, every Outward Act needs a
  new Approval, even one approved "always". A Lookup approved "always" stays silent.
- **Waiting.** A request for an Approval is stored, and the turn ends. The user's answer arrives as its own request,
  and the backend resumes the turn from the stored request. The stored request survives a restart and does not
  expire. A new Message does not withdraw it (ADR 0085).
- **Refusal.** The model receives "the user declined" and the reason, if the user gave one. The model replies without
  the call. The turn continues.
- **Two devices.** The laptop and the phone can both show the request. The first answer counts. The other device then
  shows the recorded answer.
- **Disclosure.** A Disclosure is Personal Data and a stored record, not a log line (threat model requirement 1). It
  appears under the reply that caused it, in Privacy Status and in the Audit Export. Erase of a Fact does not reach a
  Disclosure: the Connector still holds what it received. The user can erase a Disclosure directly.
- **The Notebook does not show Disclosures.** The Notebook is a projection over Facts (ADR 0008), and a Disclosure is
  not a Fact.
- **The egress test** must cover the Connector calls: only the port's adapters reach the network, and a Connector
  adapter reaches only its own Connector.
- **Delegated Capability** is still undecided. When it comes, it uses this port, and its rule for what may cross is
  added here.

## Amendment: what counts as Connector content in the context

A turn is tainted when the assembled context contains Connector content. That content can be in the current turn, or in
a stored Lookup result that is still inside part 5. ADR 0021 keeps results with the Session. The taint ends when that
content leaves the window.

In a tainted turn, every Outward Act asks for an Approval again, even one approved "always". A Lookup approved "always"
stays silent.

Why: a stored result in part 5 can carry an injected instruction into later turns. Reading the mail once is enough.

Accepted cost: a reply from the model can quote injected text. That text stays in the context after the mail itself
left the window. This rule does not cover it.

## Amendment: the calendar (ADR 0023)

ADR 0023 reads the user's calendar with one fixed GET of its secret ICS address, before the port exists. The request
carries nothing from the conversation. Configuring the address is the user's standing Approval, and no Disclosure is
written per fetch, because nothing the user said is sent. The egress test allows the calendar adapter to reach the
host of that address only, over HTTPS.
