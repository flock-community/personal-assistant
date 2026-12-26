# Every optional part implements the Feature contract

Amends ADR 0069.

## Context

ADR 0069 gives every optional part one contract, the `Feature` trait. The team still mixes up Features, Extensions and
Connectors, and nothing says what a new Feature may change in the client.

- **Feature**: what the user sees and switches on, on the Features page.
- **Extension**: the code that syncs one kind of data with one Connector.
- **Connector**: the outside service that holds the user's data.

```mermaid
flowchart LR
    user([User])

    subgraph features [Features: what the user switches on]
        voice[Voice notes]
        gmail[Gmail]
        todoist[Todoist]
    end

    subgraph extensions [Extensions: the code that syncs]
        todoistExtension[extension-todoist]
    end

    subgraph connectors [Connectors: outside services]
        gmailService[(Gmail)]
        todoistService[(Todoist)]
    end

    user -->|switches on| features
    gmail -->|uses directly| gmailService
    todoist -->|uses| todoistExtension
    todoistExtension -->|syncs tasks with| todoistService
```

## Decision

**Every new optional part is a Feature.** It implements `Feature`, or uses `HarnessFeature`, in a crate of its own, and
`crates/app/src/features.rs` lists it. It needs an Extension only when it syncs the data of a Connector.

**A Feature has at most two places in the client**, both client code that the build ships:

- A view, with its address, menu row, command palette entry and shortcut, as Scheduled tasks has (ADR 0080). The menu
  row shows only while the Feature is on.
- A section on the Features page, for settings that need more than the fields, as the Calendar has.

## Why

The trait and the registry already hold the rules for every optional part, and a second API would split them. Two named
places keep the client in control of its layout.

## Considered options

- **The backend describes the menu row.** Rejected until a second Feature has a view whose row depends on its switch. A
  view needs client code in any case.
- **A manifest file for each Feature.** Rejected. `FeatureDescription` already holds those facts.
- **A Feature serves its own client code.** Rejected. It needs signing, a sandbox and updates.
- **Free slots anywhere in the client.** Rejected. A Feature that needs another place gets a new named one.
