#!/usr/bin/env bash
# budget-tracker.sh — one autobuild run's spend ledger, checked against the thresholds.
#
# Usage:
#   budget-tracker.sh init                       # open a new run's ledger, clean
#   budget-tracker.sh add <usd> <step>           # record a cost the host reported
#   budget-tracker.sh add unknown <step>         # record a step whose cost the host did not report
#   budget-tracker.sh total                      # print the confirmed sum (USD, unrounded)
#   budget-tracker.sh check [--cap <usd>] [--inherited count|set-aside] [--gaps stop|next-gap|confirmed-only]
#
# Exit (check), from confirmed spend only:
#   0  — under warn threshold
#   1  — over warn threshold (budget.warn, $30 default)
#   2  — over hard block threshold (budget.block, $100 default); also a refused argument
#   3  — over the cap in force: the lower of `--cap` and budget.cap (0 or unset means none)
# The block stays in force with a cap: the run is stopped at the lower of the
# two (exit 3 when the cap is passed, else 2), so a cap above budget.block takes
# effect only once budget.block is raised too.
#
# A stop signal the run must obey, not a host spending limit: it cannot stop a
# process that ignores its exit code, and it sees only spend recorded with `add`.
# Host or provider spending limits are the hard bound. Three figures stay apart:
# confirmed (numbers recorded with `add`), unreported (`add unknown`) and
# inherited (one unverified figure taken when a run that predates its ledger
# first calls this). While unreported steps or an unresolved inherited figure
# remain, `check` prints @@BUDGET_INCOMPLETE@@ on stderr with all three, ending
# `answer: <state>` (needs-answer, stopped, next-gap, confirmed-only, no-cap).
#
# The user's answers, recorded in this run's ledger with their time and the
# cost state they were given against; they never change an exit code:
#   --gaps stop            the run stays stopped, across resumes, until a new --gaps answer
#   --gaps next-gap        continue; ask again after the next `add unknown`
#   --gaps confirmed-only  continue this run on confirmed spend only (the cap still stops it)
#   --inherited count      the inherited figure counts as confirmed spend
#   --inherited set-aside  the inherited figure is dropped; the first ruling stands
#
# Run: MEOWKIT_RUN_ID (default `current`). Ledger: `budget-ledger.jsonl` beside
# the run's run.md, or MEOWKIT_COST_LOG. Fail-open: nothing unreadable blocks a
# run; diagnostics go to stderr, one line each. Reqs: Bash 3.2+, awk; node for
# the config read, optional.
set -u

note() { printf 'budget: %s\n' "$*" >&2; }

# The reader ships beside this script, in the kit; which project it answers for
# is the root found below, passed on its own process only.
config_reader="$(dirname "$0")/../../../hooks/lib/config-get.cjs"

