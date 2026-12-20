# Every optional part implements the Feature contract, and a Feature can add a row to the main menu

Amends ADR 0069 and ADR 0080.

## Context

- ADR 0069 gives every optional part one contract: the `Feature` trait in `pa_application::feature`, the
  `FeatureRegistry` and the routes under `/features`. The client renders the Features page from `FeatureView` and names
  no Feature there.
- The team calls these parts extensions, features or plugins. The glossary has two terms. A Feature is an optional part
  the user installs, sets up and switches on. An Extension joins one Connector to the assistant for one kind of data. A
  shipped task Extension is a Feature through `TaskSyncFeature`.
- The main menu is the Sessions rail of the client. Its rows are written into `SessionsPanel`. The row of Scheduled
  tasks shows while the Feature `rounds` is on (ADR 0080). `App.tsx` finds that Feature by its id to decide.
- A new Feature that needs a view of its own needs edits in the menu, the command palette and the G keys, in addition
  to its view.
- The Features page already takes a section of client code for one Feature, keyed by the Feature's id. The Calendar
  uses it for its addresses.
- The contract between the client and the backend is Wirespec, in `contract/session.ws`. The Rust types in
  `crates/contract` and the TypeScript types in `client/src/generated` are generated from it.
- The build ships every Feature and its client code. Nothing is fetched from a catalog (ADR 0022).

## Decision

**One term.** The extension API of the assistant is the Feature contract. A new optional part is a Feature. An
Extension stays what joins one Connector, and the assistant shows it as a Feature.

**The contract.** A Feature has three parts. Only the first is required.

1. **Backend.** It implements `Feature`: `description`, `detail`, `switch`, `save`, `set_secret`, `remove_secret` and
   `act`. A Feature whose switch and settings are Harness Settings uses `HarnessFeature`. The composition root lists it
   in `crates/app/src/features.rs`. The registry applies the rules of ADR 0069 to it.
2. **Wire.** The registry serves it as a `FeatureView` of `contract/session.ws`. A Feature adds no route and no type of
   its own for the Features page.
3. **Client.** It can add a row to the main menu that opens a view of the client, and a section on its Features page
   tab. Both are client code that the build ships.

**Menu rows.** `FeatureDescription` gets `menu`, a list of `MenuItem { view, label, icon }`. `FeatureView` in the
contract gets `menu: FeatureMenuItem[]`. `view` names a view the client carries, such as `scheduled`. `icon` names an
icon of the client.

- The client shows the rows of a Feature while the Feature is on and waits for no other Feature.
- The rows come after Calendar, in the order of the registry.
- The client leaves out a row whose view or icon it does not know. An older client does not break on a newer backend.
- The registry refuses at start two rows that open the same view, as it refuses two Features with the same id.
- The same rows go into the command palette. A view that has G keys keeps them.

**Views the client carries.** `FEATURE_VIEWS` in `client/src/ui/featureMenu.ts` lists the views a Feature can open.
`App.tsx` maps each to whether it is open and to its toggle. To add a view, add its id there and its component to
`App.tsx`.

**UI changes.** A Feature changes the client in two named places only: its view, opened from its menu row, and its
section on the Features page. A Feature does not change other views, the header or the composer.

**Wirespec.** The contract stays in `contract/session.ws`. The menu row is one new type and one new field. We add no
manifest file and no second contract.

**Scheduled tasks** is the first Feature on the contract. Its menu row comes from `rounds`, and the client no longer
names the Feature to build the menu.

**Checklist for a new Feature.**

- Implement `Feature`, or build a `HarnessFeature`, with its `FeatureDescription`, its overview and its icon.
- List it in `features::registry` of the composition root.
- If it has a view: add the view to `FEATURE_VIEWS` and `App.tsx`, and give the Feature a `MenuItem` for it.
- If its settings need more than the fields: give it a section on the Features page, keyed by its id.
- Run `make generate-rust` and `npm run generate` in `client/` only when `contract/session.ws` changes.

## Why

- The trait and the registry already hold the rules for every optional part. A second API for the same parts would
  split them.
- A Feature declares its menu row in the description it already gives. The client builds the menu from the list it
  already reads every 10 seconds. It needs no new route.
- Named places keep the client in control of its layout. A Feature cannot move or hide what the user relies on.
- The client and the backend already share Wirespec. The menu row gets the same generated types and the same checks as
  the rest of the contract.

## Considered options

- **A manifest file for each Feature, such as JSON or TOML.** Rejected. `FeatureDescription` is the manifest. A file
  would hold the same facts in a second place.
- **A route `GET /menu`.** Rejected. It repeats what `GET /features` serves, and the client already polls that.
- **The backend leaves out the rows of a Feature that is off.** Rejected. The description does not change while the
  backend runs. The client already knows `on` and `waitingFor`.
- **A Feature serves its own client code, such as a remote module.** Rejected. It needs signing, a sandbox and updates,
  as ADR 0069 says of a remote catalog. The build ships all client code.
- **Free slots anywhere in the client.** Rejected. No Feature needs one now. A Feature that needs another place gets a
  new named place.
- **The trait also declares the tools and routes of a Feature.** Skipped. The tools and routes stay in the core until
  each Feature moves to a crate of its own (ADR 0069). We add it when the first such crate must give the model a tool.
- **Mail, Tasks and Calendar become menu rows of Features now.** Rejected for now. Tasks holds the user's own Tasks,
  Calendar holds the assistant's own Calendars (ADR 0077), and Mail runs on fixtures in demo mode (ADR 0073). Each view
  is in use while its Feature is off.

## Consequences

- `SessionsPanel` takes `featureRows` in place of the props for Scheduled tasks. `App.tsx` keeps the list of every
  Feature it read, and derives the view of Scheduled tasks and the menu from it.
- A Feature with a view still needs client code: its view and its entry in `FEATURE_VIEWS`. A Feature without a view
  needs none.
- The Features page still names Scheduled tasks to draw its settings as a list of tasks (ADR 0080). That moves to a
  section keyed by the id when the page next changes.
- We open this decision again when a Feature needs a place in the client that is not its view or its section, or when
  Mail is hidden while Gmail is off, as ADR 0069 plans.
