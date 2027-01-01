# Outbound calls that nothing the user allowed covers are blocked and recorded

Amends ADR 0002 and ADR 0020.
Amended by ADR 0094: the client of an MCP server the user added reaches the origin of that server.
Amended by ADR 0103: the coding agents the user hands work to are programs whose connections the assistant cannot limit.

## Context

- Users of open-weight models report that some models try to reach servers on the web without a request from the
  user. The addresses show no pattern. The claim (threat model) says: "Nothing leaves it unless you let it, and you
  can see everything that did."
- Model weights cannot open a connection. A model writes text. Text leaves the machine only when a program acts on
  it. In this stack there are three such routes:
  - **Tool calls.** The model asks for a call. The backend executes it, or a model server executes it on the
    backend's behalf.
  - **The model server and its libraries.** oMLX, llama.cpp, Python packages such as `huggingface_hub` and
    `transformers`, and their update checks and telemetry.
  - **Remote code and templates.** A model repository can carry Python code (`trust_remote_code`) and a Jinja chat
    template. Code runs with the rights of the model server. A template renders text and opens no connection.
- What the backend does today (ADR 0002, ADR 0020, ADR 0021):
  - The backend opens connections from three places: the model gateway (the chat and embedding servers), the calendar
    adapter (one GET of the ICS address) and the Gmail Connector's HTTP module (a separate program, Google hosts
    only). The egress test reads the sources and fails the build when another module could open one.
  - The model is offered only the tools of the connected Connectors. A call to another tool name gets "That is not a
    tool on offer" and nothing is sent. This was silent: the user could not see that the model tried.
  - The model gateway's URLs come from configuration. reqwest follows up to 10 redirects and reads `HTTP_PROXY` and
    `HTTPS_PROXY` by default. A proxy in the environment would receive the plain-text model traffic to loopback.
- What the model servers do (oMLX source as of November 2026, llama.cpp `llama-server`):
  - oMLX has an MCP client. When an MCP config is set (`--mcp-config`, `OMLX_MCP_CONFIG` or its settings file), it
    adds the tools of every MCP server to each chat request. It does not execute them: it returns the call to the
    client. The backend then sees a tool that it did not offer.
  - oMLX's admin dashboard checks GitHub for releases, fetches presets from `omlx.ai`, uploads benchmarks on request
    and downloads models from Hugging Face and ModelScope. These run when the dashboard asks, not when the backend
    calls the API.
  - mlx-lm and `transformers` load a model from a local folder without the network. With `HF_HUB_OFFLINE=1` they
    never ask the hub.
  - `llama-server -m <file>` loads a local GGUF and renders the chat template in its own Jinja engine. It downloads
    only with `-hf` or `--model-url`. `LLAMA_OFFLINE=1` makes it refuse to download.
- The model servers bind `127.0.0.1` (Makefile). The desktop app (ADR 0029) and `install.sh` start them through the
  Makefile. `install.sh` downloads tools and models at setup, each after a prompt to the user.
- The backend cannot stop a connection that another process opens. Only the operating system can.

## Decision

The backend blocks every outbound call that nothing the user allowed covers, and stores each blocked call as a Blocked
Call that the user can read and erase.

- **One HTTP client builder.** The egress module of the adapters crate builds every HTTP client of the backend over an
  Egress Allowlist: the origins (scheme, host and port) of the configured model servers and of the calendar address. A
  request to another origin is not sent. No client follows a redirect, and a redirect to another origin is recorded.
  No client reads a proxy from the environment.
- **Tool calls.** A call to a tool that is not on offer stays refused, and is now recorded: the tool name, its
  arguments, the Session and the time. The model is told, and the turn continues.
- **The model servers run offline.** `make serve` starts oMLX and llama-server with `HF_HUB_OFFLINE`,
  `TRANSFORMERS_OFFLINE`, `HF_DATASETS_OFFLINE`, `HF_HUB_DISABLE_TELEMETRY`, `DO_NOT_TRACK` and `LLAMA_OFFLINE` set,
  and without `OMLX_MCP_CONFIG`. The model download stays a separate step before the server starts.
- **Operating system enforcement is documented, not built.** The threat model says how to deny the model server every
  connection except loopback.

## Why

- A request the backend sends to an address that nobody configured is the failure the claim forbids. With one builder
  and an allowlist, the egress test can check one module, and a later change cannot add a client that skips the rule.
- A redirect is how a configured server could send the backend elsewhere. Model servers do not redirect, so refusing
  all redirects costs nothing.
- A tool call to an unknown tool is the one sign in the backend that a model tries to reach out. Recording it turns
  "the model tried" into something the user can see, which is the second half of the claim.
- The offline variables close the routes by which the model server's libraries reach the hub, and remove the route by
  which oMLX adds tools that the user never connected.
- Only the operating system sees every connection of the model server process. A per-process firewall is the control
  for code that the model server runs, such as `trust_remote_code`.

## Considered options

- **Block at the network, in the backend, with a socket filter or a custom DNS resolver.** Rejected. It covers only
  the backend's own process, which the allowlist already covers, and the model server is a separate process.
- **Bundle a firewall rule in the desktop app or `install.sh`.** Rejected for now. A packet filter needs root. A
  per-process firewall on macOS is a third-party app. The user installs one, and the threat model says how.
- **Store a Blocked Call as a log line.** Rejected. A tool name and its arguments are model output from the
  conversation, so they are Personal Data, and threat model requirement 1 forbids them in logs. A log line also gives
  the user nothing to read in the client.
- **A Disclosure for a Blocked Call.** Rejected. A Disclosure records something that left. A Blocked Call records
  something that did not.

## Consequences

- `GET /blocked-calls` lists the Blocked Calls, newest first. `DELETE /blocked-calls` erases them. A Blocked Call
  keeps the tool name to 200 characters, the arguments to 2000, and of an address its origin only, because a path or a
  query can hold a secret such as the calendar address.
- The client does not show Blocked Calls yet. Privacy Status needs a section for them, and the Audit Export does not
  include them yet.
- The evaluation harness builds its clients through the same module. It does not record Blocked Calls, because it has
  no user to show them to.
- Each guarded client sees only its own origins: the model gateway allows the model servers, the calendar adapter
  allows the calendar host. A calendar host is not a model server.
- `OMLX_MCP_CONFIG` unset does not reach an MCP config saved in oMLX's settings file. The user turns MCP off in the
  oMLX dashboard. A tool that oMLX adds is still refused and recorded by the backend.
- The Gmail Connector is a separate program and keeps its own test: it reaches only Google's hosts.
- The client (the PWA) and the browser are outside this decision. The client does not load remote images from model
  text.
- We open this decision again when a Connector, a Delegated Capability or a remote model server needs a host that is
  not in configuration.
