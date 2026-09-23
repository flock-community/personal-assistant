# Local inference prerequisites for the personal assistant.
#
# Takes a bare Apple Silicon Mac to the point where PER-24 can be run: both
# engines of ADR 0005 installed and serving, the benchmark models present in
# both formats, and the sqlite-vec binary of ADR 0006 vendored and
# de-quarantined.
#
# This does not scaffold a Kotlin project. ADR 0004 chose Kotlin/JVM, but no
# Gradle build exists yet; `make doctor` checks for a JDK, nothing more.

SHELL := /bin/bash
.DEFAULT_GOAL := help

# ---------------------------------------------------------------------------
# Hardware
#
# Nothing below is hardcoded. PER-24 describes an M4 Max with 36 GB; this may
# also run on a 32 GB M1 Max. Everything is derived at run time, and every
# derived value uses ?= so it can be overridden on the command line.
# ---------------------------------------------------------------------------

CHIP     := $(shell sysctl -n machdep.cpu.brand_string 2>/dev/null)
RAM_GB   := $(shell expr $$(sysctl -n hw.memsize) / 1073741824)
THREADS  := $(shell sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || sysctl -n hw.physicalcpu)
WIRED_MB := $(shell sysctl -n iogpu.wired_limit_mb 2>/dev/null || echo 0)

# KV-cache quantisation, one of the three knobs ADR 0005 named. Below 36 GB
# the f16 cache at a 20k context costs more than the headroom is worth.
KV_TYPE ?= $(shell [ $(RAM_GB) -lt 36 ] && echo q8_0 || echo f16)

# The "realistic context" PER-24 measures at.
CTX ?= 20480

# Leave room for the IDE, a JVM and the OS.
OMLX_GUARD_GB ?= $(shell expr $(RAM_GB) - 8)

# Expert-tensor placement: the knob ADR 0005 picked llama.cpp *for*. Only
# meaningful for the MoE model. 0 means "leave every expert on the GPU".
N_CPU_MOE ?= 0

# ---------------------------------------------------------------------------
# Model registry
#
# MODEL selects a row. MODEL=all drives the download targets over every row.
# The MLX Gemma repo is lowercase while its GGUF repo is mixed-case; they are
# not derivable from one another, so both are spelled out.
# ---------------------------------------------------------------------------

MODEL ?= qwen
MODELS_ALL := qwen gemma

GGUF_REPO_qwen  := unsloth/Qwen3.8-27B-GGUF
GGUF_FILE_qwen  := Qwen3.8-27B-UD-Q4_K_XL.gguf
MLX_REPO_qwen   := mlx-community/Qwen3.8-27B-4bit

GGUF_REPO_gemma := unsloth/gemma-4-26B-A4B-it-GGUF
GGUF_FILE_gemma := gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf
MLX_REPO_gemma  := mlx-community/gemma-4-26b-a4b-it-4bit

EMBED_REPO := Qwen/Qwen3-Embedding-0.6B-GGUF
EMBED_FILE := Qwen3-Embedding-0.6B-Q8_0.gguf

MODEL_DIR := models
GGUF_DIR  := $(MODEL_DIR)/gguf
MLX_DIR   := $(MODEL_DIR)/mlx

# Fail loudly on a typo rather than silently resolving to empty paths.
ifeq ($(filter $(MODEL),$(MODELS_ALL) all),)
$(error unknown MODEL '$(MODEL)' -- expected one of: $(MODELS_ALL) all)
endif

# Resolve the selected row.
GGUF_REPO := $(GGUF_REPO_$(MODEL))
GGUF_FILE := $(GGUF_FILE_$(MODEL))
MLX_REPO  := $(MLX_REPO_$(MODEL))
GGUF_PATH := $(GGUF_DIR)/$(GGUF_FILE)
MLX_PATH  := $(MLX_DIR)/$(notdir $(MLX_REPO))
MLX_STAMP := $(MLX_PATH)/.download-complete

# ---------------------------------------------------------------------------
# sqlite-vec (ADR 0006)
# ---------------------------------------------------------------------------