# --- project root -----------------------------------------------------------
# One root serves config and ledger: the nearest folder at or above the working
# directory that holds `.meowkit/config.yaml` or the install record
# `.meowkit/state/ownership` (a bare `.meowkit/` left by an older helper does not
# count). The search stops at the host's project variable when the working
# directory is inside it, else at the git top level, else at home, and never
# climbs more than max_levels folders, so a config outside the project is never
# adopted. The home folder itself is never a root by marker: its
# `.meowkit/config.yaml` is the user-scope config and a global install may keep
# its record there, so a shell under home with no project marker finds none.
max_levels=40
physical() { [ -n "$1" ] && (cd "$1" 2>/dev/null && pwd -P); }
has_marker() { [ -f "$1/.meowkit/config.yaml" ] || [ -e "$1/.meowkit/state/ownership" ]; }
at_or_below() { [ "$2" = / ] && return 0; case "$1/" in "$2"/*) return 0 ;; esac; return 1; }

cwd=$(pwd -P)
home_dir=$(physical "${HOME:-}")
bound=''
bound_kind=''
host_name=''
host_value=''
if [ -n "${CLAUDE_PROJECT_DIR:-}" ]; then
  host_name=CLAUDE_PROJECT_DIR host_value=$CLAUDE_PROJECT_DIR
elif [ -n "${CURSOR_PROJECT_DIR:-}" ]; then
  host_name=CURSOR_PROJECT_DIR host_value=$CURSOR_PROJECT_DIR
fi
if [ -n "$host_value" ]; then
  host_dir=$(physical "$host_value")
  if [ -n "$host_dir" ] && at_or_below "$cwd" "$host_dir"; then
    bound=$host_dir bound_kind=host
  else
    note "ignoring $host_name=$host_value: it does not contain the working directory $cwd"
  fi
fi
if [ -z "$bound" ] && command -v git >/dev/null 2>&1; then
  top=$(physical "$(git -C "$cwd" rev-parse --show-toplevel 2>/dev/null)")
  [ -n "$top" ] && bound=$top bound_kind=git
fi
if [ -z "$bound" ]; then
  if [ -n "$home_dir" ] && at_or_below "$cwd" "$home_dir"; then bound=$home_dir; else bound=/; fi
fi
root=''
dir=$cwd
level=0
while :; do
  if [ "$dir" != "$home_dir" ] && has_marker "$dir"; then root=$dir; break; fi
  if [ "$dir" = "$bound" ] || [ "$dir" = / ] || [ "$level" -ge "$max_levels" ]; then break; fi
  level=$((level + 1))
  dir=$(dirname "$dir")
done
if [ -z "$root" ] && { [ "$bound_kind" = host ] || [ "$bound_kind" = git ]; }; then root=$bound; fi
[ -n "$root" ] && [ "$root" != "$cwd" ] && note "project root $root (working directory $cwd)"

# --- run and ledger ---------------------------------------------------------
run_id="${MEOWKIT_RUN_ID:-current}"
case "$run_id" in
  ''|*[!A-Za-z0-9._-]*|.|..) echo "ERROR: run id must be letters, digits, '.', '_' or '-', got: $run_id" >&2; exit 2 ;;
esac
run_dir="$root/tasks/autobuild-runs/$run_id"
if [ -n "${MEOWKIT_COST_LOG:-}" ]; then
  case "$MEOWKIT_COST_LOG" in
    /*) ledger=$MEOWKIT_COST_LOG ;;
    *) ledger="${root:-$cwd}/$MEOWKIT_COST_LOG" ;;
  esac
elif [ -n "$root" ]; then
  ledger="$run_dir/budget-ledger.jsonl"
else
  ledger=''
fi

now() { date -u +%Y-%m-%dT%H:%M:%SZ; }

# Shared awk functions. Amounts are integers of millionths of a dollar, printed
# with %.0f: some awks clamp %d at 2^31-1, which is only $2147.48 here. A run
# id is compared as a string, never used as a pattern.
awk_lib='
function micro(s,   p, i, f) {
  p = index(s, "."); i = s; f = ""
  if (p) { i = substr(s, 1, p - 1); f = substr(s, p + 1) }
  return (i + 0) * 1000000 + (substr(f "000000", 1, 6) + 0)
}
function field(name,   v) {
  if (!match($0, "\"" name "\": *(\"[^\"]*\"|[0-9.]+|null)")) return ""
  v = substr($0, RSTART, RLENGTH); sub("\"" name "\": *", "", v); gsub(/"/, "", v); return v
}
'

# A non-negative decimal, the one form `add` and `--cap` accept. It is written
# into the ledger as a JSON number, so a leading zero (`007`) is refused; `0`
# and `0.5` are fine.
is_decimal() {
  case "$1" in ''|*[!0-9.]*|*.*.*|.*|*.|0[0-9]*) return 1 ;; esac
  return 0
}

# The run's ledger exists before anything reads or writes it. `init` makes a
# clean one; any other first call makes an inherited one, recording once the
# figure run.md held and whether the old shared log held helper lines. The file
# is written whole under a temporary name and linked into place, which fails
# when another process got there first, so concurrent first calls and repeated
# resumes leave one ledger with one creation record.
ensure_ledger() {
  [ -f "$ledger" ] && return 0
  mkdir -p "$(dirname "$ledger")" 2>/dev/null || { note "cannot create $(dirname "$ledger")"; return 1; }
  local record
  if [ "$1" = init ]; then
    record="{\"run_id\": \"$run_id\", \"kind\": \"created\", \"origin\": \"init\", \"ts\": \"$(now)\"}"
  else
    local inherited='null' legacy='0 0'
    if [ -f "$run_dir/run.md" ]; then
      inherited=$(awk '
        NR == 1 && $0 == "---" { fm = 1; next }
        fm && $0 == "---" { exit }
        fm && /^budget_spent:[ \t]*[0-9]+(\.[0-9]+)?[ \t]*$/ {
          sub(/^budget_spent:[ \t]*/, ""); sub(/[ \t]*$/, "")
          # Leading zeros would make the ledger line invalid JSON.
          sub(/^0+/, ""); if ($0 == "" || substr($0, 1, 1) == ".") $0 = "0" $0
          print; exit
        }
      ' "$run_dir/run.md")
      [ -n "$inherited" ] || inherited='null'
    fi
    local shared="$root/.meowkit/telemetry/cost-log.json"
    if [ -n "$root" ] && [ -f "$shared" ] && [ "$shared" != "$ledger" ]; then
      legacy=$(awk -v rid="$run_id" "$awk_lib"'
        { id = field("run_id") }
        (id == rid || id == "current") && match($0, /"usd": *[0-9.]+/) {
          v = substr($0, RSTART, RLENGTH); sub(/"usd": */, "", v); n++; s += micro(v)
        }
        END { printf "%d %.0f", n, s }
      ' "$shared")
    fi
    record="{\"run_id\": \"$run_id\", \"kind\": \"created\", \"origin\": \"inherited\", \"inherited_usd\": $inherited, \"legacy_lines\": ${legacy% *}, \"legacy_usd\": $(usd "${legacy#* }"), \"ts\": \"$(now)\"}"
  fi
  local tmp="$ledger.$$.tmp"
  printf '%s\n' "$record" > "$tmp" 2>/dev/null || { note "cannot write $tmp"; return 1; }
  ln "$tmp" "$ledger" 2>/dev/null || true
  rm -f "$tmp"
  [ -f "$ledger" ]
}

# One pass over this run's lines: confirmed micro-dollars, unreported count,
# origin, inherited figure, legacy note and the recorded answers. Sums are kept
# in millionths of a dollar so thresholds compare exactly; old numeric lines,
# `0.00` included, count as confirmed.
read_ledger() {
  awk -v rid="$run_id" "$awk_lib"'
    field("run_id") != rid { next }
    /"kind": *"created"/ {
      if (origin == "") { origin = field("origin"); inh = field("inherited_usd"); ll = field("legacy_lines"); lu = field("legacy_usd") }
      next
    }
    /"kind": *"answer"/ {
      v = field("inherited"); if (v != "" && ruling == "") ruling = v
      v = field("gaps"); if (v != "") { gaps = v; gaps_at = field("unreported") + 0; gaps_open = field("inherited_open") + 0 }
      next
    }
    /"usd": *"unknown"/ { unknown++; next }
    match($0, /"usd": *[0-9.]+/) { v = substr($0, RSTART, RLENGTH); sub(/"usd": */, "", v); confirmed += micro(v) }
    END {
      if (inh == "" || inh == "null") inhm = -1; else inhm = micro(inh)
      printf "%.0f %d %s %.0f %s %.0f %s %s %d %d\n", confirmed, unknown, (origin == "" ? "clean" : origin), inhm,
        (ll == "" ? 0 : ll), micro(lu == "" ? "0" : lu), (ruling == "" ? "-" : ruling), (gaps == "" ? "-" : gaps), gaps_at, gaps_open
    }
  ' "$ledger"
}

# Millionths of a dollar for display: never rounded, at least two decimals, so
# a sub-cent sum is not shown as 0.00.
usd() {
  awk -v m="$1" 'BEGIN {
    i = int(m / 1000000); f = sprintf("%06d", m - i * 1000000)
    while (length(f) > 2 && substr(f, length(f)) == "0") f = substr(f, 1, length(f) - 1)
    printf "%.0f.%s", i, f
  }'
}
to_micro() { awk -v s="$1" "$awk_lib"'BEGIN { printf "%.0f", micro(s) }'; }

