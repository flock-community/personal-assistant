SHELL := /bin/bash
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
VEC_DIR     := vendor/sqlite-vec/darwin-arm64
VEC_LIB     := $(VEC_DIR)/vec0.dylib
VEC_URL     := https://github.com/asg017/sqlite-vec/releases/download/v$(VEC_VERSION)/sqlite-vec-$(VEC_VERSION)-loadable-macos-aarch64.tar.gz

FIND_PRESENT = find "$(MODEL_DIR)" -maxdepth 4 -name config.json 2>/dev/null | sed 's|/config.json$$||'

.PHONY: help setup deps serve choose run model models vec clean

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

deps: ## Install oMLX (with the grammar extra) and the HF CLI
	brew install hf
	brew tap jundot/omlx https://github.com/jundot/omlx
	brew install jundot/omlx/omlx
	$$(brew --prefix omlx)/libexec/bin/pip install 'xgrammar==0.2.3' 'apache-tvm-ffi==0.1.11'
	@$$(brew --prefix omlx)/libexec/bin/python -c \
		"import xgrammar, importlib.metadata as m; print('    grammar extra OK: xgrammar', m.version('xgrammar'))"

models: ## List models on disk and available to download
	@present=$$($(FIND_PRESENT) | xargs -n1 basename 2>/dev/null | sort -u); \
	for n in $$present; do printf "  %-30s on disk\n" "$$n"; done; \
	$(foreach m,$(MODELS_ALL),if ! echo " $$present " | grep -q " $(m) "; then printf "  %-30s download %s\n" "$(m)" "$(SIZE_$(m))"; fi;)

serve: choose ## Serve a model on :8000 (asks which one the first time)
	@$(MAKE) --no-print-directory run MODEL="$$(cat $(CHOICE_FILE))"

choose:
	@if [ -n "$(MODEL)" ]; then echo "$(MODEL)" > $(CHOICE_FILE); fi
	@if [ ! -f $(CHOICE_FILE) ]; then \
	  present=$$($(FIND_PRESENT) | xargs -n1 basename 2>/dev/null | sort -u); \
	  echo "Which model?"; \
	  i=0; ids=""; \
	  for n in $$present; do \
	    i=$$((i+1)); ids="$$ids $$n"; printf "  %d. %-30s on disk\n" "$$i" "$$n"; \
	  done; \
	  $(foreach m,$(MODELS_ALL),if ! echo " $$present " | grep -q " $(m) "; then i=$$((i+1)); ids="$$ids $(m)"; printf "  %d. %-30s download %s\n" "$$i" "$(m)" "$(SIZE_$(m))"; fi;) \
	  read -p "> " k; \
	  case "$$k" in ''|*[!0-9]*) k=0 ;; esac; \
	  sel=$$([ "$$k" -ge 1 ] && echo $$ids | cut -d' ' -f"$$k"); \
	  [ -n "$$sel" ] || { echo "not a choice"; exit 1; }; \
	  echo "$$sel" > $(CHOICE_FILE); \
	fi
	@echo "==> model: $$(cat $(CHOICE_FILE))"

ifdef MODEL

MODEL_PATH := $(MODEL_DIR)/$(MODEL)

run:
	@if [ -f "$(MODEL_PATH)/.download-complete" ]; then :; \
	elif [ -d "$(MODEL_PATH)" ]; then \
	  echo "==> resuming $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" --local-dir "$(MODEL_PATH)" && touch "$(MODEL_PATH)/.download-complete"; \
	elif $(FIND_PRESENT) | xargs -n1 basename 2>/dev/null | grep -qx "$(MODEL)"; then :; \
	elif [ -n "$(REPO_$(MODEL))" ]; then \
	  echo "==> downloading $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" --local-dir "$(MODEL_PATH)" && touch "$(MODEL_PATH)/.download-complete"; \
	else \
	  echo "'$(MODEL)' is not on disk and no download is known for it"; exit 1; \
	fi
	@echo "==> omlx serve  model-dir=$(MODEL_DIR)  model=$(MODEL)"
	omlx serve \
		--model-dir $(MODEL_DIR) \
		--host 127.0.0.1 --port $(OMLX_PORT)

endif

model: ## Forget the stored model choice
	@rm -f $(CHOICE_FILE)
	@echo "forgotten -- make serve will ask again"

vec: $(VEC_LIB) ## Vendor the sqlite-vec extension and clear its quarantine

$(VEC_LIB):
	@echo "==> sqlite-vec v$(VEC_VERSION)"
	@mkdir -p $(VEC_DIR)
	curl -fsSL "$(VEC_URL)" | tar -xzf - -C $(VEC_DIR)
	xattr -dr com.apple.quarantine $(VEC_DIR) 2>/dev/null || true
	@test -f "$(VEC_LIB)" || { echo "vec0.dylib not found after extract"; ls -la $(VEC_DIR); exit 1; }
	@echo "    $(VEC_LIB)"

clean: ## Remove vendored binaries
	rm -rf vendor
