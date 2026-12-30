<p align="center">
  <img src="desktop/icon.svg" width="96" alt="Personal Assistant icon">
</p>

<h1 align="center">Personal Assistant</h1>

<p align="center">
  <b>A sparring partner that remembers what you concluded last time, and runs on your own hardware.</b>
</p>

<p align="center">
  <a href="https://github.com/flock-community/personal-assistant/actions/workflows/rust.yml"><img src="https://github.com/flock-community/personal-assistant/actions/workflows/rust.yml/badge.svg" alt="Rust CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--or--later-blue" alt="License: AGPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/backend-Rust-orange" alt="Rust backend">
  <img src="https://img.shields.io/badge/model-local-success" alt="Local model">
</p>

Say something into your phone on a walk or at your desk. The assistant argues with you about it and keeps what you landed on. Weeks later, when the subject comes back, the conversation opens where you left it.

## ✨ What it does

| | |
| --- | --- |
| 🧠 **Memory** | Facts are extracted after each reply and recalled (keyword plus embedding) before the next. |
| 📓 **Notebook** | A Markdown wiki the model writes from your conversations. Opens as an Obsidian vault. |
| 🔒 **Sovereign** | Local model, encrypted SQLite, and every outbound call asks for your Approval. |
| 📱 **At-hand** | PWA, desktop app, terminal client, and an Android side-button recorder for voice notes. |
| 🔌 **Connectors** | Gmail, other mail accounts over IMAP, ICS calendar, SearXNG web search, Todoist, Jira, your own notes, and MCP servers you add yourself. All off until you switch them on. |

## 🚀 Quick start

The setup wizard (macOS on Apple Silicon, or Linux) checks your tools, fetches a model and builds everything. It asks before installing anything.

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/flock-community/personal-assistant/main/install.sh)"
```

From a checkout:

```bash
make setup && make serve   # install the model server, pick and serve a model on :8000
make dev                   # dev backend on :8090 and client on :5173
make demo                  # real inference over fixture mail, calendar and tasks
make assistant             # your own assistant on :18080, encrypted database
```

`make help` lists every target. Configuration lives in [`config.example.toml`](config.example.toml).

### Releases

A release is a `vX.Y.Z` tag on `main`. Update in the app moves the checkout to the newest one, whatever branch it is on.

**Run a stable version while you develop.** Give your own assistant a checkout of its own, so that the branches and tags you test do not touch it. Your conversations are not in a checkout, so it picks up the ones you already have.

1. In the checkout you develop in, get the newest `main`:

   ```bash
   git switch main && git pull
   ```

2. In the same checkout, create the stable one. This makes the folder `~/personal-assistant-stable`, puts the newest release in it and copies your `.env`, `config.toml` and `.model`:

   ```bash
   make stable-checkout
   ```

3. Quit the assistant if it is running, then build the desktop app from the stable folder and install it:

   ```bash
   make -C ~/personal-assistant-stable desktop-install
   ```

4. Open Personal Assistant from `/Applications` (on Linux, from the launcher). It runs the version in the stable folder.

Without the desktop app, use `make stack` or `make assistant` in the stable folder instead of steps 3 and 4. For another folder, add `STABLE_DIR=/path/you/want` to step 2.

Keep developing in your first checkout: check out any branch or tag there and run `make dev`, which has its own ports and `dev.db`. Update does not rebuild the desktop app itself, so run step 3 again after a change in `desktop/`.

**Settings → Updates** shows the version you run and chooses what Update installs. *Stable*, the default, is the newest release. *Latest* is the newest commit on `main`, before it is released: it may break. Update never goes back to an older version, so after a switch from Latest to Stable you keep what you have until the next release. Without the client, use `make desktop-update UPDATE_CHANNEL=latest`. ([ADR-0091](docs/adr/0091-a-release-is-a-version-tag-and-update-moves-the-checkout-to-the-newest-one.md))

**Make a release.** Check that CI is green on `main`, then tag it. Update ignores a tag with another form, such as `v0.2.0-rc.1`.

```bash
make tag-release RELEASE=v0.2.0
```

## 🏗️ Architecture

One Rust binary built from a pure domain crate, an application crate that owns the ports, and adapters on both sides ([ADR-0027](docs/adr/0027-rust-for-the-backend.md)). A build-time test fails if anything other than the one outbound port could open a connection. Start with the glossary in [`CONTEXT.md`](CONTEXT.md), then the crate map in [`crates/README.md`](crates/README.md) and the decisions in [`docs/adr/`](docs/adr/).

## 🛡️ Privacy

Your data is readable only under your own custody. Your own assistant's database is encrypted with SQLCipher ([ADR-0030](docs/adr/0030-the-users-own-database-is-encrypted-with-sqlcipher.md)) and the key stays in your Keychain or key file, so **back the key up**: without it the data is gone. Everything listens on loopback; reach it from a phone over `tailscale serve`. [The threat model](docs/threat-model.md) says what is claimed today and what is not yet.

## 🤝 Contributing

Open questions are worked in Linear and decisions that are hard to reverse become ADRs. The types of the HTTP contract are generated from `contract/session.ws` during the build, so building the backend needs Node as well as Rust. Before a PR, run `make check` (what CI runs) and `cd client && npm run check`.

## 📄 License

[AGPL-3.0-or-later](LICENSE).