no_project() { note "no project found from $cwd, cap not evaluated"; }

# The ledger's ten summary fields, or failure when awk could not read it (a
# ledger the user cannot read must not abort the helper under `set -u`).
ledger_fields() {
  local f
  f=$(read_ledger 2>/dev/null)
  set -- $f
  [ $# -eq 10 ] || return 1
  printf '%s\n' "$f"
}
unreadable() { note "cannot read the ledger $ledger, cap not evaluated"; }

# --- config -----------------------------------------------------------------
# One resolved value or the fallback. A cost brake must not fail shut on an
# unreadable config, so every failure prints the default and carries on; what
# went wrong is said once on stderr.
reader_state=''
config_reader_ok() {
  if [ -z "$reader_state" ]; then
    if ! command -v node >/dev/null 2>&1; then
      reader_state=no-node; note "node not found: config not read, defaults apply (warn \$30, block \$100, no cap)"
    elif [ ! -f "$config_reader" ]; then
      reader_state=no-reader; note "config reader missing at $config_reader: defaults apply (warn \$30, block \$100, no cap)"
    else
      reader_state=ok
    fi
  fi
  [ "$reader_state" = ok ]
}
config_get() {
  local v="$2"
  if config_reader_ok; then v=$(CLAUDE_PROJECT_DIR="$root" node "$config_reader" "$1" "$2" 2>/dev/null) || v=$2; fi
  case "$v" in ''|*[!0-9]*) v=$2 ;; esac
  printf '%s\n' "$v"
}

