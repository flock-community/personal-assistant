# Every optional part implements the Feature contract

Amends ADR 0069.

## Context

- ADR 0069 gives every optional part one contract: the `Feature` trait in `pa_application::feature`, the
  `FeatureRegistry` and the routes under `/features`.
- The team calls these parts extensions, features or plugins. The glossary has two terms. A Feature is an optional part
  the user installs, sets up and switches on. An Extension joins one Connector to the assistant for one kind of data. A
  shipped task Extension is a Feature through `TaskSyncFeature`.
- Scheduled tasks is the only Feature with a view of its own whose menu row shows only while the Feature is on
  (ADR 0080). The client holds that row.
- The Features page takes a section of client code for one Feature, keyed by the Feature's id. The Calendar uses it for
  its addresses.
- The contract between the client and the backend is Wirespec, in `contract/session.ws`. The build generates the Rust
  and the TypeScript types from it.
- The build ships every Feature and its client code. Nothing is fetched from a catalog (ADR 0022).

## Decision

**One term.** The extension API of the assistant is the Feature contract. A new optional part is a Feature. An
Extension stays what joins one Connector, and the assistant shows it as a Feature.

**The contract.** A Feature has three parts. Only the first is required of a new Feature.

1. **Backend.** It implements `Feature`. A Feature whose switch and settings are Harness Settings uses
   `HarnessFeature`. The composition root lists it in `crates/app/src/features.rs`. The registry applies the rules of
   ADR 0069 to it.
2. **Wire.** The registry serves it as a `FeatureView` of `contract/session.ws`. A Feature adds no route and no type of
   its own for its switch, its fields and its actions. A view or a section that needs other data adds its own.
3. **Client.** It can have a view with a row in the main menu, and a section on its Features page tab. Both are client
   code that the build ships.

**UI changes.** A new Feature changes the client in two named places only: its view and its section on the Features
page. The menu row, the command palette and a shortcut open the view. The client holds the label, the icon and the
place of the row, and shows the row while the Feature is on. The backend does not describe the row.

**Checklist for a new Feature.**

- Implement `Feature`, or build a `HarnessFeature`, with its `FeatureDescription`, its overview and its icon. Put it in
  a crate of its own, as ADR 0069 asks.
- List it in `features::registry` of the composition root.
- If it has a view: add the view, its menu row, its command palette entry and its shortcut to the client, as
  Scheduled tasks does.
- If its settings need more than the fields: give it a section on the Features page, keyed by its id.

## Why

- The trait and the registry already hold the rules for every optional part. A second API for the same parts would
  split them.
- Named places keep the client in control of its layout. A Feature cannot move or hide what the user relies on.

## Considered options

- **The backend describes the menu rows, in a `menu` field of `FeatureView`.** Rejected for now. One Feature would use
  it, for a row the client already shows. A new view needs client code in any case, so the backend would supply only a
  label and the name of an icon. A wrong view or icon name would drop the row without an error.
- **A manifest file for each Feature, such as JSON or TOML.** Rejected. `FeatureDescription` is the manifest. A file
  would hold the same facts in a second place.
- **A Feature serves its own client code, such as a remote module.** Rejected. It needs signing, a sandbox and updates,
  as ADR 0069 says of a remote catalog.
- **Free slots anywhere in the client.** Rejected. No Feature needs one now. A Feature that needs another place gets a
  new named place.
- **The trait also declares the tools and routes of a Feature.** Rejected for now. We add it when the first Feature
  crate must give the model a tool from outside the core.

## Consequences

- No code changes. The next Feature follows the checklist.
- A Feature with a view needs edits in the client's menu, command palette and shortcuts, in addition to the view.
- We open the decision on menu rows again when a second Feature has a view whose row depends on its switch.
- We open the decision on named places again when a Feature needs a place in the client that is not its view or its
  section.
