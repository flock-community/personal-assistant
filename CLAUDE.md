# personal-assistant

## Agent skills

### Issue tracker

Issues live in Linear (team `Personal Assistant`), via the `linear-server` MCP tools. See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context: `CONTEXT.md` at the root, ADRs in `docs/adr/`. See `docs/agents/domain.md`.

## The user's data

The user's own assistant runs in Docker with its database encrypted in a volume (ADR 0028). Develop against `dev.db`
(the `make backend` default) or a scratch `PA_DB_PATH`. Do not open a `personal-assistant.db`, the Docker volume, or the
API of the running container on port 8080: they hold the user's private conversations.