case "${1:-check}" in
  init)
    [ -n "$ledger" ] || { no_project; exit 0; }
    if [ -f "$ledger" ]; then echo "LEDGER: $ledger exists (run=$run_id)"; exit 0; fi
    ensure_ledger init && echo "LEDGER: $ledger (run=$run_id)"
    exit 0
    ;;

  add)
    usd_arg="${2:-0}"
    if [ "$usd_arg" != unknown ] && ! is_decimal "$usd_arg"; then
      echo "ERROR: usd must be a non-negative number or 'unknown', got: $usd_arg" >&2; exit 2
    fi
    step="${3:-unknown}"
    step=${step//[^A-Za-z0-9._:-]/_}
    [ -n "$ledger" ] || { no_project; exit 0; }
    ensure_ledger inherited || exit 0
    if [ "$usd_arg" = unknown ]; then
      printf '%s\n' "{\"run_id\": \"$run_id\", \"step\": \"$step\", \"usd\": \"unknown\", \"ts\": \"$(now)\"}" >> "$ledger" 2>/dev/null || { note "cannot write the ledger $ledger, cost not recorded"; exit 0; }
      echo "ADDED: cost not reported for $step (run=$run_id)"
    else
      printf '%s\n' "{\"run_id\": \"$run_id\", \"step\": \"$step\", \"usd\": $usd_arg, \"ts\": \"$(now)\"}" >> "$ledger" 2>/dev/null || { note "cannot write the ledger $ledger, cost not recorded"; exit 0; }
      echo "ADDED: \$$usd_arg for $step (run=$run_id)"
    fi
    exit 0
    ;;

  total)
    [ -n "$ledger" ] || { no_project; echo "0.00"; exit 0; }
    ensure_ledger inherited || { echo "0.00"; exit 0; }
    fields=$(ledger_fields) || { unreadable; echo "0.00"; exit 0; }
    set -- $fields
    sum=$1
    [ "$7" = count ] && [ "$4" -ge 0 ] && sum=$((sum + $4))
    usd "$sum"; echo
    exit 0
    ;;

  check)
    shift
    flag_cap=''
    give_inherited=''
    give_gaps=''
    while [ $# -gt 0 ]; do
      case "$1" in
        --cap) flag_cap="${2:-}"; is_decimal "$flag_cap" || { echo "ERROR: --cap must be a non-negative number, got: $flag_cap" >&2; exit 2; }; shift 2 ;;
        --inherited) give_inherited="${2:-}"; case "$give_inherited" in count|set-aside) ;; *) echo "ERROR: --inherited takes count or set-aside, got: $give_inherited" >&2; exit 2 ;; esac; shift 2 ;;
        --gaps) give_gaps="${2:-}"; case "$give_gaps" in stop|next-gap|confirmed-only) ;; *) echo "ERROR: --gaps takes stop, next-gap or confirmed-only, got: $give_gaps" >&2; exit 2 ;; esac; shift 2 ;;
        *) echo "ERROR: unknown check argument: $1" >&2; exit 2 ;;
      esac
    done
    [ -n "$ledger" ] || { no_project; exit 0; }
    ensure_ledger inherited || { note "ledger unavailable, cap not evaluated"; exit 0; }
    fields=$(ledger_fields) || { unreadable; exit 0; }
    set -- $fields
    # An answer is appended to this run's ledger with its time and the cost state
    # it was given against, so a resumed run and the final report read the same
    # record. One inherited ruling per ledger: the first line wins, so repeated or
    # concurrent answers never count the figure twice.
    if [ -n "$give_inherited$give_gaps" ]; then
      open_now=0
      [ "$3" = inherited ] && [ "$7" = - ] && open_now=1
      applies=null
      [ "$4" -ge 0 ] && applies=$(usd "$4")
      state="\"confirmed_usd\": $(usd "$1"), \"unreported\": $2, \"inherited_open\": $open_now"
    fi
    if [ -n "$give_inherited" ]; then
      if [ "$3" != inherited ]; then note "this run has no inherited figure; --inherited ignored"
      elif [ "$7" != - ]; then note "inherited figure already ruled '$7'; --inherited ignored"
      else printf '%s\n' "{\"run_id\": \"$run_id\", \"kind\": \"answer\", \"inherited\": \"$give_inherited\", \"applies_to_usd\": $applies, $state, \"ts\": \"$(now)\"}" >> "$ledger"; fi
    fi
    if [ -n "$give_gaps" ]; then
      printf '%s\n' "{\"run_id\": \"$run_id\", \"kind\": \"answer\", \"gaps\": \"$give_gaps\", $state, \"ts\": \"$(now)\"}" >> "$ledger"
    fi
    if [ -n "$give_inherited$give_gaps" ]; then
      fields=$(ledger_fields) || { unreadable; exit 0; }
      set -- $fields
    fi
    confirmed=$1 unreported=$2 origin=$3 inherited=$4 legacy_lines=$5 legacy_micro=$6 ruling=$7 gaps=$8 gaps_at=$9 gaps_open=${10}

    # Thresholds and the cap in force, with the scope that set it.
    warn_threshold=$(config_get budget.warn 30)
    block_threshold=$(config_get budget.block 100)
    config_cap=0 cap_level=default scope_rejected=''
    if config_reader_ok; then
      explained=$(CLAUDE_PROJECT_DIR="$root" node "$config_reader" --with-source budget.cap 0 2>/dev/null) || explained=''
      config_cap=$(printf '%s\n' "$explained" | sed -n 1p)
      cap_level=$(printf '%s\n' "$explained" | sed -n 's/^level //p')
      while IFS= read -r line; do
        [ -n "$line" ] || continue
        note "config error: $line"; scope_rejected=1
      done <<EOF
