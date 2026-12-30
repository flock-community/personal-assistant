# The user downloads a chat model of the catalog in the client

Amends ADR 0024 and ADR 0031.

## Context

- The Makefile holds the catalog of chat models: for each one its repository on Hugging Face, its files and its size.
  It differs for oMLX and llama.cpp. `make serve` and `make download` fetch a model with the `hf` program.
- To get another model, the user stops the stack or opens a terminal, and answers the question of `make`.
- A chat model is 15 to 36 GB. A download takes long, and a closed laptop or a restart interrupts it.
- Hugging Face redirects a file to a download host. The backend's HTTP clients follow no redirect (ADR 0031).
- Hugging Face publishes, for a commit of a repository, the size of each file and the SHA-256 of each large file.
- The install of Whisper downloads a model with `curl`, outside the Egress Allowlist (ADR 0068).
- The model servers read the list of models at their start.

## Decision

The Model section of Settings lists the models of the catalog, each with its size and whether it is on disk. The user
starts the download of one there. The Makefile gives the catalog and the folder of the models to the backend in
`PA_MODEL_CATALOG` and `PA_MODEL_DIR`.

The catalog is a short list that we choose for this assistant, with the default first: Qwen3.6 35B-A3B on both platforms.
Each model has a note on why it is there and the machine it fits. The client shows both. A value without a
measurement is marked as an estimate.

The backend runs `curl` in the background, one model at a time. It reads the list of files of the repository, then
fetches each file of that commit. It checks the size of each file, and the SHA-256 of each large file. The files are put
together in `.downloads` in the folder of the models, with the ending `.part`. When all are checked, the folder moves to
its place with the `.download-complete` mark that the Makefile reads.

A download that stops keeps what it has. The next one, also after a restart of the backend, goes on from that byte. When the repository has a new
commit, the small files are fetched again. `curl` holds the lock of the download folder, so a `curl` that outlives the
backend and a new download never write to the same file.

## Why

- One catalog in the Makefile serves the terminal and the client. A second list goes out of date.
- A request names a model of the catalog. It cannot name a repository or an address.
- The model server never sees a part of a model.
- `curl` is on macOS and on most Linux systems, follows the redirects, and goes on from a byte.

## What leaves the machine

- The requests go to `huggingface.co` and the download hosts it redirects to, over HTTPS only. They hold the name of the
  repository, the commit and the names of files. They hold no Personal Data, and `curl` does
  not read the user's `~/.curlrc`.
- When the user is logged in at Hugging Face (`hf auth login`, or `HF_TOKEN`), the requests to `huggingface.co` hold that
  token, as with `make download`. Hugging Face limits downloads without one. It then sees which account fetches the
  model. `curl` gets the token on its input and drops it at the redirect. It is in no log and not in the list of
  processes. The backend does not store it. A token that Hugging Face refuses is left out.
- Hugging Face sees the IP address of the user and which model they fetch, as it does with `make download`.
- The user can log in there with a button. The backend runs `hf auth login`, and the page shows the link and the code
  that Hugging Face gives. The user enters the code in a browser. `hf` keeps the token in its own file, and `make` uses
  it too. Before a download, the backend asks `hf auth token`, which renews a token that is about to end.
- Only the button starts a download. The model has no tool for it, and the backend does not look for new models.

## Considered options

- **Run `make fetch` from the backend.** Rejected. It gives no progress that a program can read, and it writes the model
  into the folder that the model server reads before it is complete.
- **The `hf` program.** Rejected. A download that a restart interrupts starts the file again.
- **The backend's HTTP client.** Rejected, as in ADR 0068. It follows no redirect.
- **The size and the SHA-256 in the catalog.** Rejected for now. An MLX repository has many files, and the values change
  with each new upload.
- **A Feature on the Features page.** Rejected. A Feature has a switch, and the chat model is not optional.
- **Qwen4 35B-A3B as the default.** Rejected. It is a download of 36 GB. oMLX leaves its n-gram
  table of about 11 GB on the SSD when memory is short, and the rest is still larger than Qwen3.6. It is in the list.
- **Gemma 4 in the list.** Rejected. We keep the list to Qwen3.6 and Qwen4.
- **Qwen3.8 27B in the list.** Rejected. It is a dense model, and it wrote 5 to 8 tokens per second on a 12 GB graphics
  card.
- **Inkling 2 Mini in the list.** Rejected. It is made for coding, and it always thinks before it answers.
- **Find the hardware and recommend a model.** Rejected for now. It needs a probe for each platform.
- **A field for a token in Settings.** Rejected. The user would copy a secret, and the backend would store it.

## Consequences

- The login reads the link and the code from a line that `hf` prints for agents. Only a link at Hugging Face is shown. When
  `hf` changes that line, the page tells the user to log in in a terminal.
- We chose the models by hand. No evaluation in the repository compares their replies or their Facts. A model that
  leaves the list stays usable: `make serve` still serves it from disk.
- The checksums come from the same host as the files. They find a broken download. They do not find a repository that
  its owner changed, and neither does `make download`. A small file, such as `config.json`, is checked by its size only.
- The model server serves the new model from its next start. The page says so. The switch of ADR 0024 then lists it.
- `curl` reaches the network outside the Egress Allowlist. The egress test names the modules that can start a program.
- A download does not start when the disk would keep less than 2 GB free.
- A folder without the mark, such as one that `make` did not finish, is left alone. The user finishes it with
  `make fetch MODEL=<name>`.
- The server has no authentication (ADR 0036). A local program that reaches the API can start a download of the catalog.
- There is no button to stop a download or to remove a model. A restart of the backend stops a download.
- A backend that the Makefile did not start has no catalog, and the page shows no list.
