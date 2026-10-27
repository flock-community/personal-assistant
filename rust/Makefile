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

# Evaluations against the configured model server: `make eval-sparring ARGS="--runs 2"`. `cargo run --bin pa-eval`
# lists each suite's flags. Rows go to crates/eval/results/, reports to target/eval/; commit the appended rows. The
# commit is worked out here so the harness itself starts no process (crates/app/tests/egress.rs).
EVAL_SUITES := session-state extraction sparring recall backstory-cost prefix-reuse replay lookup injection router-lookup router-injection
EVAL_COMMIT = $(shell git rev-parse --short HEAD 2>/dev/null || echo unknown)$(shell test -n "$$(git status --porcelain -- . ':!crates/eval/results' 2>/dev/null)" && echo -dirty)

.PHONY: $(addprefix eval-,$(EVAL_SUITES))
$(addprefix eval-,$(EVAL_SUITES)): eval-%:
	PA_EVAL_COMMIT=$(EVAL_COMMIT) cargo run --bin pa-eval -- $* $(ARGS)