VEC_VERSION := 0.1.9
VEC_DIR     := vendor/sqlite-vec/darwin-arm64
VEC_LIB     := $(VEC_DIR)/vec0.dylib
VEC_URL     := https://github.com/asg017/sqlite-vec/releases/download/v$(VEC_VERSION)/sqlite-vec-$(VEC_VERSION)-loadable-macos-aarch64.tar.gz

# ---------------------------------------------------------------------------
# Ports. Bound to loopback only -- see serve-llama.
# ---------------------------------------------------------------------------

LLAMA_PORT ?= 8080
EMBED_PORT ?= 8081
OMLX_PORT  ?= 8000

# ---------------------------------------------------------------------------

.PHONY: help doctor setup deps models models-gguf models-mlx models-embed \
        vec serve-llama serve-embed serve-omlx smoke clean clean-models \
        check-one-model

help: ## Show this help
	@echo "personal-assistant -- local inference setup"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Variables:  MODEL=qwen|gemma|all  CTX=$(CTX)  KV_TYPE=$(KV_TYPE)  N_CPU_MOE=$(N_CPU_MOE)"

setup: deps models vec ## Everything: dependencies, models, sqlite-vec
	@echo ""
	@echo "Setup complete. Next: make doctor, then make serve-llama"

# ---------------------------------------------------------------------------

deps: ## Install llama.cpp, oMLX (with the grammar extra) and the HF CLI
	brew install llama.cpp huggingface-cli
	brew tap jundot/omlx https://github.com/jundot/omlx
	brew install jundot/omlx/omlx
	@echo ""
	@echo "==> Installing the oMLX grammar extra"
	@# ADR 0005 requires it: without it oMLX silently falls back to a prompt
	@# instruction and only a Warning header reveals it. A Homebrew install
	@# takes no extras, so it goes in through the formula's own interpreter
	@# (the pattern oMLX's README documents for its mcp extra).
	@#
	@# Both pins are load-bearing. oMLX's pyproject notes that xgrammar 0.2.3
	@# crashes at import with apache-tvm-ffi 0.1.13 on macOS arm64, so an
	@# open-ended resolver breaks Homebrew installs. Do not relax them.
	$$(brew --prefix omlx)/libexec/bin/pip install 'xgrammar==0.2.3' 'apache-tvm-ffi==0.1.11'
	@$$(brew --prefix omlx)/libexec/bin/python -c \
		"import xgrammar; print('    grammar extra OK: xgrammar', xgrammar.__version__)"

# ---------------------------------------------------------------------------
# Models.
#
# These are file targets, not phony ones, so re-running setup on a machine
# that is already set up is a no-op rather than a 62 GB re-download.
# ---------------------------------------------------------------------------

models: models-gguf models-mlx models-embed ## Download model weights (MODEL=qwen|gemma|all)

ifeq ($(MODEL),all)

models-gguf:
	@for m in $(MODELS_ALL); do $(MAKE) --no-print-directory models-gguf MODEL=$$m; done

models-mlx:
	@for m in $(MODELS_ALL); do $(MAKE) --no-print-directory models-mlx MODEL=$$m; done

else

models-gguf: $(GGUF_PATH)

models-mlx: $(MLX_STAMP)

$(GGUF_PATH):
	@echo "==> GGUF: $(GGUF_REPO) / $(GGUF_FILE)"
	hf download $(GGUF_REPO) $(GGUF_FILE) --local-dir $(GGUF_DIR)

$(MLX_STAMP):
	@echo "==> MLX: $(MLX_REPO)"
	hf download $(MLX_REPO) --local-dir $(MLX_PATH)
	@touch $(MLX_STAMP)

endif

models-embed: $(GGUF_DIR)/$(EMBED_FILE)

$(GGUF_DIR)/$(EMBED_FILE):
	@echo "==> GGUF: $(EMBED_REPO) / $(EMBED_FILE)"
	hf download $(EMBED_REPO) $(EMBED_FILE) --local-dir $(GGUF_DIR)

