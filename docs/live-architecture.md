# The live architecture

**Architecture** in the Sessions panel opens a miniature of the topology: one icon per component, and the arrows
between them lit while the step that crosses them runs. Send the assistant a Message and you watch the turn: Recall
reads the fact store, Context Assembly builds the prompt, the model is called through the ModelGateway, a Connector or
the calendar is read when the turn needs it, and Extraction writes Facts back. A close runs Consolidation, and a change
to the Facts updates the Notebook.

The panel remembers on this device whether the miniature is open. It follows the backend only while it is open.

## The components

| Icon | Component |
| --- | --- |
| phone | the client, this app |
| chip | the reply service: Recall, reply, then Extraction |
| layers | Context Assembly |
| sparkle | the local model, through the ModelGateway |
| cylinder | the fact store: Facts, Threads and Sessions in SQLite |
| funnel | Consolidation, which writes Thread summaries |
| envelope | the Connectors, such as Gmail, behind the OutboundPort |
| calendar | the calendar, read from its secret ICS address |
| book | the Notebook in the vault |

The arrows to the client, the Connectors and the calendar are dashed: they leave the reply service's process.

## Where the steps come from

Each step is a Micrometer `Observation` named `pa.<step>` (`application/service/Steps.kt`). `LiveTelemetry` handles
those observations and streams a start and a stop event for each one as Server-Sent Events on `GET /telemetry`. The
stream keeps nothing: the client sees the steps from the moment it connects. Without a backend that streams them, the
miniature plays a sample turn and says so.

| Step | Arrow |
| --- | --- |
| `batch.receive`, `session.close` | client → reply service |
| `turn` | none: it groups the steps of one reply |
| `recall`, `reply.store`, `facts.write` | reply service → fact store |
| `context.assemble` | reply service → Context Assembly |
| `model.reply`, `model.extract`, `model.embed` | reply service → model |
| `connector.call` | reply service → Connectors |
| `calendar.read` | reply service → calendar |
| `model.summarize` | Consolidation → model |
| `consolidation.read`, `consolidation.save` | Consolidation → fact store |
| `notebook.update` | Notebook → fact store |
| `model.page` | Notebook → model |

An event carries the step name, its id and its parent's id, identifiers (session, reply, thread), counts, the name of
a Connector tool on offer, the time it took, and the type of a failure. It never carries text: threat model, logging
requirement 1 holds for telemetry as it does for logs. Adding a step means choosing its key values with that rule in
mind.

The Observations are ordinary Micrometer telemetry, so an exporter (OpenTelemetry, Prometheus) can read the same steps
later without touching the services.
