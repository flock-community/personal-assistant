# pa-things

A local CLI and library for reading and writing to the [Things 3](https://culturedcode.com/things/) task manager, via
AppleScript/JXA only. It never reads or opens the Things SQLite database.

## Why AppleScript, not the database?

Things 3 has no public REST or IPC API. Its SQLite database is an undocumented implementation detail that changes
between releases and is not covered by any stability guarantee. The AppleScript/JXA dictionary is the only
interface Cultured Code officially supports for automation.

## Usage

```
things list [today|inbox|upcoming|anytime|someday|logbook|trash]
things todos --project <id> | --area <id> | --tag <name>
things projects
things areas
things tags
things show <id>
things add <title> [--notes TEXT] [--when today|tomorrow|evening|someday|anytime|YYYY-MM-DD]
                   [--deadline YYYY-MM-DD] [--tags a,b] [--project <id>] [--area <id>]
things add-project <title> [--notes TEXT] [--when ...] [--deadline YYYY-MM-DD]
                            [--tags a,b] [--area <id>]
things update <id> [--title TEXT] [--notes TEXT] [--when ...] [--deadline YYYY-MM-DD] [--tags a,b]
things complete <id>
things cancel <id>
things reopen <id>
things delete <id>           # moves to Trash
things move <id> --to <list|project-id>
```

Add `--json` to any command for machine-readable output.

## Automation permission prompt

On the first run, macOS will show a permission dialog:

> "Terminal" wants to control "Things3". Allowing control will provide access to documents and data in "Things3",
> and to perform actions within that app.

Click **OK**. If you clicked **Don't Allow**, go to **System Settings → Privacy & Security → Automation** and
enable the toggle for your terminal app under Things3.

If you see error `-1743`, the permission was denied and must be re-granted there.

## Library

The `Things<R: Runner>` client is generic over the `Runner` trait so it is fully testable on Linux with a
`FakeRunner`. The `Osascript` runner runs `osascript -l JavaScript` and maps stderr to typed errors
(`Error::PermissionDenied`, `Error::ThingsNotRunning`, `Error::NotFound`, …).

## Known limits

- **Checklist items**: Things' AppleScript dictionary exposes checklist items but only as read-only on some
  versions. Creating them through JXA is unreliable across Things versions and is not implemented here.
- **Headings**: Project headings are not exposed through the scripting dictionary.
- **Evening**: `--when evening` schedules for today. The dictionary has no evening.
- **Deleting a completed to-do** reopens it first, because Things refuses to delete from the Logbook. It is in the
  Trash as an open to-do.
- All date values cross the boundary as `YYYY-MM-DD` strings; time-of-day is not preserved.
