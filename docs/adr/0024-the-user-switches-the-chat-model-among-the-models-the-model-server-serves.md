# The user switches the chat model among the models the model server serves

## Context

- `make serve` asks which model to use and writes the answer to `.model`. The backend reads `.model` at start
  (ADR 0005).
- oMLX serves every model in the model directory. Each request names its model, so the model can change between two
  requests without a restart.
- llama-server serves only the model it started with. A request names no model.
- Both servers list what they serve at `/v1/models`. oMLX lists the embedding model there too (ADR 0017).
- The user compares models by talking to them. A restart of the backend for each comparison is slow, and it stops the
  reply stream.
- maat, the other local assistant, has a model switcher: `/model` opens a list of the models the engine serves, and
  the choice applies from the next request. The choice is not written to the configuration.

## Decision

The backend lists the chat models that the model server serves, and the user picks one in the client. The reply,
Extraction and Consolidation use the picked model from the next call on. The choice holds until the backend restarts.
Then the backend uses the model in `.model` again.

## Why

- The list comes from the model server. It cannot name a model that the server cannot load, and it needs no list in
  configuration that goes out of date.
- The call that lists the models goes through the outbound port of ADR 0002, to the model server on this machine. The
  switcher cannot pick a model outside the Custody Boundary.
- One model for all calls keeps a Session's Facts written by the model that the user talked to.
- `.model` stays the one place that `make` and the backend read at start. The backend writes no file that `make`
  reads.

## Considered options

- **Write the choice to `.model`.** Rejected. The backend would write a file in the repository that `make serve` also
  writes. On llama.cpp, the file would name a model that the running server does not serve.
- **A fixed list of models in `application.yml`.** Rejected. Model names differ for each engine and for each machine.
- **A separate model for Extraction.** Rejected for now. The extraction evaluation measures one model for the reply
  and Extraction.

## Consequences

- On llama.cpp the list has one model, and a switch to another model is refused with `model-fixed`. To change the
  model, run `make forget-model` and `make serve`. `make serve` names the llama-server model after its catalog entry,
  so the list shows that name.
- A model with no row in the extraction evaluation can write worse Facts. Run `./gradlew eval` in `server/` for a
  model before using it for long Sessions.
- A reply that is in progress during a switch finishes on the old model. Its Extraction can run on the new one.
- We open this decision again when a model outside the Custody Boundary becomes a choice (Delegated Capability), or
  when llama-server runs in router mode and serves more than one model.

## Amendment: the extraction evaluation (ADR 0027)

The extraction evaluation is `make eval-extraction` from the repository root.
