# The live architecture page

`/live.html` draws the v0 topology and lights each arrow while the step that crosses it runs. Send the assistant a
Message and you watch the turn happen: Recall reads the Fact store, Context Assembly builds the prompt, the model is
called through the egress chokepoint, and Extraction writes Facts back.

## Opening it

- From the app: **Architecture** in the Sessions view, next to Notebook and Audit. It opens in a new tab, so the
  Session stays on screen. The service worker lets `/live.html` and `/telemetry` through to the backend.
- Backend on its own: `http://localhost:8080/live.html`.
- Through the client (`npm run dev`, `npm run preview`, `tailscale serve`): the same path on the client's host. Vite
  proxies `/live.html` and `/telemetry` to the backend.
- Without a backend (the fake backend included), or with `?demo`, the page plays a sample turn and a close with made-up ids.

## Where the events come from

Each step is a Micrometer `Observation` named `pa.<step>` (`application/service/Steps.kt`). `LiveTelemetry` handles
those observations and streams a start and a stop event for each one as Server-Sent Events on `GET /telemetry`. The
stream keeps nothing: a page sees the steps from the moment it connects.

| Step | Arrow on the page |
| --- | --- |
| `batch.receive`, `session.close` | client → reply service |
| `turn` | none: it groups the steps of one reply |
| `recall`, `reply.store`, `facts.write` | reply service → fact store |
| `context.assemble` | reply service → context assembly |
| `model.reply`, `model.extract`, `model.embed` | reply service → egress → local model |
| `model.summarize` | consolidation → egress → local model |
| `consolidation.read`, `consolidation.save` | consolidation → fact store |

An event carries the step name, its id and its parent's id, identifiers (session, reply, thread), counts, the time it
took, and the type of a failure. It never carries text: threat model, logging requirement 1 holds for telemetry as it
does for logs. Adding a step means choosing its key values with that rule in mind.

The Observations are ordinary Micrometer telemetry, so an exporter (OpenTelemetry, Prometheus) can read the same
steps later without touching the services.
