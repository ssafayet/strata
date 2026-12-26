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

run strata-core storage::tests::a_set_xdg_folder storage::tests::macos_keeps \
  model::tests::the_trash_and_what_is_in_it
run strata-fs sys::macos adapters::volume::mount_watch::macos adapters::volume::mounts::tests \
  app::browser::tests::archive_activation::packages_open_on_macos adapters::macos_trash \
  adapters::network_mount adapters::local_files::recent adapters::local_files::tests::recent \
  archive::destination::tests::without_procfs
run strata-preview content_type::tests sandbox::quick_look sandbox::seatbelt sandbox::memory \
  sandbox::tests::seatbelt sandbox::runtime sandbox::plugin_process sandbox_helper::limits \
  sandbox_helper::media::tests::backends
run strata-platform clipboard::hub::tests::the_macos_substrate
run strata-desktop keys::table::tests keys::xkb::tests \
  settings::plugins::tests::an_app_bundle services::login_path
run strata-app plugins::unix_http commands::press theme::tests::curated_pairs menu_bar::tests \
  thumbnails::tests::held_thumbnail terminal::tests::macos_falls_back settings_dialog::diagnostics \
  sidebar::devices::diskutil application::tests::cli_openings
