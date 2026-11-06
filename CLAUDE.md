# personal-assistant

## Agent skills

### Issue tracker

Issues live in Linear (team `Personal Assistant`), via the `linear-server` MCP tools, or the `linear` CLI with
`LINEAR_API_KEY` when the MCP server is not connected. See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context: `CONTEXT.md` at the root, ADRs in `docs/adr/`. See `docs/agents/domain.md`.

## The user's data

The user's own assistant listens on 8080. It runs either with `make assistant`, its database in
`~/.local/share/personal-assistant/`, or in Docker with its database encrypted in a volume (ADR 0029). Develop against
`dev.db` (the `make backend` default, on 8090) or a scratch `PA_DB_PATH`. Do not open that folder, the Docker volume,
any `personal-assistant.db`, or the API on port 8080: they hold the user's
private conversations.
