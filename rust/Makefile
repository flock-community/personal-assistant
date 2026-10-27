.DEFAULT_GOAL := run
.PHONY: build release run gmail-consent test lint fmt check clean

build:
	cargo build

release:
	cargo build --release

# Reads config.toml when present (see config.example.toml) and the PA_* environment overrides. Builds the Gmail
# Connector first, so the backend finds it next to its own binary.
run:
	cargo build --bin connector-gmail
	cargo run --bin personal-assistant

# The one-time Gmail consent (ADR 0022): needs GMAIL_CLIENT_ID and GMAIL_CLIENT_SECRET in the environment.
gmail-consent:
	cargo run --bin gmail-consent

test:
	cargo test --workspace

lint:
	cargo clippy --workspace --all-targets --all-features -- -D warnings

fmt:
	cargo fmt --all

check:
	cargo fmt --all --check
	$(MAKE) lint test

clean:
	cargo clean
