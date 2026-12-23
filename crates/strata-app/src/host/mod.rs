// SPDX-License-Identifier: MIT

use std::time::Duration;

use rune::WindowOptions;

// The tests run on it, and the `--qa` mode.
pub(crate) mod chooser_window;
pub(crate) mod floating;
mod monitor;
#[cfg(any(test, feature = "qa"))]
pub(crate) mod offscreen;
pub(crate) mod parking;
pub(crate) mod portal;
pub(crate) mod queues;
pub(crate) mod windowed;

pub(crate) const DISPATCH_BUDGET: Duration = Duration::from_millis(8);

/// What every window this crate opens starts from.
///
/// Rune's own text drag-and-drop is off. With it on, a text field makes Rune bind a Wayland data
/// device beside the `strata-platform` drop shim's, and Rune's refuses a drag that offers text
/// with its files, as file managers do, after the shim accepted it (anomalyco/rune#10115).
pub(crate) fn window_options() -> WindowOptions {
    WindowOptions::default()
        .borderless(true)
        .transparent(true)
        .text_drag_and_drop(false)
}

/// The browser window's: on macOS it keeps the system frame, with its traffic lights drawn over
/// Strata's header (`App::titlebar`), so it moves, resizes, and tiles as other Mac windows do.
pub(crate) fn browser_window_options() -> WindowOptions {
    window_options().borderless(!crate::shell::HAS_SYSTEM_TITLEBAR)
}
