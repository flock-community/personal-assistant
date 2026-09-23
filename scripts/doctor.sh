#!/usr/bin/env bash
# Report detected hardware and check every prerequisite. Read-only: this never
# installs anything and never needs sudo.
set -uo pipefail

ok=0; warn=0; fail=0
G=$'\033[32m'; Y=$'\033[33m'; R=$'\033[31m'; D=$'\033[2m'; N=$'\033[0m'

pass() { printf "  ${G}ok${N}    %-22s %s\n" "$1" "${2-}"; ok=$((ok+1)); }
warning() { printf "  ${Y}warn${N}  %-22s %s\n" "$1" "${2-}"; warn=$((warn+1)); }
bad()  { printf "  ${R}miss${N}  %-22s %s\n" "$1" "${2-}"; fail=$((fail+1)); }
over() { printf "  ${R}over${N}  %-22s %s\n" "$1" "${2-}"; fail=$((fail+1)); }
note() { printf "        ${D}%s${N}\n" "$1"; }

MODEL="${MODEL:-qwen}"
GGUF_PATH="${GGUF_PATH:-}"
CTX="${CTX:-20480}"
KV_TYPE="${KV_TYPE:-q8_0}"
VEC_LIB="${VEC_LIB:-vendor/sqlite-vec/darwin-arm64/vec0.dylib}"
MLX_PATH="${MLX_PATH:-}"

chip=$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo unknown)
ram_gb=$(( $(sysctl -n hw.memsize) / 1073741824 ))
pcores=$(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null || sysctl -n hw.physicalcpu)
wired_mb=$(sysctl -n iogpu.wired_limit_mb 2>/dev/null || echo 0)

echo ""
echo "Hardware"
printf "        %-22s %s\n" "chip" "$chip"
printf "        %-22s %s GB\n" "memory" "$ram_gb"
printf "        %-22s %s\n" "performance cores" "$pcores"
if [ "$wired_mb" = "0" ]; then
  # macOS reports 0 when the limit has never been set; the effective default
  # is ~75% of physical memory.
  eff_mb=$(( ram_gb * 1024 * 3 / 4 ))
  printf "        %-22s %s MB  ${D}(default, ~75%%)${N}\n" "gpu wired limit" "$eff_mb"
else
  eff_mb=$wired_mb
  printf "        %-22s %s MB  ${D}(set explicitly)${N}\n" "gpu wired limit" "$eff_mb"
fi

# llama.cpp's own view of the GPU is the ground truth the headroom check is
# really about -- the sysctl limit is only a proxy for it.
if command -v llama-server >/dev/null 2>&1; then
  mtl=$(llama-server --list-devices 2>/dev/null | grep -E '^\s*MTL' | head -1 | sed 's/^[[:space:]]*//')
  [ -n "$mtl" ] && printf "        %-22s %s\n" "metal device" "$mtl"
fi

echo ""
echo "Tools"
for t in brew llama-server omlx hf; do
  if p=$(command -v "$t" 2>/dev/null); then pass "$t" "$p"; else bad "$t" "not on PATH -- run: make deps"; fi
done
# Not required -- these are public repos -- but unauthenticated Hub traffic is
# rate-limited, which is felt on a 62 GB pull.
if [ -n "${HF_TOKEN:-}" ] || [ -f "$HOME/.cache/huggingface/token" ]; then
  pass "hf auth" "token present"
else
  warning "hf auth" "no HF_TOKEN -- downloads are rate-limited (hf auth login)"
fi

if p=$(command -v java 2>/dev/null); then
  pass "java" "$(java -version 2>&1 | head -1 | tr -d '"')"
else
  warning "java" "no JDK -- ADR 0004 needs one eventually, not for PER-24"
fi

echo ""
echo "oMLX grammar extra"
if command -v brew >/dev/null 2>&1 && brew --prefix omlx >/dev/null 2>&1; then
  py="$(brew --prefix omlx)/libexec/bin/python"
  if [ -x "$py" ] && v=$("$py" -c 'import xgrammar; print(xgrammar.__version__)' 2>/dev/null); then
    pass "xgrammar" "$v"
  else
    bad "xgrammar" "not installed"
    note "ADR 0005: without it oMLX silently falls back to a prompt"
    note "instruction and only a Warning header reveals it."
    note "Run: make deps"
  fi
