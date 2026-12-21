#!/usr/bin/env bash
# Runs the macOS port's own tests: the adapters that replace Linux interfaces on macOS.
# The rest of the suite assumes Linux and runs in the pinned container (docs/macos-port.md).
#   ./scripts/test-macos.sh
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "test-macos.sh runs only on macOS" >&2; exit 2; }
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# run PACKAGE FILTER... : runs the package's library tests matching any FILTER, and fails if
# none matched.
run() {
  local package=$1 log
  shift
  log="$(mktemp)"
  cargo test -p "$package" --lib --all-features --locked -- "$@" 2>&1 | tee "$log"
  grep -Eq 'test result: ok\. [1-9][0-9]* passed' "$log" || {
    echo "test-macos.sh: no $package tests passed for: $*" >&2
    exit 1
  }
}

run strata-fs sys::macos adapters::volume::mount_watch::macos
run strata-platform clipboard::hub::tests::the_macos_substrate
run strata-desktop keys::table::tests keys::xkb::tests
run strata-app plugins::unix_http commands::press theme::tests::curated_pairs