$(printf '%s\n' "$explained" | sed -n 's/^error //p')
EOF
      case "$config_cap" in ''|*[!0-9]*) config_cap=0 cap_level=default ;; esac
    fi
    cap_micro=0 cap_source='none'
    if [ "$config_cap" != 0 ]; then
      cap_micro=$((config_cap * 1000000))
      case "$cap_level" in user) cap_source='user config' ;; project) cap_source='project config' ;; *) cap_source="$cap_level" ;; esac
    fi
    if [ -n "$flag_cap" ]; then
      flag_micro=$(to_micro "$flag_cap")
      if [ "$flag_micro" -gt 0 ] && { [ "$cap_micro" -eq 0 ] || [ "$flag_micro" -lt "$cap_micro" ]; }; then
        cap_micro=$flag_micro cap_source='flag (--cap)'
      fi
    fi
    if [ "$cap_micro" -gt 0 ]; then cap_text="\$$(usd "$cap_micro") from $cap_source"; else cap_text='none'; fi
    [ -n "$scope_rejected" ] && note "cap in force: $cap_text"
    case "$warn_threshold" in *[!0-9]*|'') warn_threshold=30 ;; esac
    case "$block_threshold" in *[!0-9]*|'') block_threshold=100 ;; esac

    # An inherited figure counts only once the user ruled it spent.
    counted=$confirmed
    [ "$ruling" = count ] && [ "$inherited" -ge 0 ] && counted=$((confirmed + inherited))
    total=$(usd "$counted")

    inherited_open=''
    [ "$origin" = inherited ] && [ "$ruling" = - ] && inherited_open=1
    incomplete=''
    if [ "$unreported" -gt 0 ] || [ -n "$inherited_open" ]; then incomplete=1; fi

    # Whether the run may start its next spending step. The word after `answer:`
    # tells "needs an answer" apart from "already answered"; exit codes keep
    # their meaning and never carry it.
    #   needs-answer    cap set, total incomplete, no answer covers it: ask first
    #   stopped         the latest --gaps answer was stop: the run stays stopped,
    #                   also after a resume, until a new --gaps answer replaces it
    #   next-gap        "continue until the next gap": asked again once a step is
    #                   recorded unknown after that answer, or an inherited figure
    #                   is unresolved that was not unresolved then
    #   confirmed-only  "confirmed spend only", this run only; the exit code still
    #                   stops the run when confirmed spend passes the cap
    #   no-cap          no cap in force, nothing to ask
    if [ "$gaps" = stop ]; then answer='stopped (the user stopped this run; ask again before resuming)'
    elif [ "$cap_micro" -eq 0 ]; then answer='no-cap (nothing to ask)'
    elif [ "$gaps" = confirmed-only ]; then answer='confirmed-only (this run continues on confirmed spend only)'
    elif [ "$gaps" = next-gap ] && [ "$unreported" -le "$gaps_at" ] && { [ -z "$inherited_open" ] || [ "$gaps_open" -eq 1 ]; }; then
      answer='next-gap (no question until the next unreported step)'
    else answer='needs-answer (ask before the next step that can incur cost)'; fi

    if [ -n "$incomplete" ] || [ "$gaps" = stop ]; then
      if [ "$inherited" -ge 0 ]; then inh_text="\$$(usd "$inherited")"; else inh_text='none'; fi
      if [ -n "$inherited_open" ]; then
        inh_text="$inh_text unverified, unresolved"
        [ "$legacy_lines" -gt 0 ] && inh_text="$inh_text; old shared log held $legacy_lines helper line(s) totalling \$$(usd "$legacy_micro"), for information only"
      elif [ "$origin" = inherited ]; then
        inh_text="$inh_text ($ruling)"
      fi
      if [ -z "$incomplete" ]; then
        verdict="total complete against the cap $cap_text"
      elif [ "$counted" -eq 0 ] && [ "$inherited" -le 0 ]; then
        verdict='cap not evaluated: nothing confirmed and nothing inherited'
      elif [ "$cap_micro" -eq 0 ]; then
        verdict='no cap in force'
      elif [ -n "$inherited_open" ] && [ "$inherited" -ge 0 ]; then
        both=$((counted + inherited))
        if [ "$both" -gt "$cap_micro" ]; then verdict="confirmed plus inherited \$$(usd "$both") would pass the cap $cap_text"
        else verdict="confirmed plus inherited \$$(usd "$both") would stay within the cap $cap_text"; fi
      elif [ -n "$inherited_open" ]; then
        verdict="spend before this ledger is unknown, so confirmed spend is not a bound against the cap $cap_text"
      else
        verdict="confirmed spend is a lower bound against the cap $cap_text"
      fi
      echo "@@BUDGET_INCOMPLETE@@: confirmed \$$total; unreported steps $unreported; inherited $inh_text; $verdict; answer: $answer" >&2
    fi
    complete=1
    [ -n "$incomplete" ] && complete=''

    # Exit codes come from confirmed spend alone, cap first.
    if [ "$cap_micro" -gt 0 ] && [ "$counted" -gt "$cap_micro" ]; then
      echo "@@BUDGET_BLOCK@@: \$$total exceeds user cap \$$(usd "$cap_micro") (cap in force: $cap_text)" >&2
      exit 3
    fi
    if [ "$counted" -gt $((block_threshold * 1000000)) ]; then
      echo "@@BUDGET_BLOCK@@: \$$total exceeds hard block \$$block_threshold (cap in force: $cap_text)" >&2
      exit 2
    fi
    if [ "$counted" -gt $((warn_threshold * 1000000)) ]; then
      echo "@@BUDGET_WARN@@: \$$total exceeds warn threshold \$$warn_threshold (cap in force: $cap_text)" >&2
      exit 1
    fi
    # The cap in force is on the OK line too, so a run can record it from any check.
    if [ -n "$complete" ]; then echo "OK: \$$total (cap in force: $cap_text)"
    else echo "OK: \$$total confirmed, total incomplete (cap in force: $cap_text)"; fi
    exit 0
    ;;

  -h|--help)
    awk 'NR > 1 && /^set -u/ { exit } NR > 1' "$0"
    exit 0
    ;;

  *)
    echo "ERROR: unknown subcommand: $1" >&2
    echo "usage: $0 init | add <usd|unknown> <step> | total | check [--cap <usd>] [--inherited count|set-aside] [--gaps stop|next-gap|confirmed-only]" >&2
    exit 2
    ;;
esac
