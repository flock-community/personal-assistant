.DEFAULT_GOAL := run
.PHONY: build release run test lint fmt check clean

build:
	cargo build

release:
	cargo build --release

# Reads config.toml when present (see config.example.toml) and the PA_* environment overrides.
run:
	cargo run --bin personal-assistant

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
