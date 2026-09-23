#!/usr/bin/env bash
# Schema-enforcement probe, PER-24 section 2 -- the parts that need no Kotlin.
#
#   1. Send the *nested* OpenAI shape {"type":"json_schema","json_schema":{...}}
#      to /v1/chat/completions on both engines. PER-24 flags this specifically:
#      "Check that llama-server accepts this nested shape and not only the flat
#      shape its README shows."
#   2. Assert the reply actually conforms -- not merely that the field was
#      accepted without complaint.
#   3. On oMLX, assert no Warning header. Its presence is how a missing grammar
#      extra reveals itself, and ADR 0005 says the adapter treats it as an error.
#
# The koog-client half of PER-24 is not covered here; that needs the spike.
set -uo pipefail

LLAMA_PORT="${LLAMA_PORT:-8080}"
OMLX_PORT="${OMLX_PORT:-8000}"
G=$'\033[32m'; R=$'\033[31m'; Y=$'\033[33m'; D=$'\033[2m'; N=$'\033[0m'
rc=0
probed=0

# Strict enough to fail loudly: required fields, an enum, a nested object.
read -r -d '' SCHEMA <<'JSON'
{
  "type": "object",
  "properties": {
    "verdict": { "type": "string", "enum": ["agree", "disagree", "unclear"] },
    "confidence": { "type": "number" },
    "evidence": {
      "type": "object",
      "properties": {
        "quote": { "type": "string" },
        "line":  { "type": "integer" }
      },
      "required": ["quote", "line"],
      "additionalProperties": false
    }
  },
  "required": ["verdict", "confidence", "evidence"],
  "additionalProperties": false
}
JSON

probe() {
  local name="$1" port="$2" check_warning="$3"
  echo ""
  echo "== $name (:$port)"

  if ! curl -fsS --max-time 5 "http://127.0.0.1:$port/v1/models" >/dev/null 2>&1; then
    printf "  ${Y}skip${N}  not serving -- start it first\n"
    return 0
  fi
  probed=$((probed+1))

  local model
  model=$(curl -fsS --max-time 5 "http://127.0.0.1:$port/v1/models" \
    | python3 -c 'import json,sys; d=json.load(sys.stdin)["data"]; print(d[0]["id"] if d else "")' 2>/dev/null)
  if [ -z "$model" ]; then
    printf "  ${R}fail${N}  no model loaded\n"; rc=1; return 0
  fi
  printf "  ${D}model: %s${N}\n" "$model"

  local body
  body=$(python3 -c '
import json, sys
schema = json.loads(sys.stdin.read())
print(json.dumps({
    "model": sys.argv[1],
    "messages": [
        {"role": "system", "content": "Reply only with JSON matching the schema."},
        {"role": "user", "content": "The user said their deadline slipped a week. Do you agree that is a problem? Cite the line."}
    ],
    "max_tokens": 300,
    "temperature": 0,
    "response_format": {
        "type": "json_schema",
        "json_schema": {"name": "verdict", "strict": True, "schema": schema}
    }
}))' "$model" <<<"$SCHEMA")

  local hdr=/tmp/pa-smoke-hdr.$$ out
  out=$(curl -fsS --max-time 180 -D "$hdr" \
        -H 'Content-Type: application/json' \
        -d "$body" \
        "http://127.0.0.1:$port/v1/chat/completions" 2>&1)
  local curl_rc=$?

  if [ $curl_rc -ne 0 ]; then
    printf "  ${R}fail${N}  request rejected -- nested json_schema shape not accepted\n"
    printf "        ${D}%s${N}\n" "$(echo "$out" | head -3)"
    rc=1; rm -f "$hdr"; return 0
  fi
  printf "  ${G}ok${N}    nested json_schema shape accepted\n"

  if [ "$check_warning" = "yes" ]; then
    if grep -qi '^warning:' "$hdr"; then
      printf "  ${R}fail${N}  Warning header present -- grammar extra missing\n"
      printf "        ${D}%s${N}\n" "$(grep -i '^warning:' "$hdr" | head -1 | tr -d '\r')"
      printf "        ${D}ADR 0005 treats this as an error. Run: make deps${N}\n"
      rc=1
    else
      printf "  ${G}ok${N}    no Warning header (grammar extra active)\n"
    fi
  fi
  rm -f "$hdr"

  # Conformance, not just acceptance.
  if echo "$out" | python3 -c '
import json, sys
content = json.load(sys.stdin)["choices"][0]["message"]["content"]
d = json.loads(content)
assert d["verdict"] in ("agree", "disagree", "unclear"), "enum violated: %r" % d["verdict"]
assert isinstance(d["confidence"], (int, float)), "confidence not numeric"
e = d["evidence"]
assert isinstance(e, dict), "evidence not an object"
assert isinstance(e["quote"], str) and isinstance(e["line"], int), "nested types wrong"
assert set(d) == {"verdict", "confidence", "evidence"}, "extra keys: %s" % (set(d) - {"verdict","confidence","evidence"})
print("        verdict=%s confidence=%s" % (d["verdict"], d["confidence"]))
' 2>/tmp/pa-smoke-err.$$; then
    printf "  ${G}ok${N}    output conforms to the schema\n"
  else
    printf "  ${R}fail${N}  output does NOT conform -- schema was accepted but not enforced\n"
    printf "        ${D}%s${N}\n" "$(head -2 /tmp/pa-smoke-err.$$)"
    rc=1
  fi
  rm -f /tmp/pa-smoke-err.$$
}

probe "llama.cpp" "$LLAMA_PORT" no
probe "oMLX"      "$OMLX_PORT"  yes

echo ""
if [ "$probed" -eq 0 ]; then
  # Never claim a verification that did not happen.
  echo "${Y}nothing verified -- neither engine was reachable${N}"
  echo "${D}Start one first:  make serve-llama   or   make serve-omlx${N}"
  exit 2
elif [ $rc -eq 0 ]; then
  echo "${G}schema enforcement verified on $probed engine(s)${N}"
else
  echo "${R}schema enforcement FAILED -- see above${N}"
fi
exit $rc
