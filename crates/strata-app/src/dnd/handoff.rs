// SPDX-License-Identifier: MIT
//! A drag that leaves the window becomes a macOS drag, so Finder, the desktop, and other apps
//! can take its files. Inside the window Strata follows the pointer itself; on Linux the
//! drag-and-drop shim's drags already reach other apps.

use std::path::PathBuf;

use rune::{DragItem, DragOperation};
use strata_components::contract::dnd::{DragPayload, DropActions};

#[cfg(test)]
mod tests;

/// Whether a drag that leaves the window is handed to the system.
pub(super) const AVAILABLE: bool = cfg!(target_os = "macos");

/// Whether `at`, in window points, is outside a window of `size`.
pub(super) fn outside(size: Option<(i32, i32)>, at: [f32; 2]) -> bool {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a window's size is far below 2^24"
    )]
    size.is_some_and(|(width, height)| {
        at[0] < 0.0 || at[1] < 0.0 || at[0] >= width as f32 || at[1] >= height as f32
    })
}

/// What the system drag carries for `payload`: its local files, and the actions it allows, also
/// to Strata's own windows. `None` when no file is local, since other apps take only paths.
pub(super) fn item(payload: &DragPayload) -> Option<DragItem> {
    let files: Vec<PathBuf> = payload
        .uris
        .iter()
        .filter_map(|uri| glib::filename_from_uri(uri).ok().map(|(path, _)| path))
        .collect();
    if files.is_empty() || files.len() != payload.uris.len() {
        return None;
    }
    let mut item = files
        .into_iter()
        .fold(DragItem::new(), DragItem::file)
        .within_app();
    let allowed = [
        (DropActions::COPY, DragOperation::Copy),
        (DropActions::MOVE, DragOperation::Move),
        (DropActions::LINK, DragOperation::Link),
    ];
    let mut operations = allowed
        .into_iter()
        .filter(|(action, _)| payload.actions.contains(*action))
        .map(|(_, operation)| operation);
    let first = operations.next()?;
    item = operations.fold(item.operation(first), DragItem::allow);
    Some(item)
}
