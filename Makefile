SHELL       := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

MODEL_DIR   ?= $(HOME)/models
CHOICE_FILE := .model
MODEL_PORT  ?= $(or $(OMLX_PORT),8000)

UNAME_S     := $(shell uname -s)
UNAME_M     := $(shell uname -m)

# ADR 0005: oMLX on Apple Silicon, llama.cpp (CUDA) on the Linux desktop.
ifeq ($(UNAME_S)/$(UNAME_M),Darwin/arm64)
ENGINE      := omlx
SERVE_PREREQ := check-grammar
MODEL_API_KEY_VAR := OMLX_API_KEY
# oMLX loads each model from a direct subdirectory of MODEL_DIR holding a config.json.
MODEL_MARKER := config.json

# ADR 0092: chosen for this assistant, the default first. NOTE_ and FITS_ are what the client says about each; they hold
# no quote, "|" or ";". On a Mac about three quarters of the memory can hold the model, its context and the embedding
# model; the FITS_ below are estimates from the size.
MODELS_ALL := Qwen3.6-35B-A3B-4bit Qwen4-35B-A3B-MLX-4bit Qwen3.8-27B-4bit gemma-4-26b-a4b-it-4bit gemma-4-12B-it-4bit

NOTE_Qwen3.6-35B-A3B-4bit := The default.
FITS_Qwen3.6-35B-A3B-4bit := Mac with 36 GB of memory (estimate)
NOTE_Qwen4-35B-A3B-MLX-4bit := Newer than the default, for a Mac with a lot of memory.
FITS_Qwen4-35B-A3B-MLX-4bit := Mac with 64 GB of memory (estimate)
NOTE_Qwen3.8-27B-4bit := For a Mac with less memory than the default needs.
FITS_Qwen3.8-27B-4bit := Mac with 32 GB of memory (estimate)
NOTE_gemma-4-26b-a4b-it-4bit := Lighter to run than Qwen3.8 27B at about the same size.
FITS_gemma-4-26b-a4b-it-4bit := Mac with 32 GB of memory (estimate)
NOTE_gemma-4-12B-it-4bit := For a small machine. Not tried with this assistant yet.
FITS_gemma-4-12B-it-4bit := Mac with 16 GB of memory (estimate)

REPO_Qwen3.6-35B-A3B-4bit := mlx-community/Qwen3.6-35B-A3B-4bit
SIZE_Qwen3.6-35B-A3B-4bit := 20.4 GB

REPO_gemma-4-12B-it-4bit := mlx-community/gemma-4-12B-it-4bit
SIZE_gemma-4-12B-it-4bit := 6.8 GB

REPO_Qwen4-35B-A3B-MLX-4bit := unsloth/Qwen4-35B-A3B-MLX-4bit
SIZE_Qwen4-35B-A3B-MLX-4bit := 35.5 GB

REPO_Qwen3.8-27B-4bit := mlx-community/Qwen3.8-27B-4bit
SIZE_Qwen3.8-27B-4bit := 16.1 GB

REPO_gemma-4-26b-a4b-it-4bit := mlx-community/gemma-4-26b-a4b-it-4bit
SIZE_gemma-4-26b-a4b-it-4bit := 15.4 GB

# ADR 0017: the embedding model. oMLX serves it from MODEL_DIR next to the chat model; it
# recognises an embedding model by "embedding" in the directory name.
EMBED_MODEL   := Qwen3-Embedding-0.6B-8bit
EMBED_REPO    := mlx-community/Qwen3-Embedding-0.6B-8bit
EMBED_FILE    :=
# The backend names both models in each request; oMLX serves every model in MODEL_DIR on one port.
BACKEND_ENV = PA_ENGINE=omlx PA_MODEL_URL=http://127.0.0.1:$(MODEL_PORT) PA_MODEL="$$(cat $(CHOICE_FILE))" $(CATALOG_ENV) \
              PA_EMBEDDING_URL=http://127.0.0.1:$(MODEL_PORT) PA_EMBEDDING_MODEL=$(EMBED_MODEL)
else ifeq ($(UNAME_S),Linux)
ENGINE      := llama-cpp
SERVE_PREREQ = $(LLAMA_SERVER)
MODEL_API_KEY_VAR := LLAMA_API_KEY
MODEL_MARKER := *.gguf

# ADR 0092: chosen for this assistant, the default first. NOTE_ and FITS_ are what the client says about each; they hold
# no quote, "|" or ";". The speeds are the measurements next to each model's flags below (RTX 4070 12 GB, 32 GB RAM). The
# MoE models fit a 12 GB GPU with expert tensors on the CPU. Qwen3.8 is dense and fits only partly (NGL_<name>).
MODELS_ALL := Qwen3.6-35B-A3B-Q4_K_M Qwen4-35B-A3B-Q4_K_XL gemma-4-26b-a4b-it-Q4_K_M Qwen3.8-27B-Q4_K_M gemma-4-12b-it-qat-Q4_K_XL
# No longer in the list above, and still served from the HF cache and fetched by name.
MODELS_OLD := Inkling-2-Mini-Q4_K_M

NOTE_Qwen3.6-35B-A3B-Q4_K_M := The default.
FITS_Qwen3.6-35B-A3B-Q4_K_M := 12 GB graphics card and 32 GB of memory. Measured there: 55 to 64 tokens per second
NOTE_Qwen4-35B-A3B-Q4_K_XL := Newer and larger than the default.
FITS_Qwen4-35B-A3B-Q4_K_XL := 12 GB graphics card and 32 GB of memory. Measured there: about 50 tokens per second
NOTE_gemma-4-26b-a4b-it-Q4_K_M := A smaller download than the default.
FITS_gemma-4-26b-a4b-it-Q4_K_M := 12 GB graphics card and 32 GB of memory
NOTE_Qwen3.8-27B-Q4_K_M := For a larger graphics card. Slow on 12 GB.
FITS_Qwen3.8-27B-Q4_K_M := 24 GB graphics card (estimate). Measured on 12 GB: 5 to 8 tokens per second
NOTE_gemma-4-12b-it-qat-Q4_K_XL := For a small machine. Not tried with this assistant yet.
FITS_gemma-4-12b-it-qat-Q4_K_XL := 12 GB graphics card (estimate)

REPO_gemma-4-12b-it-qat-Q4_K_XL := unsloth/gemma-4-12B-it-qat-GGUF
FILE_gemma-4-12b-it-qat-Q4_K_XL := gemma-4-12B-it-qat-UD-Q4_K_XL.gguf
MMPROJ_gemma-4-12b-it-qat-Q4_K_XL := mmproj-F16.gguf
SIZE_gemma-4-12b-it-qat-Q4_K_XL := 6.9 GB

REPO_gemma-4-26b-a4b-it-Q4_K_M := unsloth/gemma-4-26B-A4B-it-GGUF
FILE_gemma-4-26b-a4b-it-Q4_K_M := gemma-4-26B-A4B-it-UD-Q4_K_M.gguf
MMPROJ_gemma-4-26b-a4b-it-Q4_K_M := mmproj-F16.gguf
SIZE_gemma-4-26b-a4b-it-Q4_K_M := 16.9 GB

