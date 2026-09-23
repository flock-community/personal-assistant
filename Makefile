# Local inference for the personal assistant. Apple Silicon only.
#
# Takes a bare Mac to a serving local model: llama.cpp installed, a chat model
# downloaded, and the sqlite-vec binary of ADR 0006 vendored and de-quarantined.
#
# ADR 0005 also names oMLX as a second engine on Apple Silicon. This file does
# not set oMLX up -- only llama.cpp.
#
# This does not scaffold a Kotlin project either. ADR 0004 chose Kotlin/JVM, but
# no Gradle build exists yet.

SHELL := /bin/bash
.DEFAULT_GOAL := help

# ---------------------------------------------------------------------------
# Model registry. `make serve` asks which row to use and remembers the answer.
#
# Repo and file are spelled out per row: the GGUF filenames are not derivable
# from the repo names.
# ---------------------------------------------------------------------------

MODELS_ALL := qwen gemma

DESC_qwen  := Qwen3.8 27B (dense)
REPO_qwen  := unsloth/Qwen3.8-27B-GGUF
FILE_qwen  := Qwen3.8-27B-UD-Q4_K_XL.gguf

DESC_gemma := Gemma 4 26B A4B (MoE)
REPO_gemma := unsloth/gemma-4-26B-A4B-it-GGUF
FILE_gemma := gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf

EMBED_REPO := Qwen/Qwen3-Embedding-0.6B-GGUF
EMBED_FILE := Qwen3-Embedding-0.6B-Q8_0.gguf

MODEL_DIR   := models/gguf
EMBED_PATH  := $(MODEL_DIR)/$(EMBED_FILE)
CHOICE_FILE := .model

# A literal ')' would close the $(foreach) in `choose` early.
RP := )

# ---------------------------------------------------------------------------
# Tuning. Overridable on the command line.
# ---------------------------------------------------------------------------

# The realistic context PER-24 measures at.
CTX ?= 20480

# KV-cache quantisation. f16 is worth the memory above ~36 GB.
KV_TYPE ?= q8_0

# Expert-tensor placement: the knob ADR 0005 picked llama.cpp *for*. Only
# meaningful for the MoE row. 0 leaves every expert on the GPU.
N_CPU_MOE ?= 0

LLAMA_PORT ?= 8080
EMBED_PORT ?= 8081

# ---------------------------------------------------------------------------
# sqlite-vec (ADR 0006)
# ---------------------------------------------------------------------------

VEC_VERSION := 0.1.9
VEC_DIR     := vendor/sqlite-vec/darwin-arm64
VEC_LIB     := $(VEC_DIR)/vec0.dylib
VEC_URL     := https://github.com/asg017/sqlite-vec/releases/download/v$(VEC_VERSION)/sqlite-vec-$(VEC_VERSION)-loadable-macos-aarch64.tar.gz

# ---------------------------------------------------------------------------

.PHONY: help setup deps serve serve-embed choose run model vec clean clean-models

help: ## Show this help
	@echo "personal-assistant -- local inference setup"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-14s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Variables:  CTX=$(CTX)  KV_TYPE=$(KV_TYPE)  N_CPU_MOE=$(N_CPU_MOE)"

setup: deps vec $(EMBED_PATH) ## Install llama.cpp, sqlite-vec and the embedding model
	@echo ""
	@echo "Setup complete. Next: make serve"

deps: ## Install llama.cpp and the Hugging Face CLI
	brew install llama.cpp hf

# ---------------------------------------------------------------------------
# Serving.
#
# Both servers bind to loopback only, never 0.0.0.0. ADR 0002 routes every model
# call through one egress chokepoint so that "which bytes left this machine"
# stays answerable by construction; a loopback-only bind keeps that true of the
# engine itself.
#
# Model weights are file targets, so a model already on disk is never
# re-downloaded -- and one that is missing is fetched before the server starts.
# ---------------------------------------------------------------------------

serve: choose ## Serve a chat model on :8080 (asks which one the first time)
	@$(MAKE) --no-print-directory run MODEL=$$(cat $(CHOICE_FILE))