else
  bad "xgrammar" "oMLX not installed"
fi

echo ""
echo "Artefacts"
if [ -f "$VEC_LIB" ]; then
  if xattr "$VEC_LIB" 2>/dev/null | grep -q com.apple.quarantine; then
    bad "sqlite-vec" "present but still quarantined -- run: make vec"
  else
    pass "sqlite-vec" "$VEC_LIB"
  fi
else
  bad "sqlite-vec" "missing -- run: make vec"
fi

model_bytes=0
if [ -n "$GGUF_PATH" ] && [ -f "$GGUF_PATH" ]; then
  model_bytes=$(stat -f %z "$GGUF_PATH")
  pass "gguf ($MODEL)" "$(du -h "$GGUF_PATH" | cut -f1)  $(basename "$GGUF_PATH")"
elif [ -n "$GGUF_PATH" ]; then
  bad "gguf ($MODEL)" "missing -- run: make models MODEL=$MODEL"
fi

if [ -n "$MLX_PATH" ] && [ -f "$MLX_PATH/.download-complete" ]; then
  pass "mlx ($MODEL)" "$(du -sh "$MLX_PATH" | cut -f1)  $MLX_PATH"
elif [ -n "$MLX_PATH" ] && [ -d "$MLX_PATH" ]; then
  bad "mlx ($MODEL)" "incomplete download -- run: make models MODEL=$MODEL"
elif [ -n "$MLX_PATH" ]; then
  bad "mlx ($MODEL)" "missing -- run: make models MODEL=$MODEL"
fi

embed="models/gguf/Qwen3-Embedding-0.6B-Q8_0.gguf"
if [ -f "$embed" ]; then pass "embeddings" "$(du -h "$embed" | cut -f1)"
else bad "embeddings" "missing -- run: make models-embed"; fi

avail_gb=$(df -g . | tail -1 | awk '{print $4}')
if [ "$avail_gb" -lt 70 ]; then warning "disk" "$avail_gb GB free (both models need ~62 GB)"
else pass "disk" "$avail_gb GB free"; fi

# ---------------------------------------------------------------------------
# Memory headroom.
#
# The weights and the KV cache both have to fit inside the GPU wired limit.
# A rough KV estimate is enough to catch the case that matters: a ~16 GB model
# at a 20k context on a 32 GB machine sits close to the ~21 GB default ceiling,
# with an IDE and a JVM alongside.
# ---------------------------------------------------------------------------
if [ "$model_bytes" -gt 0 ]; then
  echo ""
  echo "Memory headroom"
  model_mb=$(( model_bytes / 1048576 ))
  case "$KV_TYPE" in
    f16)  per_k=180 ;;   # ~KB per 1k tokens, both caches, order of magnitude
    *)    per_k=96  ;;
  esac
  kv_mb=$(( CTX * per_k / 1024 ))
  need_mb=$(( model_mb + kv_mb ))
  printf "        %-22s %s MB\n" "weights" "$model_mb"
  printf "        %-22s %s MB  ${D}(ctx=$CTX kv=$KV_TYPE, estimate)${N}\n" "kv cache" "$kv_mb"
  printf "        %-22s %s MB of %s MB\n" "total vs wired limit" "$need_mb" "$eff_mb"
  headroom=$(( eff_mb - need_mb ))
  if [ "$headroom" -lt 0 ]; then
    over "headroom" "over the limit by $(( -headroom )) MB"
    suggest=$(( (need_mb + 3072) / 1024 * 1024 ))
    note "Raise the limit for this boot:"
    note "  sudo sysctl iogpu.wired_limit_mb=$suggest"
    note "Or use a smaller quant, or lower CTX."
  elif [ "$headroom" -lt 2048 ]; then
    warning "headroom" "only $headroom MB spare -- tight next to an IDE and a JVM"
    suggest=$(( (need_mb + 4096) / 1024 * 1024 ))
    note "Consider: sudo sysctl iogpu.wired_limit_mb=$suggest"
  else
    pass "headroom" "$headroom MB spare"
  fi
fi

echo ""
printf "%d ok, %d warnings, %d to fix\n" "$ok" "$warn" "$fail"
if [ "$fail" -gt 0 ]; then
  note "doctor exits non-zero while anything is unresolved, so it can gate a"
  note "script. The make error below just reports that -- nothing is broken."
fi
[ "$fail" -eq 0 ]
