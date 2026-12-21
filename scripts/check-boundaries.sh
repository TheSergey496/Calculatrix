#!/usr/bin/env sh
# Enforces the architectural dependency rules from docs/architecture.md §4.
# Runs on CI (ubuntu). On Windows, run from Git Bash.
set -eu

direct_internal() {
  cargo tree -p "$1" --edges normal --depth 1 --prefix none \
    | awk '{print $1}' | { grep '^calc-' || true; } | { grep -vx "$1" || true; } | sort -u
}

expect() {
  got=$(direct_internal "$1" | tr '\n' ' ' | sed 's/ *$//')
  if [ "$got" != "$2" ]; then
    echo "boundary violation: $1 -> [$got], expected [$2]" >&2
    exit 1
  fi
  echo "ok: $1 -> [$got]"
}

expect calculator-ui "calc-application"
# expect calc-storage ""   # enable at P2 activation
# expect calc-plot ""      # enable at P3 activation