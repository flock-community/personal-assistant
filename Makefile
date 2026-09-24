SHELL       := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

MODEL_DIR   ?= $(HOME)/models
CHOICE_FILE := .model
OMLX_PORT   ?= 8000

MODELS_ALL := Qwen3.8-27B-4bit gemma-4-26b-a4b-it-4bit

REPO_Qwen3.8-27B-4bit := mlx-community/Qwen3.8-27B-4bit
SIZE_Qwen3.8-27B-4bit := 16.1 GB

REPO_gemma-4-26b-a4b-it-4bit := mlx-community/gemma-4-26b-a4b-it-4bit
SIZE_gemma-4-26b-a4b-it-4bit := 15.4 GB

VEC_VERSION := 0.1.9
UNAME_S     := $(shell uname -s)
UNAME_M     := $(shell uname -m)

ifeq ($(UNAME_S)/$(UNAME_M),Darwin/arm64)
VEC_PLATFORM  := darwin-arm64
VEC_LIB_NAME  := vec0.dylib
VEC_ASSET     := sqlite-vec-$(VEC_VERSION)-loadable-macos-aarch64.tar.gz
VEC_SHA256    := 8282126333399ddfe98bbbcc7a1936e7252625aac49df056a98be602e46bfd29
VEC_SHASUM    := shasum -a 256
else ifeq ($(UNAME_S)/$(UNAME_M),Linux/x86_64)
VEC_PLATFORM  := linux-x86_64
VEC_LIB_NAME  := vec0.so
VEC_ASSET     := sqlite-vec-$(VEC_VERSION)-loadable-linux-x86_64.tar.gz
VEC_SHA256    := b959baa1d8dc88861b1edb337b8587178cdcb12d60b4998f9d10b6a82052d5d7
VEC_SHASUM    := sha256sum
endif

VEC_DIR     := vendor/sqlite-vec/$(VEC_PLATFORM)
VEC_LIB     := $(VEC_DIR)/$(VEC_LIB_NAME)
VEC_URL     := https://github.com/asg017/sqlite-vec/releases/download/v$(VEC_VERSION)/$(VEC_ASSET)

# oMLX discovers models in the *direct* subdirectories of --model-dir, each holding
# a config.json. Searching deeper would report models oMLX cannot load.
PRESENT_NAMES = { find "$(MODEL_DIR)" -maxdepth 2 -name config.json 2>/dev/null || true; } \
                | sed 's|/config.json$$||' | xargs -n1 basename 2>/dev/null | sort -u

.PHONY: help setup deps check-platform check-grammar serve choose run forget-model models vec check-vec-platform clean dev

help: ## Show this help
	@echo "personal-assistant -- local inference setup (oMLX)"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-14s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Variables:  MODEL_DIR=$(MODEL_DIR)  OMLX_PORT=$(OMLX_PORT)"

setup: deps vec ## Install oMLX and sqlite-vec
	@echo ""
	@echo "Setup complete. Next: make serve"

check-platform:
	@[ "$$(uname -s)" = "Darwin" ] && [ "$$(uname -m)" = "arm64" ] || { \
	  echo "This setup is Apple Silicon only (found $$(uname -s)/$$(uname -m))."; \
	  exit 1; \
	}

deps: check-platform ## Install oMLX (with the grammar extra) and the HF CLI
	brew install hf
	brew tap jundot/omlx https://github.com/jundot/omlx
	brew install jundot/omlx/omlx
	$$(brew --prefix omlx)/libexec/bin/pip install 'xgrammar==0.2.3' 'apache-tvm-ffi==0.1.11'
	@$(MAKE) --no-print-directory check-grammar

check-grammar: ## Check oMLX still has the grammar extra (ADR 0005)
	@$$(brew --prefix omlx)/libexec/bin/python -c \
		"import xgrammar, importlib.metadata as m; print('    grammar extra OK: xgrammar', m.version('xgrammar'))" \
		2>/dev/null || { \
		  echo "oMLX is missing the xgrammar extra. Schema enforcement would silently fall back"; \
		  echo "to a prompt instruction, which ADR 0005 requires the adapter to reject."; \
		  echo "A 'brew upgrade omlx' wipes it -- run 'make deps' to put it back."; \
		  exit 1; \
		}

models: ## List models on disk and available to download
	@present=$$($(PRESENT_NAMES)); \
	for n in $$present; do printf "  %-30s on disk\n" "$$n"; done; \
	$(foreach m,$(MODELS_ALL),if ! printf '%s\n' $$present | grep -qx "$(m)"; then printf "  %-30s download %s\n" "$(m)" "$(SIZE_$(m))"; fi;)

serve: choose check-grammar ## Serve MODEL_DIR on :8000 (asks what to fetch first time)
	@$(MAKE) --no-print-directory run MODEL="$$(cat $(CHOICE_FILE))"