# ---------------------------------------------------------------------------

vec: $(VEC_LIB) ## Vendor the sqlite-vec extension and clear its quarantine

$(VEC_LIB):
	@echo "==> sqlite-vec v$(VEC_VERSION)"
	@mkdir -p $(VEC_DIR)
	curl -fsSL "$(VEC_URL)" | tar -xzf - -C $(VEC_DIR)
	@# ADR 0006: ship the binary, clear the macOS quarantine attribute, load
	@# the extension on every connection. This covers the first two.
	xattr -dr com.apple.quarantine $(VEC_DIR) 2>/dev/null || true
	@test -f "$(VEC_LIB)" || { echo "vec0.dylib not found after extract"; ls -la $(VEC_DIR); exit 1; }
	@echo "    $(VEC_LIB)"

# ---------------------------------------------------------------------------
# Serving.
#
# Both engines bind to loopback only, never 0.0.0.0. ADR 0002 routes every
# model call, the local one included, through one egress chokepoint so that
# "which bytes left this machine" stays answerable by construction; a
# loopback-only bind is what keeps that true of the engine itself.
# ---------------------------------------------------------------------------

serve-llama: check-one-model $(GGUF_PATH) ## Serve the chat model on :8080 (llama.cpp)
	@echo "==> llama-server  $(GGUF_FILE)  ctx=$(CTX) kv=$(KV_TYPE) threads=$(THREADS)"
	llama-server \
		--model $(GGUF_PATH) \
		--host 127.0.0.1 --port $(LLAMA_PORT) \
		--ctx-size $(CTX) \
		--n-gpu-layers 999 \
		--threads $(THREADS) \
		--cache-type-k $(KV_TYPE) \
		--cache-type-v $(KV_TYPE) \
		$(if $(filter-out 0,$(N_CPU_MOE)),--n-cpu-moe $(N_CPU_MOE),) \
		--jinja

serve-embed: $(GGUF_DIR)/$(EMBED_FILE) ## Serve the embedding model on :8081 (llama.cpp)
	@echo "==> llama-server  $(EMBED_FILE)  (embeddings)"
	llama-server \
		--model $(GGUF_DIR)/$(EMBED_FILE) \
		--host 127.0.0.1 --port $(EMBED_PORT) \
		--embedding \
		--threads $(THREADS)

check-one-model:
	@test "$(MODEL)" != "all" || { echo "serve targets take a single MODEL (qwen or gemma), not 'all'"; exit 1; }

serve-omlx: ## Serve the MLX models on :8000 (oMLX)
	@echo "==> omlx serve  model-dir=$(MLX_DIR)  guard=$(OMLX_GUARD_GB)GB"
	omlx serve \
		--model-dir $(MLX_DIR) \
		--host 127.0.0.1 --port $(OMLX_PORT) \
		--memory-guard-gb $(OMLX_GUARD_GB)

# ---------------------------------------------------------------------------

doctor: ## Check prerequisites and report detected hardware
	@MODEL='$(MODEL)' GGUF_PATH='$(GGUF_PATH)' MLX_PATH='$(MLX_PATH)' \
	 CTX='$(CTX)' KV_TYPE='$(KV_TYPE)' VEC_LIB='$(VEC_LIB)' \
	 bash scripts/doctor.sh

smoke: ## Probe schema enforcement on both engines (PER-24 section 2)
	@LLAMA_PORT='$(LLAMA_PORT)' OMLX_PORT='$(OMLX_PORT)' \
	 bash scripts/smoke.sh

# ---------------------------------------------------------------------------

clean: ## Remove vendored binaries
	rm -rf vendor

clean-models: ## Remove downloaded weights (large -- asks first)
	@echo "This deletes $$(du -sh $(MODEL_DIR) 2>/dev/null | cut -f1) of weights from $(MODEL_DIR)/"
	@read -p "Continue? [y/N] " a; [ "$$a" = "y" ] || { echo "aborted"; exit 1; }
	rm -rf $(MODEL_DIR)
