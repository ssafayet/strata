// SPDX-License-Identifier: MIT
//! macOS keeps an app running with no windows open. Closing Strata's last window parks it,
//! hidden, instead of ending the process; clicking the Dock icon or opening a folder from
//! Finder shows it again, and Quit ends it as usual. Elsewhere closing the last window quits.

use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(target_os = "macos")]
use rune::Tx;

use crate::{App, shell};

/// The parked window's id, or 0.
static PARKED: AtomicU64 = AtomicU64::new(0);

/// Whether closing the last window parks it.
const PARKS: bool = cfg!(target_os = "macos");

/// Parks `app`'s window when it is the last one and the app is not quitting. False leaves the
/// close to go ahead.
pub(crate) fn park(app: &App) -> bool {
    let id = shell::window_id(app);
    if !PARKS || rune::quitting() || !super::windowed::is_last_window(id) {
        return false;
    }
    let Some(window) = shell::window_handle(app) else {
        return false;
    };
    window.hide();
    PARKED.store(id, Ordering::Relaxed);
    tracing::debug!(window = id, "the last window was parked");
    true
}

/// Whether `app`'s window is the parked one.
#[cfg(target_os = "macos")]
pub(super) fn is_parked(app: &App) -> bool {
    let id = shell::window_id(app);
    id != 0 && PARKED.load(Ordering::Relaxed) == id
}

/// Shows `app`'s window again if it was parked; true when it was.
#[cfg(target_os = "macos")]
pub(super) fn unpark(app: &App) -> bool {
    let id = shell::window_id(app);
    if PARKED
        .compare_exchange(id, 0, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }
    if let Some(window) = shell::window_handle(app) {
        window.show();
        window.focus();
    }
    true
}

/// The Dock icon was clicked, or Strata opened again, while it runs: a parked window shows.
/// Otherwise Rune's own reopening brings back a minimized window.
#[cfg(target_os = "macos")]
pub(super) fn reopened(app: &mut App, _visible: bool, _: &mut Tx) -> bool {
    unpark(app)
}