choose:
	@if [ -n "$(MODEL)" ]; then echo "$(MODEL)" > $(CHOICE_FILE); fi
	@if [ ! -f $(CHOICE_FILE) ]; then \
	  present=$$($(PRESENT_NAMES)); \
	  echo "Which model?"; \
	  i=0; ids=""; \
	  for n in $$present; do \
	    i=$$((i+1)); ids="$$ids $$n"; printf "  %d. %-30s on disk\n" "$$i" "$$n"; \
	  done; \
	  $(foreach m,$(MODELS_ALL),if ! printf '%s\n' $$present | grep -qx "$(m)"; then i=$$((i+1)); ids="$$ids $(m)"; printf "  %d. %-30s download %s\n" "$$i" "$(m)" "$(SIZE_$(m))"; fi;) \
	  read -p "> " k || true; \
	  case "$$k" in ''|*[!0-9]*) k=0 ;; esac; \
	  sel=""; \
	  if [ "$$k" -ge 1 ]; then sel=$$(echo $$ids | cut -d' ' -f"$$k"); fi; \
	  [ -n "$$sel" ] || { echo "not a choice"; exit 1; }; \
	  echo "$$sel" > $(CHOICE_FILE); \
	fi
	@echo "==> model: $$(cat $(CHOICE_FILE))"

ifdef MODEL

MODEL_PATH := $(MODEL_DIR)/$(MODEL)

run:
	@present=$$($(PRESENT_NAMES)); \
	if [ -f "$(MODEL_PATH)/.download-complete" ]; then \
	  echo "==> $(MODEL) is on disk"; \
	elif [ -z "$(REPO_$(MODEL))" ]; then \
	  if printf '%s\n' $$present | grep -qx "$(MODEL)"; then \
	    echo "==> $(MODEL) is on disk"; \
	  else \
	    echo "'$(MODEL)' is not in $(MODEL_DIR) and no download is known for it."; \
	    echo "Known downloads: $(MODELS_ALL)"; \
	    echo "oMLX loads each model from a direct subdirectory of $(MODEL_DIR)"; \
	    echo "holding its config.json -- a model nested deeper will not be found."; \
	    echo "Run 'make forget-model' to pick again."; \
	    exit 1; \
	  fi; \
	elif [ -d "$(MODEL_PATH)" ]; then \
	  echo "==> resuming $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" --local-dir "$(MODEL_PATH)"; \
	  touch "$(MODEL_PATH)/.download-complete"; \
	else \
	  echo "==> downloading $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" --local-dir "$(MODEL_PATH)"; \
	  touch "$(MODEL_PATH)/.download-complete"; \
	fi
	@echo "==> omlx serve  model-dir=$(MODEL_DIR)  port=$(OMLX_PORT)"
	@echo "    every model in that directory is served; the client names one per request"
	omlx serve \
		--model-dir $(MODEL_DIR) \
		--host 127.0.0.1 --port $(OMLX_PORT)

else

run:
	@echo "make run needs MODEL=<name> -- use 'make serve' instead."; exit 1

endif

dev: ## Run the backend (:8080) and the client (:5173); run make serve first
	@trap 'kill 0' EXIT; \
	(make serve) & \
	(cd server && ./gradlew bootRun) & \
	(cd client && npm run dev) & \
	wait

forget-model: ## Forget the stored model choice
	@rm -f $(CHOICE_FILE)
	@echo "forgotten -- make serve will ask again"

vec: $(VEC_LIB) ## Vendor the sqlite-vec extension and clear its quarantine

check-vec-platform:
	@[ -n "$(VEC_PLATFORM)" ] || { \
	  echo "sqlite-vec has no vendored build for $(UNAME_S)/$(UNAME_M)."; \
	  echo "Supported: Darwin/arm64, Linux/x86_64."; \
	  exit 1; \
	}

$(VEC_LIB): | check-vec-platform
	@echo "==> sqlite-vec v$(VEC_VERSION) ($(VEC_PLATFORM))"
	@mkdir -p $(VEC_DIR)
	@tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	curl -fsSL "$(VEC_URL)" -o "$$tmp/vec.tar.gz"; \
	echo "$(VEC_SHA256)  $$tmp/vec.tar.gz" | $(VEC_SHASUM) -c - >/dev/null || { \
	  echo "checksum mismatch for $(VEC_URL)"; \
	  echo "expected $(VEC_SHA256)"; \
	  echo "got      $$($(VEC_SHASUM) "$$tmp/vec.tar.gz" | cut -d' ' -f1)"; \
	  exit 1; \
	}; \
	tar -xzf "$$tmp/vec.tar.gz" -C $(VEC_DIR)
	@if [ "$(UNAME_S)" = "Darwin" ]; then xattr -dr com.apple.quarantine $(VEC_DIR) 2>/dev/null || true; fi
	@test -f "$(VEC_LIB)" || { echo "$(VEC_LIB_NAME) not found after extract"; ls -la $(VEC_DIR); exit 1; }
	@echo "    $(VEC_LIB)  (sha256 verified)"

clean: ## Remove vendored binaries
	rm -rf vendor
