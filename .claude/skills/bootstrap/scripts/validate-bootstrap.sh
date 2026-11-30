#!/bin/sh
# validate-bootstrap.sh — Post-scaffold validation (deterministic)
# Exits 0 = BOOTSTRAP_VALID, 1 = BOOTSTRAP_INCOMPLETE
# Usage: validate-bootstrap.sh [project-dir]

set -e

DIR="${1:-.}"
ERRORS=""

# Check basic structure exists
check_exists() {
  if [ ! -e "$DIR/$1" ]; then
    ERRORS="${ERRORS}\n  MISSING: $1"
  fi
}

# Check no placeholder tokens remain in generated files
check_placeholders() {
  FOUND=$(grep -rlE '\[TODO\]|\[PROJECT_NAME\]|\[PLACEHOLDER\]' "$DIR/src" "$DIR/tests" 2>/dev/null || true)
  if [ -n "$FOUND" ]; then
    ERRORS="${ERRORS}\n  PLACEHOLDER_LEAK: $FOUND"
  fi
}

# Go commonly keeps source and tests in package directories. Rust uses src/ and
# can keep tests alongside source, so neither requires a separate tests/ tree.
if [ -f "$DIR/go.mod" ]; then
  SRC_COUNT=$(find "$DIR" \( -name .git -o -name vendor -o -name .meowkit \) -prune -o -type f -name '*.go' ! -name '*_test.go' -print 2>/dev/null | wc -l | tr -d ' ')
  TEST_COUNT=$(find "$DIR" \( -name .git -o -name vendor -o -name .meowkit \) -prune -o -type f -name '*_test.go' -print 2>/dev/null | wc -l | tr -d ' ')
  FOUND=$(find "$DIR" \( -name .git -o -name vendor -o -name .meowkit \) -prune -o -type f -name '*.go' -exec grep -lE '\[TODO\]|\[PROJECT_NAME\]|\[PLACEHOLDER\]' {} + 2>/dev/null || true)
  [ -z "$FOUND" ] || ERRORS="${ERRORS}\n  PLACEHOLDER_LEAK: $FOUND"
  [ "$SRC_COUNT" != "0" ] || ERRORS="${ERRORS}\n  EMPTY: no Go source files"
  [ "$TEST_COUNT" != "0" ] || ERRORS="${ERRORS}\n  MISSING: no Go test files"
elif [ -f "$DIR/Cargo.toml" ]; then
  check_exists "src"
  SRC_COUNT=$(find "$DIR/src" -type f -name '*.rs' 2>/dev/null | wc -l | tr -d ' ')
  [ "$SRC_COUNT" != "0" ] || ERRORS="${ERRORS}\n  EMPTY: src/ has no Rust source files"
  TEST_COUNT=$(find "$DIR/tests" -type f -name '*.rs' 2>/dev/null | wc -l | tr -d ' ')
  INLINE_TESTS=$(find "$DIR/src" -type f -name '*.rs' -exec grep -lE '^[[:space:]]*#[[:space:]]*\[[[:space:]]*([[:alnum:]_]+::)*test([[:space:]]*\([^]]*\))?[[:space:]]*\]' {} + 2>/dev/null || true)
  [ "$TEST_COUNT" != "0" ] || [ -n "$INLINE_TESTS" ] || ERRORS="${ERRORS}\n  MISSING: no Rust integration or inline tests"
  [ ! -d "$DIR/src" ] || check_placeholders
else
  check_exists "src"
  check_exists "tests"
  SRC_COUNT=$(find "$DIR/src" -type f 2>/dev/null | wc -l | tr -d ' ')
  [ "$SRC_COUNT" != "0" ] || ERRORS="${ERRORS}\n  EMPTY: src/ has no files"
  [ ! -d "$DIR/src" ] || check_placeholders
fi

# Report
if [ -z "$ERRORS" ]; then
  echo "BOOTSTRAP_VALID"
  exit 0
else
  echo "BOOTSTRAP_INCOMPLETE:$ERRORS"
  exit 1
fi
