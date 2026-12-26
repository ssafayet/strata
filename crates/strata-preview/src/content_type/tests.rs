// SPDX-License-Identifier: MIT

use std::ffi::OsStr;

use super::{apps, description, from_gio, is_a, is_package};

/// What GIO guesses from a name reads as a MIME type, and every lookup takes one back.
#[test]
fn guessed_types_read_as_mime_and_lookups_take_mime() {
    let guess = |name: &str| from_gio(&gio::content_type_guess(Some(name), None::<&[u8]>).0);
    assert_eq!(guess("photo.png"), "image/png");
    assert_eq!(guess("notes.txt"), "text/plain");
    assert!(is_a("text/plain", "text/plain"));
    assert!(is_a("image/png", "image/png") && !is_a("image/png", "text/plain"));
    assert_ne!(description("image/png"), "unknown");
    // Text read from bytes alone.
    let sniffed = gio::content_type_guess(None::<&str>, Some(b"hello world\n".as_slice())).0;
    assert_eq!(from_gio(&sniffed), "text/plain");
    // Applications are found for a MIME type wherever any are installed for it.
    let installed =
        gio::AppInfo::all_for_type(&gio::content_type_guess(Some("a.png"), None::<&[u8]>).0);
    assert_eq!(apps("image/png").len(), installed.len());
}

/// Bundles open as one item on macOS; frameworks and every Linux folder stay folders.
#[test]
fn packages_are_the_bundles_finder_opens_whole() {
    let packages = [
        "Calculator.app",
        "Photos.photoslibrary",
        "Notes.rtfd",
        "Plugin.bundle",
    ];
    for name in packages {
        assert_eq!(
            is_package(OsStr::new(name)),
            cfg!(target_os = "macos"),
            "{name}"
        );
    }
    for name in ["Foo.framework", "Projects", "notes.txt"] {
        assert!(!is_package(OsStr::new(name)), "{name}");
    }
}
