# personal-assistant

## Agent skills

### Issue tracker

Issues live in Linear (team `Personal Assistant`), via the `linear-server` MCP tools, or the `linear` CLI with
`LINEAR_API_KEY` when the MCP server is not connected. See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context: `CONTEXT.md` at the root, ADRs in `docs/adr/`. See `docs/agents/domain.md`.

## Verification

CI runs `make check` (`.github/workflows/rust.yml`) and the client's `npm run check` (`.github/workflows/client.yml`) on
every pull request. It does not run the browser tests (`npm run e2e` in `client/`). To run the real backend from a
worktree, follow `docs/agents/manual-e2e.md`. Every change must still be supported by some form of local verification:
automated tests (`make check`, and `npm run check` in `client/`), a manual test, or a dry run. Say in the report which
one you ran and what it showed. For a change to what the app does, use the `verify` skill: it runs the real app apart
from the user's own and tries to break the change.

## Pull requests to try

When a pull request adds a feature, touches the user's data or depends on the real model, put a `## Try it` section in
its description, above the other sections: `make try PR=<number>`, then the two or three things worth checking by hand.
Say what to switch on first when the feature is off by default.

## The user's data

The user's own assistant (`make assistant`) liste ns on 18080 and keeps its database in
`~/.local/share/personal-assistant/`. Develop against `dev.db` (the `make backend` default, on 8090) or a scratch
`PA_DB_PATH`. Do not open that folder, any `personal-assistant.db`, or the API on port 18080: they hold the user's
private conversations. The database is encrypted (ADR 0030). Do not read its key: the
`community.flock.personal-assistant`
item in the macOS Keychain, or `~/.config/personal-assistant/`. Test encryption with a scratch `PA_DB_KEY_FILE`.

## Demo videos

Record demos (`demo-video`, `tauri-demo-video`) in the Catppuccin Mocha theme unless the user asks for another one.
The theme is the `theme` key in localStorage, read by `index.html` before first paint, so set it before the first
load. In a `demo-video` steps module, before the first `page.goto`:

```js
await page.addInitScript(() => localStorage.setItem("theme", "catppuccin-mocha"));
```

In the desktop app, pick Catppuccin Mocha under Settings before recording.