choose:
	@if [ -n "$(MODEL)" ]; then \
	  case " $(MODELS_ALL) " in \
	    *" $(MODEL) "*) echo "$(MODEL)" > $(CHOICE_FILE) ;; \
	    *) echo "unknown MODEL '$(MODEL)' -- expected one of: $(MODELS_ALL)"; exit 1 ;; \
	  esac; \
	fi
	@if [ ! -f $(CHOICE_FILE) ]; then \
	  echo "Which model?"; \
	  i=1; $(foreach m,$(MODELS_ALL),echo "  $$i$(RP) $(m)  $(DESC_$(m))"; i=$$((i+1));) \
	  read -p "> " n; \
	  case "$$n" in ''|*[!0-9]*) n=0 ;; esac; \
	  m=$$([ "$$n" -ge 1 ] && echo $(MODELS_ALL) | cut -d' ' -f"$$n"); \
	  [ -n "$$m" ] || { echo "not a choice"; exit 1; }; \
	  echo "$$m" > $(CHOICE_FILE); \
	fi
	@echo "==> model: $$(cat $(CHOICE_FILE))  ($(CHOICE_FILE) -- make model to change)"

ifdef MODEL

GGUF := $(MODEL_DIR)/$(FILE_$(MODEL))

run: $(GGUF)
	@echo "==> llama-server  $(FILE_$(MODEL))  ctx=$(CTX) kv=$(KV_TYPE)"
	llama-server \
		--model $(GGUF) \
		--host 127.0.0.1 --port $(LLAMA_PORT) \
		--ctx-size $(CTX) \
		--n-gpu-layers 999 \
		--cache-type-k $(KV_TYPE) \
		--cache-type-v $(KV_TYPE) \
		$(if $(filter-out 0,$(N_CPU_MOE)),--n-cpu-moe $(N_CPU_MOE),) \
		--jinja

$(GGUF):
	@echo "==> downloading $(FILE_$(MODEL))"
	hf download $(REPO_$(MODEL)) $(FILE_$(MODEL)) --local-dir $(MODEL_DIR)

endif

serve-embed: $(EMBED_PATH) ## Serve the embedding model on :8081
	@echo "==> llama-server  $(EMBED_FILE)  (embeddings)"
	llama-server \
		--model $(EMBED_PATH) \
		--host 127.0.0.1 --port $(EMBED_PORT) \
		--embedding

$(EMBED_PATH):
	@echo "==> downloading $(EMBED_FILE)"
	hf download $(EMBED_REPO) $(EMBED_FILE) --local-dir $(MODEL_DIR)

model: ## Forget the stored model choice
	@rm -f $(CHOICE_FILE)
	@echo "forgotten -- make serve will ask again"

# ---------------------------------------------------------------------------

vec: $(VEC_LIB) ## Vendor the sqlite-vec extension and clear its quarantine

$(VEC_LIB):
	@echo "==> sqlite-vec v$(VEC_VERSION)"
	@mkdir -p $(VEC_DIR)
	curl -fsSL "$(VEC_URL)" | tar -xzf - -C $(VEC_DIR)
	@# ADR 0006: ship the binary, clear the macOS quarantine attribute, load the
	@# extension on every connection. This covers the first two.
	xattr -dr com.apple.quarantine $(VEC_DIR) 2>/dev/null || true
	@test -f "$(VEC_LIB)" || { echo "vec0.dylib not found after extract"; ls -la $(VEC_DIR); exit 1; }
	@echo "    $(VEC_LIB)"

# ---------------------------------------------------------------------------

clean: ## Remove vendored binaries
	rm -rf vendor

clean-models: ## Remove downloaded weights (large -- asks first)
	@echo "This deletes $$(du -sh models 2>/dev/null | cut -f1) of weights from models/"
	@read -p "Continue? [y/N] " a; [ "$$a" = "y" ] || { echo "aborted"; exit 1; }
	rm -rf models