# Split in two shards under UD-Q4_K_XL/; fetch moves them up, where the server looks for them.
REPO_Qwen4-35B-A3B-Q4_K_XL := unsloth/Qwen4-35B-A3B-GGUF
FILE_Qwen4-35B-A3B-Q4_K_XL := UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00001-of-00002.gguf UD-Q4_K_XL/Qwen4-35B-A3B-UD-Q4_K_XL-00002-of-00002.gguf
MMPROJ_Qwen4-35B-A3B-Q4_K_XL := mmproj-F16.gguf
SIZE_Qwen4-35B-A3B-Q4_K_XL := 36.2 GB

REPO_Qwen3.6-35B-A3B-Q4_K_M := unsloth/Qwen3.6-35B-A3B-GGUF
FILE_Qwen3.6-35B-A3B-Q4_K_M := Qwen3.6-35B-A3B-UD-Q4_K_M.gguf
MMPROJ_Qwen3.6-35B-A3B-Q4_K_M := mmproj-F16.gguf
SIZE_Qwen3.6-35B-A3B-Q4_K_M := 23.0 GB

REPO_Qwen3.8-27B-Q4_K_M := unsloth/Qwen3.8-27B-GGUF
FILE_Qwen3.8-27B-Q4_K_M := Qwen3.8-27B-UD-Q4_K_M.gguf
MMPROJ_Qwen3.8-27B-Q4_K_M := mmproj-F16.gguf
SIZE_Qwen3.8-27B-Q4_K_M := 16.5 GB

REPO_Inkling-2-Mini-Q4_K_M := unsloth/Inkling-2-Mini-GGUF
FILE_Inkling-2-Mini-Q4_K_M := Inkling-2-Mini-UD-Q4_K_M.gguf
MMPROJ_Inkling-2-Mini-Q4_K_M := mmproj-F16.gguf
SIZE_Inkling-2-Mini-Q4_K_M := 16.6 GB

