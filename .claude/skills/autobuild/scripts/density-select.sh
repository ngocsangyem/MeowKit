#!/usr/bin/env bash
# density-select.sh — Echoes the autobuild scaffolding density token (MINIMAL|FULL|LEAN).
# Used by mk:autobuild step-00 and any caller that needs scriptable density resolution.
#
# Usage:  density-select.sh [--tier <word>] [--model <model-id>]
#   --tier minimal|full|lean          that density, whatever the model (any letter case)
#   --tier trivial|standard|complex   task complexity, combined with the model below
#   --tier auto (or no --tier)        detect the tier from the model id
# Exit:   0 with one token on stdout; 2 on usage error
# Reqs:   Bash 3.2+, tr; node optional (the shared model table, where installed).
#
# Precedence: MEOWKIT_AUTOBUILD_MODE=MINIMAL|FULL|LEAN, then --tier, then detection.
# Model id: --model, else MEOWKIT_MODEL_HINT, CLAUDE_MODEL, ANTHROPIC_MODEL. Ids are
# compared in lower case, so an id gets the same density with or without node.
#   TRIVIAL → MINIMAL; STANDARD → FULL; COMPLEX → LEAN for the Opus and Fable ids the
#   table lists as LEAN, else FULL. An unknown model is STANDARD → FULL, never LEAN.
set -u

usage_error() {
  echo "ERROR: $1" >&2
  exit 2
}

# 1. Highest priority: MEOWKIT_AUTOBUILD_MODE env override
if [ -n "${MEOWKIT_AUTOBUILD_MODE:-}" ]; then
  case "$MEOWKIT_AUTOBUILD_MODE" in
    MINIMAL|FULL|LEAN)
      echo "$MEOWKIT_AUTOBUILD_MODE"
      exit 0
      ;;
    *)
      usage_error "invalid MEOWKIT_AUTOBUILD_MODE='$MEOWKIT_AUTOBUILD_MODE' (expected MINIMAL|FULL|LEAN)"
      ;;
  esac
fi

# 2. Parse args
tier=""
# The model id comes from the first of these that is set: an explicit hint, then the
# host's variable, then the vendor SDK's. Not every subagent context exports the host one.
model="${MEOWKIT_MODEL_HINT:-${CLAUDE_MODEL:-${ANTHROPIC_MODEL:-}}}"
while [ $# -gt 0 ]; do
  case "$1" in
    --tier|--model)
      [ $# -ge 2 ] || usage_error "$1 needs a value"
      if [ "$1" = "--tier" ]; then tier="$2"; else model="$2"; fi
      shift 2
      ;;
    -h|--help)
      sed -n '2,16p' "$0"
      exit 0
      ;;
    *)
      usage_error "unknown arg: $1"
      ;;
  esac
done

tier="$(printf '%s' "$tier" | tr '[:upper:]' '[:lower:]')"
model="$(printf '%s' "$model" | tr '[:upper:]' '[:lower:]')"

# 3. A density word answers before any model lookup; anything else must be a tier word.
case "$tier" in
  minimal) echo "MINIMAL"; exit 0 ;;
  full) echo "FULL"; exit 0 ;;
  lean) echo "LEAN"; exit 0 ;;
  ""|auto|trivial|standard|complex) ;;
  *) usage_error "invalid --tier '$tier' (expected a density minimal|full|lean, a tier trivial|standard|complex, or auto)" ;;
esac

# 4. The shared model table, when this install carries it and node runs: one source for
#    this script and the session-start model detector. The rules below are the same
#    table for a run without node.
lookup="$(cd "$(dirname "$0")" && pwd)/../../../hooks/lib/density-lookup.cjs"
if [ -f "$lookup" ] && command -v node >/dev/null 2>&1 && [ -n "$model" ]; then
  if found="$(node "$lookup" "$model")"; then
    looked_tier="${found% *}"
    looked_density="${found#* }"
    if [ -z "$tier" ] || [ "$tier" = "auto" ]; then
      echo "$looked_density"
      exit 0
    fi
    if [ "$tier" = "complex" ] && [ "$looked_tier" = "COMPLEX" ]; then
      echo "$looked_density"
      exit 0
    fi
  fi
fi

# 5. Tier auto-detection (if not provided via flag)
if [ -z "$tier" ] || [ "$tier" = "auto" ]; then
  case "$model" in
    *haiku*) tier="trivial" ;;
    *opus*|*fable*) tier="complex" ;;
    *sonnet*) tier="standard" ;;
    # Unknown model — STANDARD, the safest middle
    *) tier="standard" ;;
  esac
fi

# 6. Apply decision rules
case "$tier" in
  trivial)
    echo "MINIMAL"
    ;;
  standard)
    echo "FULL"
    ;;
  complex)
    case "$model" in
      *opus-4-6*|*opus-4.6*|*opus-4-7*|*opus-4.7*|*opus-5*|*fable*)
        echo "LEAN"
        ;;
      *)
        echo "FULL"
        ;;
    esac
    ;;
esac

exit 0
