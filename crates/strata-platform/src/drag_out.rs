// SPDX-License-Identifier: MIT

//! Hands a drag an app tracks itself to macOS once it leaves the window, so Finder, the desktop
//! and other apps can take its files.
//!
//! Rune starts an OS drag from an `El::drag_out` element, or hands off its own in-app payload
//! drag (`Tx::handoff_drag_out`). An app that follows the pointer in its own `on_drag` handler
//! has neither, so this starts Rune's AppKit drag session for it. Upstream issue: to be filed
//! with anomalyco/rune, asking `Tx` to start a drag-out from any drag handler.
//!
//! Off macOS, [`begin`] reports [`DragOutcome::Cancelled`] at once.

use rune::{DragItem, DragOutcome, WindowHandle};

/// Starts an OS drag of `item` from `window`, under the pointer at `at` (window points), while
/// the primary button is still down. `done` runs once on the UI thread with how it ended,
/// `Cancelled` too when the drag could not start. Call it from the handler that saw the pointer
/// leave, then cancel the held press (`Tx::cancel_pointer`): AppKit owns the pointer until the
/// drop.
pub fn begin(
    window: &WindowHandle,
    item: DragItem,
    at: [f32; 2],
    done: impl FnOnce(DragOutcome) + 'static,
) {
    #[cfg(target_os = "macos")]
    macos::begin(window, item, at, Box::new(done));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, item, at);
        done(DragOutcome::Cancelled);
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use rune::raw_window_handle::RawWindowHandle;
    use rune::{DragItem, DragOutcome, WindowHandle};
    use rune_objc::Retained;
    use rune_objc::app_kit::NSView;
    use rune_transfer::drag_out::DragOutStart;
    use rune_transfer::drag_out::macos::begin_in;

    /// Half the side of the square the drag image starts in, around the pointer.
    const HALF: f32 = 16.0;

    pub(super) fn begin(
        window: &WindowHandle,
        item: DragItem,
        at: [f32; 2],
        done: Box<dyn FnOnce(DragOutcome)>,
    ) {
        let view = window
            .with_raw_handle(|handle| match handle.as_raw() {
                RawWindowHandle::AppKit(appkit) => Some(appkit.ns_view.as_ptr().cast::<NSView>()),
                _ => None,
            })
            .ok()
            .flatten();
        let Some(view) = view else {
            return done(DragOutcome::Cancelled);
        };
        let rect = [at[0] - HALF, at[1] - HALF, HALF * 2.0, HALF * 2.0];
        let start = DragOutStart {
            path: String::new(),
            item,
            rect,
            bounds: rect,
            press: (at[0], at[1]),
        };
        begin_in(move || retain(view), start, None, done);
    }

    #[expect(
        unsafe_code,
        reason = "retains the window's NSView, which raw-window-handle hands out as a pointer"
    )]
    fn retain(view: *mut NSView) -> Option<Retained<NSView>> {
        // SAFETY: `view` is the content view of a window Rune still holds open: `begin_in` calls
        // this synchronously on the main thread, inside the drag handler that owns the window,
        // and retaining a live `NSView` there is sound. A null pointer gives `None`.
        unsafe { Retained::retain_raw(view) }
    }
}
