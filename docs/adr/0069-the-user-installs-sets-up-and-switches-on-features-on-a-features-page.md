# The user installs, sets up and switches on Features on a Features page

Amends ADR 0023, ADR 0036, ADR 0037, ADR 0038, ADR 0040, ADR 0046, ADR 0051 and ADR 0068.

Amended by ADR 0084: every new optional part is a Feature, with at most two places in the client.
Amended by ADR 0088: the credentials of Gmail are entered on the page, and a field can be a link.

## Context

- The optional parts of the assistant are set up in different places. A Connector is a Harness Setting that applies at
  a restart, with its secrets in the environment (ADR 0022, ADR 0036). The task Extension has its own section, with a
  token, a connect dialog and its kept projects (ADR 0046, ADR 0047, ADR 0051). Whisper has its own section, with an
  install (ADR 0068). The Vault, the Calendar, Rounds and Mail assist are Harness Settings or have a section of their
  own.
- The settings page grows with each of them. The user asked for one place to enable, disable, configure and install
  these parts, in the shape of the plugin page of an IDE: a list beside the detail of the one selected.
- Each part has its own steps. Whisper needs an install. The task Extension needs a token, then the user's answer to
  what it reads and changes. Gmail needs credentials and starts at a restart.
- The build ships every part. Nothing is fetched from a catalog. ADR 0022 says that only Connectors we ship exist.
- The server has no authentication (ADR 0036).
- ADR 0046 makes each Extension a crate and keeps its name out of the core.

## Decision

A **Feature** is an optional part of the assistant that the user installs, sets up or switches on. A Connector, an
Extension or a capability of the backend can be a Feature. The core of the assistant is not: the Modes, Recall, the
budgets of Context Assembly, the Notebook and the attachment limits stay on the settings page.

**Lifecycle.** A Feature goes through Install, then Set up, then its switch. A Feature that does not need a step skips
it. The stage is one of not installed, installing, not set up, or ready. The switch is the user's. It is apart from the
setup: switching a Feature off keeps its setup and what it brought in. Four actions are apart: Off, Uninstall (the
runtime pieces, such as a downloaded model), Forget setup (its settings and secrets) and Remove its data. Remove its
data erases only the copy kept on this machine, such as the linked Projects and Linked Tasks. It sends nothing to the
Connector, which keeps everything. It is refused while the Feature is on, because its next Sync would bring the copy
back.

**Registry.** `pa_application::feature` defines the `Feature` trait. A Feature describes itself (id, name, summary,
group, overview text, where it shows up, which Features it requires, what it reaches, whether it crosses the Custody
Boundary, whether its switch applies live or at a restart, its icon and screenshots). It gives its state, its settings
as typed fields and its actions. `FeatureRegistry` adds the rules that hold for every Feature:

- A Feature switches on only when it is ready, and only when the Features it requires are on.
- A Feature that crosses the Custody Boundary switches on only after the user confirmed what it reaches, in a dialog the
  model cannot trigger. Switching on again what is on records the confirmation again.
- A Feature whose required Feature is off keeps its switch, and does nothing until that Feature is on. Nothing is
  switched for the user.

The composition root lists the Features of the build, and that list is the only place that names them. The build
ships these Features: Gmail, Web search, the Calendar and the task Extension (Connectors); Voice notes (Voice); the
Vault, Mail assist and Rounds (Local). Mail assist requires Gmail.

**Switches.** Every Feature has a switch. The Calendar, the Vault and Mail assist had none: they were on while set up.
They get the Harness Settings `calendar.enabled`, `vault.enabled` and `mail_assist.enabled`. Each is on by default, so
nothing changes for a user who does not touch it, and each applies live:

- The Calendar off reads nothing. The calendar block, the Agenda and the Rounds leave it out.
- The Vault off is not in use: no tools, no block of recent notes, nothing for a Round. The chosen folder stays. Erase
  Everything still removes the notes the assistant wrote.
- Mail assist off summarises, checks and drafts nothing new, and the prefetch does not run. What is kept stays until
  the sweeper deletes it at its time.

`pa_application::feature::HarnessFeature` is a Feature whose switch and settings are Harness Settings. Gmail, Web
search, the Calendar, Mail assist and Rounds use it. Rounds adds when the last Round ran, its brief and "Run a Round
now".

**Fields and actions.** A field is a switch, a number with a range, a choice, a multi-choice whose options the backend
serves, a text, a path, a secret, or a fixed value. A secret is write-only: the view says whether one is set and where
it comes from, never its value. An action is a button, such as an install, a Sync, the removal of a downloaded model,
or Forget setup. An action can carry a question that the client asks first. A save is all or none. A save can answer
with a question, such as what happens to the tasks of a project that is no longer kept; the client saves again with the
answer. The client renders every Feature from this description and names none.