# A catalog model already fetched with a plain `hf download` sits in the HF cache; use it from there.
HF_HUB ?= $(or $(HF_HUB_CACHE),$(HF_HOME:%=%/hub),$(HOME)/.cache/huggingface/hub)
cached_gguf = $(firstword $(wildcard $(HF_HUB)/models--$(subst /,--,$(REPO_$(1)))/snapshots/*/$(FILE_$(1))))
CACHED_NAMES := $(foreach m,$(MODELS_ALL) $(MODELS_OLD),$(if $(call cached_gguf,$(m)),$(m)))

# ADR 0017: the embedding model, served by a second llama-server on EMBED_PORT.
EMBED_MODEL   := Qwen3-Embedding-0.6B-Q8_0
EMBED_REPO    := Qwen/Qwen3-Embedding-0.6B-GGUF
EMBED_FILE    := Qwen3-Embedding-0.6B-Q8_0.gguf
# The backend names the model in each request; the router loads it (ADR 0024).
BACKEND_ENV = PA_ENGINE=llama-cpp PA_MODEL_URL=http://127.0.0.1:$(MODEL_PORT) PA_MODEL="$$(cat $(CHOICE_FILE))" $(CATALOG_ENV) \
              PA_EMBEDDING_URL=http://127.0.0.1:$(EMBED_PORT)
endif

# ADR 0092: the models the user can download in the client, as name|repository|size|files|note|fits; no files means all of them. A
# model that sits in the HF cache is left out: it is served from there.
CATALOG_ENV = PA_MODEL_DIR="$(MODEL_DIR)" \
              PA_MODEL_CATALOG='$(foreach m,$(filter-out $(CACHED_NAMES),$(MODELS_ALL)),$(m)|$(REPO_$(m))|$(SIZE_$(m))|$(FILE_$(m)) $(MMPROJ_$(m))|$(NOTE_$(m))|$(FITS_$(m));)'

LLAMA_CPP_TAG := v1.1.1
LLAMA_CPP_DIR := vendor/llama.cpp/$(LLAMA_CPP_TAG)
LLAMA_SERVER  := $(LLAMA_CPP_DIR)/build/bin/llama-server
# 89 is Ada, the RTX 4070.
CUDA_ARCH     ?= 89
# Arch puts nvcc in /opt/cuda, NVIDIA's packages in /usr/local/cuda. Without nvcc llama-server is built for the CPU.
NVCC          ?= $(firstword $(wildcard /opt/cuda/bin/nvcc /usr/local/cuda/bin/nvcc) $(shell command -v nvcc 2>/dev/null))

EMBED_PORT    ?= 8001
# The embedding server runs on the CPU and leaves the GPU to the chat model; `--device none` because -ngl 0 alone still
# takes ~300 MB of VRAM. Measured 2026-11-28 on v1.1.0: a Recall query takes 37 ms with 4 threads (20 with 8, 71 with 2,
# 4 on the GPU), 64 ms while Inkling 2 Mini decodes, which still writes 28.7 tok/s; 200 statements take 9.3 s (0.4 on the
# GPU). EMBED_NGL=99 puts it back on the GPU (1.2 GB).
EMBED_NGL     ?= 0
EMBED_THREADS ?= 4

# llama-server tuning for the desktop: RTX 4070 12 GB, Ryzen 7 7800X3D (8 cores), 32 GB RAM.
# ADR 0024: the chat llama-server runs in router mode and loads one model of MODEL_DIR at a time, so each model gets
# its own flags in the generated preset. Override one on the command line, e.g. `make serve NGL_Qwen3.8-27B-Q4_K_M=30`.
# A MoE model with CPU_MOE_<name> puts every layer on the GPU and the expert tensors of the first N layers on the CPU;
# CPU_OT_<name>, when set, takes its place and puts the tensors matching that regex on the CPU instead;
# a model with NGL_<name> puts that many layers on the GPU; any other model is sized by llama-server's --fit.
# ponytail: every expert layer on the CPU is safe on 12 GB; lower CPU_MOE_<name> until VRAM is full for speed.
# Measured 2026-11-28 on v1.1.0 with the embedding server on the CPU and ~1.0 GB of desktop apps, vision projector on the
# GPU, a 920x2000 screenshot and a 24.8k-token prompt: 28 peaks at 11.0 GB, prefills 739 tok/s, decodes 55-64 and reads
# the screenshot in 2.5 s; 27 peaks at 11.4 GB for 1 tok/s more; 26 runs out of memory on the long prompt.
CPU_MOE_Qwen3.6-35B-A3B-Q4_K_M ?= 28
# Qwen4 35B-A3B (41 blocks, 36 GB), measured the same way; each block's experts take ~420 MB.
# Measured 2026-12-05 on v1.1.1 under the same conditions with a 920x2000 test image and a 22.4k-token prompt:
# 31 peaks at 10.9 GB, prefills 590 tok/s and decodes 48-53; 30 peaks at 11.5 GB for no gain; 29 runs out of memory on
# the image; 41 peaks at 5.9 GB and decodes 41-44. Its MTP head (unsloth's MTP/ folder) is left out: at 37 it cost
# 2.3 GB, accepted 34% of drafts, decoded no faster and read the image in 35 s instead of 13.
# Re-measured 2026-12-05 at 131072 context, ubatch 2048, a 920x2000 image and a 21.7k-token prompt: every expert on the
# CPU plus a 3072 MiB GPU expert cache peaks at 11.1 GB and decodes 52-53 (33 decodes 47-48); a 4096 MiB cache runs out
# of memory on the image. MTP with 2 drafts at 40 decodes 51-52 and does not fit next to a cache.
CPU_MOE_Qwen4-35B-A3B-Q4_K_XL ?= 99
PRESET_Qwen4-35B-A3B-Q4_K_XL ?= moe-cache-mib=3072 moe-cache-cpu-share=0.5
CPU_MOE_gemma-4-26b-a4b-it-Q4_K_M ?= 99
# Inkling 2 Mini has 24 blocks and runs blocks 6-17 three times, so CPU_MOE above 24 changes nothing; each block's
# experts take ~790 MB.
# Every attention layer adds a relative-position bias to the scores. Since v1.1.0 (#33053) the Inkling graph hands it to
# flash attention as an indexed bias, but only the CPU kernel takes that (#33016); CUDA still refuses it, so on the GPU
# the bias is materialised per head into the mask and the compute buffer grows with the ubatch (424 MB at 64, 846 MB at
# 128, as on b12721). KV on the CPU (-nkvo) gets the dense mask too. Measured 2026-11-28 on v1.1.0 next to the
# embedding server, 32k context, q8_0 KV, vision projector on the GPU, a 1440x900 screenshot and a 30.4k-token prompt:
# with op offload no ubatch from 64 to 512 loads (5.0 GB compute buffer at 64, 7.8 GB at 512), so it is off. 14/64 peaks
# at 11.7 GB: prefill 61 tok/s, decode 25 (29 on short prompts), image 13 s. 14/128 has no room left for the vision
# projector; 12/64 does not load. On b12721 (2026-11-25) 16/128 and 16/256 prefilled 54-56, 18/128 45. A small ubatch
# with fewer experts on the CPU wins because prefill is CPU-bound. Re-measured 2026-11-28 with the embedding server on
# the CPU and ~1.0 GB of desktop apps: 14/64 peaks at 11.2 GB, prefills 61 tok/s, decodes 25 (28 short), image 14 s;
# 13/64 peaks at 11.6 GB (67 tok/s, decode 26) and leaves too little for the desktop; 12/64 still does not load.
CPU_MOE_Inkling-2-Mini-Q4_K_M ?= 14
# Blocks 6-17 run three times per token, so their experts are the ones to keep on the GPU: CPU_OT_ puts the experts of
# blocks 0-5 and 18-23 on the CPU (`make serve CPU_OT_Inkling-2-Mini-Q4_K_M=` goes back to CPU_MOE). Measured 2026-11-29
# on v1.1.0, 32k context, q8_0 KV, ubatch 64, vision projector on the GPU, an 8.4k-token prompt with a cargo build
# loading the CPU and no embedding server: 14 prefills 41-55 tok/s, decodes 24-25 and peaks at 11.2 GB; GPU 6-17 prefills
# 147-169, decodes 36 and peaks at 11.3 GB; GPU 6-16 (`blk\.([0-5]|1[7-9]|2[0-3])\.ffn_.*_exps.*`) prefills 137, decodes
# 34-35 and peaks at 10.75 GB. Re-measured next to the embedding server with ~1.3 GB of desktop apps: GPU 6-17 prefills
# an 8.3k-token prompt at 146-150 tok/s (14: 61), decodes 33-34 (14: 26), reads a 1440x900 screenshot in 5.4 s at
# 37 tok/s and prefills a 29.7k-token prompt at 132 tok/s, decoding 32, all within 11.8 GB.
CPU_OT_Inkling-2-Mini-Q4_K_M ?= blk\.([0-5]|1[89]|2[0-3])\.ffn_.*_exps.*
# Unsloth's sampling. The model always thinks and its template ignores enable_thinking; at the template's default effort
# (0.9) a small coding request spent all 2000 tokens, at low 163 in all with the same answer.
PRESET_Inkling-2-Mini-Q4_K_M ?= ubatch-size=64 no-op-offload=true temp=1.0 top-p=1.0 top-k=0 min-p=0 reasoning-effort=low
# Qwen3.8 27B is dense: each layer off the GPU costs decode speed. Measured 2026-11-11 next to the embedding server
# (2.6 GB), 32k context, q8_0 KV, ubatch 512: with MTP 24 layers fill 11.8 GB and decode 7-9 tok/s (26 does not load);
# without MTP 32 layers fill 11.7 GB and decode 4.6 tok/s. A ubatch of 1024 decodes no faster and costs ~375 MB.
# The vision projector (885 MB) needs the GPU too: on the CPU a 920x2000 screenshot took 6.5 minutes to read. Measured
# 2026-11-21 with it on the GPU: with MTP 18 layers fill 11.4 GB, read that screenshot in 6.5 s and decode 5.2 tok/s
# (20 runs out of memory on the image); without MTP 26 layers fill 11.4 GB, 5.6 s and 4.1 tok/s.
# Re-measured 2026-11-28 on v1.1.0 with a 920x2000 screenshot: with MTP 22 layers fill 11.6 GB, read it in 5.6 s and
# decode 7.6-8.5 tok/s against 6.3-7.4 at 18 (24 crashes on the image); without MTP 28 layers fill 11.7 GB, 5.1 s and
# 4.7-5.0 tok/s against 4.5-4.6 at 26 (30 crashes on the image).
# Re-measured 2026-11-28 with the embedding server on the CPU and ~1.0 GB of desktop apps, that screenshot and a
# 24.8k-token prompt: with MTP 26 layers peak at 11.3 GB, prefill 555 tok/s, decode 7.2-8.1 and read it in 4.4 s
# (24: 10.9 GB, 5.8-8.1 tok/s); without MTP 32 layers peak at 11.3 GB, 606 tok/s, 4.6-5.4 tok/s and 3.8 s.
NGL_Qwen3.8-27B-Q4_K_M ?= $(if $(filter 1,$(LLAMA_MTP)),26,32)
# The model card's sampling for non-thinking mode, which the backend uses (enable_thinking is off by default).
PRESET_Qwen3.8-27B-Q4_K_M ?= ubatch-size=512 temp=0.7 top-p=0.8 top-k=20 min-p=0 presence-penalty=1.5
# 1 drafts tokens with the MTP head in <model dir>/mtp/*.gguf, for the models that have one.
LLAMA_MTP       ?= 1
LLAMA_CTX       ?= 32768
LLAMA_KV_TYPE   ?= q8_0
LLAMA_THREADS   ?= 8

# Models live in the *direct* subdirectories of MODEL_DIR. Searching deeper would report
# models the server cannot load.
PRESENT_NAMES = { { find "$(MODEL_DIR)" -mindepth 2 -maxdepth 2 -name '$(MODEL_MARKER)' 2>/dev/null || true; } \
                  | sed 's|/[^/]*$$||; s|.*/||'; printf '%s\n' $(CACHED_NAMES); } | sed '/^$$/d; /^$(EMBED_MODEL)$$/d' | sort -u

.PHONY: wire-samples whisper searxng demo demo-backend demo-reset android android-bundle android-install android-test android-device-test android-contract download fetch llama-server embed-model help setup deps deps-omlx deps-llama-cpp check-platform check-metal check-kernels check-grammar serve choose run forget-model models clean dev backend assistant build release test lint fmt check gmail-consent tui eval-prefix-reuse \
        desktop desktop-install desktop-dev desktop-client desktop-update tauri-cli stack tag-release stable-checkout

help: ## Show this help
	@echo "personal-assistant -- local inference setup ($(ENGINE))"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Variables:  MODEL_DIR=$(MODEL_DIR)  MODEL_PORT=$(MODEL_PORT)"

setup: deps ## Install the model server (oMLX or llama.cpp)
	@echo ""
	@echo "Setup complete. Next: make serve"

check-platform:
	@[ -n "$(ENGINE)" ] || { \
	  echo "This setup supports Darwin/arm64 (oMLX) and Linux (llama.cpp), not $(UNAME_S)/$(UNAME_M)."; \
	  exit 1; \
	}

deps: check-platform ## Install the model server and the HF CLI
	@$(MAKE) --no-print-directory deps-$(ENGINE)

# Without its custom kernels oMLX runs Qwen3.5/3.6/4 and Gemma on slower generic paths; building them needs full Xcode.
deps-omlx: check-metal
	brew install hf
	brew tap jundot/omlx https://github.com/jundot/omlx
	@echo "==> oMLX builds its Rust packages and Metal kernels from source: expect several minutes without output"
	@if ! brew list omlx >/dev/null 2>&1; then brew install jundot/omlx/omlx --with-custom-kernel; \
	 elif ! $(MAKE) -s check-kernels >/dev/null 2>&1; then brew reinstall jundot/omlx/omlx --with-custom-kernel; fi
	$$(brew --prefix omlx)/libexec/bin/pip install 'xgrammar==0.2.3' 'apache-tvm-ffi==0.1.11'
	@$(MAKE) --no-print-directory check-grammar

# Arch/CachyOS packages. nvcc lands in /opt/cuda/bin, which a fresh install has not put on PATH yet.
deps-llama-cpp:
	sudo pacman -S --needed base-devel cmake git cuda python-pipx
	pipx install huggingface_hub
	pipx ensurepath
	@$(MAKE) --no-print-directory $(LLAMA_SERVER)

llama-server: $(LLAMA_SERVER) ## Build llama-server only, with the packages already installed (install.sh does this off Arch)

# Built from a pinned release tag: CUDA for this GPU only when nvcc is present, llama-server only.
$(LLAMA_SERVER):
	@echo "==> llama.cpp $(LLAMA_CPP_TAG) $(if $(NVCC),with CUDA (arch $(CUDA_ARCH)),for the CPU: no nvcc found)"
	@[ -d "$(LLAMA_CPP_DIR)" ] || git clone --depth 1 --branch $(LLAMA_CPP_TAG) https://github.com/ggml-org/llama.cpp $(LLAMA_CPP_DIR)
	cmake -S $(LLAMA_CPP_DIR) -B $(LLAMA_CPP_DIR)/build -DCMAKE_BUILD_TYPE=Release \
		$(if $(NVCC),-DGGML_CUDA=ON -DCMAKE_CUDA_ARCHITECTURES=$(CUDA_ARCH) -DCMAKE_CUDA_COMPILER=$(NVCC),-DGGML_CUDA=OFF)
	cmake --build $(LLAMA_CPP_DIR)/build --target llama-server -j

check-metal: ## Check full Xcode and its Metal toolchain are there to build oMLX's custom kernels
	@xcrun metal --version >/dev/null 2>&1 || { \
	  red=$$'\033[1;31m'; bold=$$'\033[1m'; off=$$'\033[0m'; \
	  printf '\n%s✗ oMLX needs the Metal compiler to build its custom kernels, and it is missing.%s\n' "$$red" "$$off"; \
	  if [ -d /Applications/Xcode.app ]; then printf '%sRun this, then try again:%s\n' "$$red" "$$off"; \
	  else printf '%sInstall Xcode from the App Store (the Command Line Tools are not enough), then run:%s\n' "$$red" "$$off"; fi; \
	  printf '\n  %ssudo xcode-select -s /Applications/Xcode.app && sudo xcodebuild -license accept && xcodebuild -downloadComponent MetalToolchain%s\n\n' "$$bold" "$$off"; \
	  exit 1; \
	} >&2

check-kernels: ## Check oMLX was installed with its custom kernels
	@brew info --json=v2 omlx | python3 -c 'import json, sys; i = json.load(sys.stdin)["formulae"][0]["installed"]; \
	  sys.exit(0 if i and "--with-custom-kernel" in i[0]["used_options"] else 1)' || { \
	  echo "oMLX is not installed with its custom kernels; 'make deps' reinstalls it with them."; exit 1; }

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

embed-model: ## Download the embedding model (ADR 0017)
	@if [ -f "$(MODEL_DIR)/$(EMBED_MODEL)/.download-complete" ]; then \
	  echo "==> $(EMBED_MODEL) is on disk"; \
	else \
	  echo "==> downloading $(EMBED_REPO)"; \
	  hf download "$(EMBED_REPO)" $(EMBED_FILE) --local-dir "$(MODEL_DIR)/$(EMBED_MODEL)"; \
	  touch "$(MODEL_DIR)/$(EMBED_MODEL)/.download-complete"; \
	fi

download: choose embed-model ## Download the chosen model and the embedding model without serving
	@$(MAKE) --no-print-directory fetch MODEL="$$(cat $(CHOICE_FILE))"

serve: choose embed-model $(SERVE_PREREQ) ## Serve the model on :8000 and the embedding model (asks what to fetch first time)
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

# ADR 0024: the chat llama-server serves every chat model in MODEL_DIR from this preset and names each by its directory.
# Its own cache directory stays empty, so the router does not also list the GGUFs in the Hugging Face cache.
ROUTER_DIR    := .llama-router
ROUTER_PRESET := $(ROUTER_DIR)/models.ini
ROUTER_NAMES   = $(shell $(PRESENT_NAMES))
# One preset section: the first top-level .gguf of the model directory (mtp/ and mmproj files are not models), the
# catalog file in the HF cache otherwise, and the model's flags. The model in .model loads at start.
define router_preset
gguf=$$({ find "$(MODEL_DIR)/$(1)" -maxdepth 1 -name '*.gguf' ! -name 'mmproj*' 2>/dev/null || true; } | sort | head -1); \
[ -n "$$gguf" ] || gguf="$(call cached_gguf,$(1))"; \
mtp=$$({ find "$(MODEL_DIR)/$(1)/mtp" -maxdepth 1 -name '*.gguf' 2>/dev/null || true; } | sort | head -1); \
mmproj=$$({ find "$(MODEL_DIR)/$(1)" -maxdepth 1 -name 'mmproj*.gguf' 2>/dev/null || true; } | sort | head -1); \
if [ -n "$$gguf" ]; then \
  printf '\n[%s]\nmodel = %s\n' "$(1)" "$$gguf"; \
  [ -z "$$mmproj" ] || printf 'mmproj = %s\n' "$$mmproj"; \
  $(if $(CPU_OT_$(1)),echo 'n-gpu-layers = 99'; echo 'override-tensor = $(CPU_OT_$(1))=CPU';,$(if $(CPU_MOE_$(1)),echo 'n-gpu-layers = 99'; echo 'n-cpu-moe = $(CPU_MOE_$(1))';,$(if $(NGL_$(1)),echo 'n-gpu-layers = $(NGL_$(1))';))) \
  $(foreach kv,$(PRESET_$(1)),echo '$(subst =, = ,$(kv))';) \
  $(if $(filter 1,$(LLAMA_MTP)),[ -z "$$mtp" ] || printf 'spec-type = draft-mtp\nmodel-draft = %s\nn-gpu-layers-draft = all\nspec-draft-n-max = 3\n' "$$mtp";) \
  $(if $(filter $(1),$(MODEL)),echo 'load-on-startup = true';) \
fi;
endef

fetch:
	@present=$$($(PRESENT_NAMES)); \
	if [ -f "$(MODEL_PATH)/.download-complete" ]; then \
	  echo "==> $(MODEL) is on disk"; \
	elif [ -n "$(call cached_gguf,$(MODEL))" ]; then \
	  echo "==> $(MODEL) is in the HF cache"; \
	elif [ -z "$(REPO_$(MODEL))" ]; then \
	  if printf '%s\n' $$present | grep -qx "$(MODEL)"; then \
	    echo "==> $(MODEL) is on disk"; \
	  else \
	    echo "'$(MODEL)' is not in $(MODEL_DIR) and no download is known for it."; \
	    echo "Known downloads: $(MODELS_ALL)"; \
	    echo "The server loads each model from a direct subdirectory of $(MODEL_DIR)"; \
	    echo "holding its $(MODEL_MARKER) -- a model nested deeper will not be found."; \
	    echo "Run 'make forget-model' to pick again."; \
	    exit 1; \
	  fi; \
	elif [ -d "$(MODEL_PATH)" ]; then \
	  echo "==> resuming $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" $(FILE_$(MODEL)) --local-dir "$(MODEL_PATH)"; \
	  for f in $(FILE_$(MODEL)); do [ "$$f" = "$${f##*/}" ] || mv -f "$(MODEL_PATH)/$$f" "$(MODEL_PATH)/"; done; \
	  touch "$(MODEL_PATH)/.download-complete"; \
	else \
	  echo "==> downloading $(REPO_$(MODEL))"; \
	  hf download "$(REPO_$(MODEL))" $(FILE_$(MODEL)) --local-dir "$(MODEL_PATH)"; \
	  for f in $(FILE_$(MODEL)); do [ "$$f" = "$${f##*/}" ] || mv -f "$(MODEL_PATH)/$$f" "$(MODEL_PATH)/"; done; \
	  touch "$(MODEL_PATH)/.download-complete"; \
	fi; \
	if [ -n "$(MMPROJ_$(MODEL))" ] && [ ! -f "$(MODEL_PATH)/$(MMPROJ_$(MODEL))" ]; then \
	  echo "==> downloading the vision projector of $(MODEL)"; \
	  hf download "$(REPO_$(MODEL))" $(MMPROJ_$(MODEL)) --local-dir "$(MODEL_PATH)" \
	    || echo "warning: no vision projector, so the model cannot read images. 'make fetch' tries again."; \
	fi

# ADR 0031: the model server runs offline. The download above is the only step that reaches the Hugging Face hub; the
# server itself gets no hub access, no telemetry and no MCP config from the environment (oMLX would offer the model the
# tools of every MCP server in it). The server listens on loopback only.
OFFLINE_ENV := env -u OMLX_MCP_CONFIG HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1 HF_DATASETS_OFFLINE=1 \
               HF_HUB_DISABLE_TELEMETRY=1 DO_NOT_TRACK=1 LLAMA_OFFLINE=1

run: fetch
ifeq ($(ENGINE),omlx)
	@echo "==> omlx serve  model-dir=$(MODEL_DIR)  port=$(MODEL_PORT)"
	@echo "    every model in that directory is served; the client names one per request"
	$(OFFLINE_ENV) omlx serve \
		--model-dir $(MODEL_DIR) \
		--host 127.0.0.1 --port $(MODEL_PORT)
else
	@echo "==> llama-server router  models=$(ROUTER_NAMES)  first=$(MODEL)  port=$(MODEL_PORT)"
	@echo "    embedding=$(EMBED_MODEL)  port=$(EMBED_PORT)"
	@mkdir -p $(ROUTER_DIR)/cache
	@{ echo 'version = 1'; echo '[*]'; \
	  echo 'flash-attn = on'; echo 'jinja = true'; echo 'ctx-size = $(LLAMA_CTX)'; echo 'threads = $(LLAMA_THREADS)'; \
	  echo 'cache-type-k = $(LLAMA_KV_TYPE)'; echo 'cache-type-v = $(LLAMA_KV_TYPE)'; \
	  $(foreach m,$(ROUTER_NAMES),$(call router_preset,$(m))) \
	} > $(ROUTER_PRESET)
	@grep -qxF '[$(MODEL)]' $(ROUTER_PRESET) || { echo "no .gguf in $(MODEL_PATH) or the HF cache -- run 'make forget-model' to pick again."; exit 1; }
	@trap 'kill $$(jobs -p) 2>/dev/null' EXIT; \
	$(OFFLINE_ENV) $(LLAMA_SERVER) -m "$(MODEL_DIR)/$(EMBED_MODEL)/$(EMBED_FILE)" \
		--host 127.0.0.1 --port $(EMBED_PORT) \
		--embedding --pooling last -ngl $(EMBED_NGL) $(if $(filter 0,$(EMBED_NGL)),--device none) -t $(EMBED_THREADS) -fa on -c 2048 -b 2048 -ub 2048 & \
	set -x; $(OFFLINE_ENV) LLAMA_CACHE="$(CURDIR)/$(ROUTER_DIR)/cache" $(LLAMA_SERVER) \
		--models-preset $(ROUTER_PRESET) --models-max 1 \
		--host 127.0.0.1 --port $(MODEL_PORT) & \
	wait -n
endif

else

run fetch:
	@echo "make $@ needs MODEL=<name> -- use 'make serve' or 'make download' instead."; exit 1

endif

# Succeeds when the model server answers on MODEL_PORT. oMLX binds the port about a minute before it accepts connections,
# and a connection in that window hangs until the backend's 2 s connect timeout. Any status counts as an answer except
# 503, which llama-server sends while it loads the model; a 401 for a missing API key must not keep the backend waiting.
MODEL_UP = { code=$$(curl -s -m 5 -o /dev/null -w '%{http_code}' $${$(MODEL_API_KEY_VAR):+-H "Authorization: Bearer $$$(MODEL_API_KEY_VAR)"} http://127.0.0.1:$(MODEL_PORT)/v1/models); [ "$$code" != 000 ] && [ "$$code" != 503 ]; }

# Succeeds when something listens on MODEL_PORT, also while it is still loading and does not answer yet.
MODEL_LISTENING = (exec 3<>/dev/tcp/127.0.0.1/$(MODEL_PORT)) 2>/dev/null

# macOS ships bash 3.2, which has no `wait -n`; poll the three processes instead.
# Check each pid on its own: `kill -0 a b c` succeeds while any one of them is alive.
# A model server that already listens (the desktop app's, or `make serve` in another terminal) is used, and `kill 0`
# does not reach it: it runs in a process group of its own.
dev: choose client/node_modules ## Run the model server (or use a running one), the dev backend (:8090) and the client (:5173)
	@trap 'kill 0' EXIT; \
	pids=""; \
	if $(MODEL_LISTENING); then \
	  echo "==> a model server listens on :$(MODEL_PORT); using it, and leaving it running afterwards"; \
	else \
	  (make serve) & pids=$$!; \
	fi; \
	(echo "==> the backend starts when the model server answers on :$(MODEL_PORT)"; \
	 until $(MODEL_UP); do sleep 2; done; \
	 $(MAKE) --no-print-directory backend) & pids="$$pids $$!"; \
	(cd client && npm run dev) & pids="$$pids $$!"; \
	while :; do \
	  for p in $$pids; do kill -0 $$p 2>/dev/null || { echo "a dev process stopped -- stopping the others"; exit 1; }; done; \
	  sleep 1; \
	done

# The Rust backend for development (the Cargo workspace in crates/), against the model server `make serve` runs: the
# engine and model follow the platform and the stored choice. Loads .env, and turns the Gmail Connector on when it holds
# GMAIL_REFRESH_TOKEN (ADR 0022). Reads config.toml at the repository root when present (see config.example.toml) and
# the PA_* overrides. It listens on 8090, keeps dev.db at the repository root unless PA_DB_PATH says otherwise, and
# writes the Notebook to dev-notebook/ unless DEV_NOTEBOOK_PATH says otherwise, so development data never mixes with
# yours. The Gmail Connector is built first, so the backend finds it next to its own binary.
backend: ## Run the dev backend on :8090 with dev.db, against the model server
	@$(if $(filter omlx,$(ENGINE)),[ -f $(CHOICE_FILE) ] || { echo "no model chosen -- run 'make serve' first"; exit 1; };) \
	set -a; [ -f .env ] && . ./.env; set +a; \
	[ -n "$${GMAIL_REFRESH_TOKEN:-}" ] && export PA_GMAIL_ENABLED=true; \
	export NOTEBOOK_PATH="$${DEV_NOTEBOOK_PATH:-dev-notebook}"; \
	cargo build --bin connector-gmail; \
	$(BACKEND_ENV) cargo run --bin personal-assistant

# Demo mode (ADR 0073): the backend with real inference over the fixture data in demo/, on DEMO_PORT, and the client on
# DEMO_CLIENT_PORT against it. Mail, the calendar and Todoist answer from demo/*.json; nothing reaches Google or Todoist and no
# secret is read (.env is loaded for the model server's API key only; demo mode ignores the rest). Web search is real:
# SearXNG is started as for `make assistant`. The database, the Notebook and a copy of demo/vault are kept in .demo/;
# `make demo-reset` starts again. Everything listens on loopback. From another device on the tailnet:
# `tailscale serve --bg --https=10000 15173` and open https://<machine>.<tailnet>.ts.net:10000; demo/demo.toml trusts the
# tailnet name on any port. Without Tailscale, forward the port: `ssh -L 15173:127.0.0.1:15173 <this machine>`.
DEMO_PORT ?= 8095
# Apart from `make dev` (5173) and your own assistant's client (14173); --strictPort stops instead of moving, so
# `tailscale serve` never points at another client.
DEMO_CLIENT_PORT ?= 15173

demo: choose client/node_modules ## Run the model server (or use a running one), the demo backend (:8095) and the demo client (:15173)
	@trap 'kill 0' EXIT; \
	pids=""; \
	if $(MODEL_LISTENING); then \
	  echo "==> a model server listens on :$(MODEL_PORT); using it, and leaving it running afterwards"; \
	else \
	  (make serve) & pids=$$!; \
	fi; \
	(echo "==> the demo backend starts when the model server answers on :$(MODEL_PORT)"; \
	 until $(MODEL_UP); do sleep 2; done; \
	 $(MAKE) --no-print-directory demo-backend) & pids="$$pids $$!"; \
	(cd client && BACKEND_URL=http://127.0.0.1:$(DEMO_PORT) npm run dev -- --port $(DEMO_CLIENT_PORT) --strictPort) & pids="$$pids $$!"; \
	while :; do \
	  for p in $$pids; do kill -0 $$p 2>/dev/null || { echo "a demo process stopped -- stopping the others"; exit 1; }; done; \
	  sleep 1; \
	done

demo-backend: ## Run only the demo backend on :8095 (fixture mail, calendar, tasks and vault), after `make serve`
	@$(if $(filter omlx,$(ENGINE)),[ -f $(CHOICE_FILE) ] || { echo "no model chosen -- run 'make serve' first"; exit 1; };) \
	set -a; [ -f .env ] && . ./.env; set +a; \
	if $(RUNTIME) info >/dev/null 2>&1; then \
	  $(COMPOSE) up -d --wait searxng || echo "warning: SearXNG did not start, so web search fails until 'make searxng' works"; \
	else \
	  echo "note: $(RUNTIME) is not running, so web search fails in the demo. Start it, then 'make searxng'."; \
	fi; \
	$(BACKEND_ENV) PA_CONFIG=demo/demo.toml PA_DEMO=true PA_PORT=$(DEMO_PORT) cargo run --bin personal-assistant

demo-reset: ## Delete the demo's database, Notebook and Vault copy (.demo/), so the next demo starts from the fixtures
	rm -rf .demo

# ADR 0056: speech to text for the voice notes of the Android app, by whisper.cpp's whisper-server on loopback. The
# backend starts and stops one itself (ADR 0068), installed from the client's Settings; this target runs one in a
# terminal instead, which the backend uses and never stops. The download below is the only step that reaches the
# network; the server itself makes no outbound call. large-v3-turbo is 1.6 GB on disk and handles Dutch and English;
# WHISPER_MODEL=small (0.5 GB) fits next to a large chat model.
WHISPER_MODEL ?= large-v3-turbo
WHISPER_PORT  ?= 8002
WHISPER_FILE  := $(MODEL_DIR)/whisper/ggml-$(WHISPER_MODEL).bin

whisper: ## Serve speech to text for voice notes on :8002 (fetches the Whisper model the first time)
	@command -v whisper-server >/dev/null || { echo "whisper-server not found -- install whisper.cpp (macOS: brew install whisper-cpp)"; exit 1; }
	@[ -f "$(WHISPER_FILE)" ] || { \
	  echo "==> fetching ggml-$(WHISPER_MODEL).bin to $(WHISPER_FILE)"; \
	  mkdir -p "$(dir $(WHISPER_FILE))"; \
	  curl -L --fail -o "$(WHISPER_FILE).part" "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-$(WHISPER_MODEL).bin"; \
	  mv "$(WHISPER_FILE).part" "$(WHISPER_FILE)"; }
	@echo "==> whisper-server  model=$(WHISPER_MODEL)  port=$(WHISPER_PORT)"
	whisper-server -m "$(WHISPER_FILE)" --host 127.0.0.1 --port $(WHISPER_PORT) -l auto

# ADR 0054: SearXNG for the web search Connector, in a container on 127.0.0.1:8888 (docker-compose.yml).
COMPOSE ?= docker compose

# $(call web_search,key): a shell command that prints key of [connectors.web_search] in $$conf, quotes removed.
web_search = awk '/^\[/ { s = ($$0 =="[connectors.web_search]") } s && /^$(1)[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); gsub(/"/, ""); print; exit }' "$$conf" 2>/dev/null

RUNTIME := $(firstword $(COMPOSE))
runtime_down = echo "$(RUNTIME) is not installed or not running. Start Docker Desktop, OrbStack or colima, or use Podman: make searxng COMPOSE=\"podman compose\""

searxng: ## Run SearXNG for web search on :8888 in Docker (COMPOSE="podman compose" for Podman)
	@$(RUNTIME) info >/dev/null 2>&1 || { $(runtime_down); exit 1; }
	$(COMPOSE) up -d --wait searxng

# ADR 0056, ADR 0044: the Android app, the client on Android that also records voice notes. Sideloaded over USB; the debug key signs it and no store sees it.
ANDROID_HOME ?= $(HOME)/Library/Android/sdk
ANDROID_APK  := android/app/build/outputs/apk/release/app-release.apk
ANDROID_AAB  := android/app/build/outputs/bundle/release/app-release.aab

android: ## Build the Android app: the client, and voice notes from the side button
	cd android && ANDROID_HOME="$(ANDROID_HOME)" ./gradlew assembleRelease
	@echo "==> $(ANDROID_APK)"

android-bundle: ## Build the Android app bundle for Google Play, signed with the upload key in ~/.android
	cd android && ANDROID_HOME="$(ANDROID_HOME)" ./gradlew bundleRelease
	@echo "==> $(ANDROID_AAB)"

# lint: the app installs from Android 12 on, and lint is what knows a call that a later Android brought (NewApi).
android-test: ## Run the unit tests and lint of the Android app
	cd android && ANDROID_HOME="$(ANDROID_HOME)" ./gradlew testDebugUnitTest lintDebug

# The bridge on a real WebView (BridgeRoundTripTest): needs a phone on USB debugging or a running emulator, unlocked.
# It installs the development build, which lives beside the user's own app.
android-device-test: ## Run the Android app's tests on a connected device or emulator
	cd android && ANDROID_HOME="$(ANDROID_HOME)" ./gradlew connectedDebugAndroidTest

# ADR 0044: the client in the app and the app's bridge must agree (client/src/ui/android-bridge). Run after a change to
# either side; the browser tests start their own dev server with the fake backend on :5199.
android-contract: ## Check the client and the Android app against their bridge contract, both sides
	cd android && ANDROID_HOME="$(ANDROID_HOME)" ./gradlew testDebugUnitTest --tests '*BridgeContractTest' --tests '*PhoneSettingsTest' --tests '*PaletteTest'
	cd client && npx vitest run src/ui/android src/ui/PhoneSettingsSection src/ui/SessionsPanel && npx playwright test e2e/android.spec.ts

android-install: android ## Build the Android app and install it on the phone on USB
	"$(ANDROID_HOME)/platform-tools/adb" install -r $(ANDROID_APK)

# Your own assistant: a release build on 18080 whose database lives outside the checkout, in ASSISTANT_DATA, so a coding
# agent working in the repository does not come across it (.claude/settings.json also denies reading it). The Notebook
# is the configured one (~/vaults/assistant by default). On the first start it moves a database that an older checkout
# kept in the repository there. The database is encrypted with SQLCipher (ADR 0030): the key is in the login Keychain on
# macOS and in ASSISTANT_KEY_FILE elsewhere, and the backend encrypts a plain database it finds in place.
ASSISTANT_DATA ?= $(or $(XDG_DATA_HOME),$(HOME)/.local/share)/personal-assistant
ASSISTANT_DB   := $(ASSISTANT_DATA)/personal-assistant.db
CHECKOUT_DBS   := personal-assistant.db rust/personal-assistant.db server/build/personal-assistant.sqlite
ASSISTANT_KEY_FILE ?= $(or $(XDG_CONFIG_HOME),$(HOME)/.config)/personal-assistant/database.key
ifeq ($(UNAME_S),Darwin)
ASSISTANT_ENCRYPTION ?= keychain
else
ASSISTANT_ENCRYPTION ?= key-file
endif

assistant: ## Run your own assistant on :18080, its encrypted database in ~/.local/share/personal-assistant; starts SearXNG for web search
	@$(if $(filter omlx,$(ENGINE)),[ -f $(CHOICE_FILE) ] || { echo "no model chosen -- run 'make serve' first"; exit 1; };) \
	mkdir -p "$(ASSISTANT_DATA)"; \
	if [ ! -e "$(ASSISTANT_DB)" ]; then \
	  for f in $(CHECKOUT_DBS); do \
	    [ -f "$$f" ] || continue; \
	    echo "==> moving $$f to $(ASSISTANT_DB)"; \
	    mv "$$f" "$(ASSISTANT_DB)"; \
	    for x in -wal -shm -journal; do [ ! -f "$$f$$x" ] || mv "$$f$$x" "$(ASSISTANT_DB)$$x"; done; \
	    break; \
	  done; \
	fi; \
	for f in $(CHECKOUT_DBS); do \
	  [ ! -f "$$f" ] || echo "warning: $$f is still in the checkout, where a coding agent can read it. Move or delete it."; \
	done; \
	set -a; [ -f .env ] && . ./.env; set +a; \
	[ -n "$${GMAIL_REFRESH_TOKEN:-}" ] && export PA_GMAIL_ENABLED=true; \
	conf="$${PA_CONFIG:-config.toml}"; \
	search="$${PA_WEB_SEARCH_ENABLED:-$$($(call web_search,enabled))}"; \
	url="$${PA_SEARXNG_URL:-$$($(call web_search,url))}"; \
	if [ "$${url:-http://127.0.0.1:8888}" != http://127.0.0.1:8888 ]; then :; \
	elif [ "$$search" = true ]; then \
	  $(COMPOSE) up -d --wait searxng || echo "warning: SearXNG did not start, so web search fails until 'make searxng' works"; \
	elif $(RUNTIME) info >/dev/null 2>&1; then \
	  $(COMPOSE) start searxng >/dev/null 2>&1 || true; \
	elif command -v $(RUNTIME) >/dev/null; then \
	  echo "note: $(RUNTIME) is not running. Web search switched on in Settings needs it: start it, then 'make searxng'."; \
	fi; \
	cargo build --release --bin connector-gmail --bin personal-assistant; \
	$(BACKEND_ENV) PA_PORT=18080 PA_DB_PATH="$(ASSISTANT_DB)" PA_DB_ENCRYPTION=$(ASSISTANT_ENCRYPTION) \
	  PA_DB_KEY_FILE="$(ASSISTANT_KEY_FILE)" ./target/release/personal-assistant

build: ## Build the backend, the Gmail Connector, the evaluations and the terminal client
	cargo build --workspace

release: ## Build the workspace with optimisations
	cargo build --workspace --release

test: ## Run the workspace's tests
	cargo test --workspace

wire-samples: ## Capture the http_api wire again into crates/adapters/tests/fixtures/wire/samples.json
	capture=$$(mktemp) && trap 'rm -f "$$capture"' EXIT && \
	PA_WIRE_CAPTURE="$$capture" cargo test -q -p pa-adapters --test http_api && \
	python3 scripts/wire-samples.py "$$capture" crates/adapters/tests/fixtures/wire/samples.json

lint: ## Run clippy with warnings as errors
	cargo clippy --workspace --all-targets --all-features -- -D warnings

fmt: ## Format the workspace
	cargo fmt --all

check: ## What CI runs for the workspace: rustfmt, clippy -D warnings, tests
	cargo fmt --all --check
	@$(MAKE) --no-print-directory lint test

# Evaluations (crates/eval): `make eval-sparring ARGS="--runs 2"`. `cargo run --bin pa-eval` lists each suite's flags.
# Serves the model when nothing answers on MODEL_PORT, and stops it afterwards. Suits a weekly job, for example the
# crontab line `0 3 * * 1 cd ~/personal-assistant && make eval-sparring >> ~/sparring-eval.log 2>&1`. Rows go to
# crates/eval/results/, reports to target/eval/; commit the appended rows. prefix-reuse runs on a stub model and needs
# no server. The commit is worked out here so the harness itself starts no process (crates/app/tests/egress.rs); it is
# "-dirty" when the Rust sources have changes besides the results files.
EVAL_SUITES := session-state extraction sparring recall backstory-cost replay lookup injection mail-verdict mail-run-summary router-lookup router-injection
EVAL_COMMIT = $(shell git rev-parse --short HEAD 2>/dev/null || echo unknown)$(shell test -n "$$(git status --porcelain -- crates contract Cargo.toml Cargo.lock ':!crates/eval/results' 2>/dev/null)" && echo -dirty)
EVAL_RUN    = PA_EVAL_COMMIT=$(EVAL_COMMIT) cargo run --bin pa-eval --
.PHONY: $(addprefix eval-,$(EVAL_SUITES))

# `make help` lists eval-sparring for all of them.
$(addprefix eval-,$(EVAL_SUITES)): eval-%: choose
	@trap 'kill 0' EXIT; \
	if ! $(MODEL_UP); then \
	  (make serve >/dev/null 2>&1) & \
	  for i in $$(seq 120); do $(MODEL_UP) && break; sleep 5; done; \
	  $(MODEL_UP) || { echo "the model server did not start in 10 minutes"; exit 1; }; \
	fi; \
	set -a; [ -f .env ] && . ./.env; set +a; \
	$(BACKEND_ENV) $(EVAL_RUN) $* $(ARGS)

eval-sparring: ## Run an evaluation suite against the model server: eval-sparring, eval-extraction, eval-recall, ...

eval-prefix-reuse: ## Run the prefix reuse evaluation (stub model)
	$(EVAL_RUN) prefix-reuse $(ARGS)

# The terminal client (ADR 0026) talks to a backend that is already running. PA_BACKEND_URL points it elsewhere.
tui: ## Run the terminal client against the dev backend on :8090
	cargo run --release --quiet --bin pa-tui

gmail-consent: ## Run the one-time Gmail consent flow (ADR 0022); prints the refresh token for .env
	@set -a; [ -f .env ] && . ./.env; set +a; \
	cargo run --bin gmail-consent

# The desktop app (ADR 0029, ADR 0053): a macOS or Linux app that runs the model server, your own assistant
# (`make assistant`) and the built client from this checkout, and shows the client. Its Update menu item runs
# desktop-update. desktop-install puts it in /Applications, or on Linux adds the release
# binary to the application launcher.
DESKTOP := desktop/src-tauri
DESKTOP_BIN := $(CURDIR)/$(DESKTOP)/target/release/pa-desktop
DESKTOP_ENTRY := $(or $(XDG_DATA_HOME),$(HOME)/.local/share)/applications/personal-assistant.desktop

desktop: desktop-client tauri-cli ## Build the desktop app (macOS: target/release/bundle/macos, Linux: target/release/pa-desktop)
	cd $(DESKTOP) && cargo tauri build $(if $(filter Darwin,$(UNAME_S)),--bundles app,--no-bundle)

ifeq ($(UNAME_S),Darwin)
APPLICATIONS ?= /Applications
DESKTOP_APP := Personal Assistant.app

# Moves the bundle instead of copying it: a second copy in target/ shows up in Spotlight and gets opened by mistake.
desktop-install: desktop ## Build the desktop app and put it in /Applications (macOS) or the application launcher (Linux)
	rm -rf "$(APPLICATIONS)/$(DESKTOP_APP)"
	mv "$(DESKTOP)/target/release/bundle/macos/$(DESKTOP_APP)" "$(APPLICATIONS)/"
	@echo "==> installed $(APPLICATIONS)/$(DESKTOP_APP); it runs the stack from $(CURDIR)"
else
desktop-install: desktop
	mkdir -p "$(dir $(DESKTOP_ENTRY))"
	printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=Personal Assistant' \
	  'Exec="$(DESKTOP_BIN)"' 'Icon=$(CURDIR)/$(DESKTOP)/icons/icon.png' 'Categories=Office;' \
	  'StartupWMClass=pa-desktop' > "$(DESKTOP_ENTRY)"
	@echo "==> added Personal Assistant to the launcher ($(DESKTOP_ENTRY))"
endif

desktop-dev: tauri-cli ## Run the desktop app from its sources
	cd $(DESKTOP) && cargo tauri dev

desktop-client: client/node_modules client/dist/index.html ## Build the client the desktop app serves, when its sources changed

client/dist/index.html: $(shell find client/src client/public -type f) contract/session.ws client/index.html client/vite.config.ts client/package-lock.json
	cd client && npm run build

# ADR 0091: a release is a vX.Y.Z tag. Any other tag is yours to test with: Update never offers it.
STABLE_DIR ?= $(HOME)/personal-assistant-stable

tag-release: ## Release origin/main as RELEASE=v1.2.3: tag it and push the tag
	@scripts/tag-release.sh "$(RELEASE)"

stable-checkout: ## Clone the newest release into STABLE_DIR, to run your assistant apart from the checkout you develop in
	@scripts/stable-checkout.sh "$(STABLE_DIR)"

# The channel chosen in Settings, which the stack runner keeps in .update-channel (ADR 0091).
UPDATE_CHANNEL ?= $(shell cat .update-channel 2>/dev/null)

desktop-update: ## Move this checkout to the newest release (or RELEASE=v1.2.3, or UPDATE_CHANNEL=latest for main) and build what the desktop app runs
	scripts/checkout-release.sh "$(or $(RELEASE),$(filter latest,$(UPDATE_CHANNEL)))"
	cargo build --release --bin personal-assistant --bin connector-gmail --bin pa-stack
	@$(MAKE) --no-print-directory desktop-client

# ADR 0060: the desktop app's stack runner without a window, for a machine reached only through a browser.
stack: ## Run the stack as the desktop app does, without a window; the client's Update and Restart work in a browser
	cargo build --release --bin pa-stack
	exec target/release/pa-stack

tauri-cli:
	@cargo tauri --version >/dev/null 2>&1 || cargo install tauri-cli --version '^2' --locked

# npm writes node_modules/.package-lock.json only once an install completes, so an interrupted npm ci runs again.
client/node_modules: client/node_modules/.package-lock.json

client/node_modules/.package-lock.json: client/package-lock.json
	cd client && npm ci
	@touch $@

forget-model: ## Forget the stored model choice
	@rm -f $(CHOICE_FILE)
	@echo "forgotten -- make serve will ask again"

clean: ## Remove the vendored llama.cpp and the workspace's build output
	rm -rf vendor
	cargo clean
