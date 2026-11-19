# personal-assistant

## Agent skills

### Issue tracker

Issues live in Linear (team `Personal Assistant`), via the `linear-server` MCP tools, or the `linear` CLI with
`LINEAR_API_KEY` when the MCP server is not connected. See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context: `CONTEXT.md` at the root, ADRs in `docs/adr/`. See `docs/agents/domain.md`.

## Verification

No CI runs on a push or a pull request: the workflows in `.github/workflows/` are paused and start only by hand. Local
verification is therefore the only check a change gets. Every change must be supported by some form of verification:
automated tests (`make check`, and `npm run check` in `client/`), a manual test, or a dry run. Say in the report which
one you ran and what it showed.

## The user's data

The user's own assistant (`make assistant`) listens on 18080 and keeps its database in
`~/.local/share/personal-assistant/`. Develop against `dev.db` (the `make backend` default, on 8090) or a scratch
`PA_DB_PATH`. Do not open that folder, any `personal-assistant.db`, or the API on port 18080: they hold the user's
private conversations. The database is encrypted (ADR 0030). Do not read its key: the `community.flock.personal-assistant`
item in the macOS Keychain, or `~/.config/personal-assistant/`. Test encryption with a scratch `PA_DB_KEY_FILE`.