**Storage.** A Feature keeps its values where they are now. Plain values stay Harness Settings, under their keys of
`config.toml`. Secrets go to the storage of ADR 0051, which is for each Feature. A value from the environment or the
Keychain wins over a stored one, and the view says so. Tables of a Feature, such as the kept projects, stay. The
credentials of Gmail and the address of the Calendar still come from the environment only: the page says whether each
is set and which variable it comes from, and refuses to take one. Until they are set, the Feature is not set up.

**Packaging.** Every Feature is in the end a crate of its own. A Feature that is not yet one lives in `features/` of the
composition root, and a test lists it. The Features move one at a time, each with the ports it needs: the Calendar, the
Vault, Voice notes, Gmail, Web search, Mail assist, then Rounds.

**HTTP.** `GET /features`, `GET /features/{id}`, `POST /features/{id}/switch`, `PUT /features/{id}/settings`,
`PUT` and `DELETE /features/{id}/secrets/{key}`, `POST /features/{id}/actions/{action}` and
`GET /features/{id}/media/{name}`. The routes of `/sync`, `/transcription`, `/vault`, `/rounds` and `/harness` stay. Both call the same
services, so a value and a refusal are the same whichever route the user takes.

**Client.** The Features page opens from a button in the header and from the command palette. It has two tabs:
Installed (ready) and Available (not installed or not set up). A list grouped as Connectors, Voice and Local is beside
the detail of the Feature selected, with an Overview, a Settings and a Privacy tab. On a phone the detail is under the
list. The switch and every action apply at once; the fields of a Feature save with their own Save. The page reads the
Features again every 2 seconds while one is busy and every 10 seconds otherwise.

## Why

- One place for every optional part. The settings page keeps what shapes the conversation itself.
- A Feature that describes its own fields and actions does not need client code. The client and the core name no
  Feature, as ADR 0046 asks for Extensions.
- The rules about readiness, what a Feature requires and the confirmation of its reach are the same for every Feature.
  The registry holds them once.
- The confirmation before a Feature that crosses the Custody Boundary switches on gives every Connector the shape the
  task Extension has had since ADR 0047. The Approvals for each call still apply (ADR 0020).
- Keeping the existing stores means no migration and no change to `config.toml`.
- A crate for each Feature makes its boundary a property of the build. The built-in parts touch many modules. Moving
  them one at a time keeps each move small.

## Considered options

- **The client puts the page together from the existing routes.** Rejected. The client would name each Feature, and
  each new Feature would need client code.
- **A custom panel in the client for each Feature.** Rejected. Same reason. A need that the fields do not cover gets a
  new field kind.
- **A remote catalog of Features from others.** Rejected for now. It needs signing, a sandbox, an outbound call under
  Approval and updates. ADR 0022 holds.
- **Uninstall removes everything.** Rejected. A token or a copy of the tasks would go by accident. Off, Uninstall,
  Forget setup and Remove its data are separate.
- **Remove its data also deletes the items at the Connector.** Rejected. The Connector holds the user's own data, and
  a delete there is an Outward Act the user did not ask for.
- **Turning a Feature off also turns off the Features that require it.** Rejected. It changes switches the user did not
  touch.
- **One crate per Feature before the page.** Rejected. It is a long refactor before anything the user sees.

## Consequences

- Every optional part is a Feature. The sections of the Connectors, the Calendar, Mail assist, Rounds, the Vault,
  Whisper and the task Extension leave the settings page. A task Extension the build no longer ships still shows on
  the settings page, so the user can disconnect it (ADR 0046). The settings page keeps the core: inference, the place,
  onboarding, the budgets of Context Assembly, Recall, the Modes and the attachments.
- The text of a refused transcription now points at the Features page.
- Next, in this order: the secrets of Gmail and the Calendar entered on the page, with the Restart button; then the
  surfaces of a Feature hidden while it is off, such as the Mail tab while Gmail is off, and System Framing that tells
  the model which Features are off so that it can point the user at them; then the moves to crates.
- A Feature has no screenshots yet. They come from the development database, never the user's data, and are added to
  its crate.
- The Privacy tab points at Privacy Status for the Disclosures. A list for each Feature needs the Disclosures to name
  the Feature.
- A secret entered on the page can be replaced by any local program that reaches the API while the Feature is off, as
  in ADR 0051. We open this again when the server gets authentication.
