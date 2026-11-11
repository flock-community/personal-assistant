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

## Amendment: llama-server in router mode

The condition above came true: the pinned llama.cpp (v0.5.0) runs llama-server as a router. On Linux, `make serve`
starts the chat llama-server with `--models-preset` and `--models-max 1`. The preset is generated at each start and has
one section for each chat model in `MODEL_DIR`, named after its directory. The embedding model stays on its own
llama-server on `EMBED_PORT` (ADR 0017).

- The router lists every preset model at `/v1/models`, with a `status` of `loaded`, `loading` or `unloaded`. The backend
  treats a llama-server that lists more than one model like oMLX: it lists them, and the switch changes the model it
  names in each request. The router loads that model on the first request that names it and stops the model that ran
  before, since only one fits on the GPU. A llama-server that lists one model still answers a switch with `model-fixed`.
- The model in `.model` loads at start (`load-on-startup`), and the backend names it until a switch or a restart.
- Each model gets its own flags in the preset: `CPU_MOE_<name>` for a MoE model, `NGL_<name>` for a dense model, and
  llama-server's `--fit` for any other, plus extra preset keys in `PRESET_<name>` (Qwen3.8 27B: ubatch 512 and the
  model card's non-thinking sampling). The MTP draft head in `<model>/mtp/` is used for the models that have one;
  `LLAMA_MTP=0` turns it off.
- The router reads models only from the preset. It gets an empty `LLAMA_CACHE`, so it does not also list the GGUFs in
  the Hugging Face cache. A catalog model that is only in that cache still gets a preset section with its absolute path.
- The first reply after a switch waits while the router loads the model: 30 to 60 s for a model of 15 to 20 GB. The
  chat client's read timeout of 120 s covers that. A model that does not fit in VRAM fails its load, and the reply
  fails with the status of the router. Switch back, or lower the model's layer count.
