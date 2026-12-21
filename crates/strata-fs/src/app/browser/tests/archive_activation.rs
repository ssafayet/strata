// SPDX-License-Identifier: MIT

use super::{location_input::listing_file, *};

#[test]
fn archive_activation_routes_extract_vs_open_by_mode_and_entry_kind() {
    let browser = Browser::new(Rc::new(ArchiveFileSource));
    let events = observe_events(&browser);
    browser.navigate(loc("/fixture"));
    let zip = loc("/fixture/archive.zip");

    let routes: [fn(&Rc<Browser>); 4] = [
        |b| b.activate(0, 0),
        |b| b.activate_in_place(0, 0),
        |b| {
            b.select(0, 0);
            b.activate_focused();
        },
        |b| {
            b.select(0, 0);
            b.activate_focused_in_place();
        },
    ];
    for route in routes {
        events.borrow_mut().clear();
        route(&browser);
        assert!(has_ev!(events, BrowserEvent::ExtractRequested { entry } if entry.location == zip));
    }

    // Non-archive, remote archive, and non-file socket.zip open externally instead of extracting.
    for (pos, expected) in [
        (1, loc("/fixture/notes.txt")),
        (2, uri("sftp://example.com/remote-archive.zip")),
        (3, loc("/fixture/socket.zip")),
    ] {
        events.borrow_mut().clear();
        browser.activate(0, pos);
        assert!(!has_ev!(events, BrowserEvent::ExtractRequested { .. }));
        assert!(has_ev!(events, BrowserEvent::OpenRequested { location } if *location == expected));
    }

    // Chooser mode opens recognized local archive for selection instead of extracting.
    browser.set_chooser_mode(true);
    events.borrow_mut().clear();
    browser.activate(0, 0);
    assert!(has_ev!(events, BrowserEvent::OpenRequested { location } if *location == zip));
}

/// A macOS package opens on every activation route, as in Finder; a folder, and a package on
/// Linux, is entered.
#[test]
fn packages_open_on_macos_and_folders_are_entered() {
    let dir = loc("/apps");
    let folder = |name: &str| {
        let mut entry = listing_file(dir.child(OsStr::new(name)).expect("ok"), name, false);
        entry.kind = EntryKind::Directory;
        entry
    };
    let source = MapSource::default();
    source.listings.borrow_mut().insert(
        dir.clone(),
        vec![folder("Calculator.app"), folder("Projects")],
    );
    let browser = Browser::new(Rc::new(source));
    let events = observe_events(&browser);
    let routes: [fn(&Rc<Browser>, usize); 3] = [
        |b, at| b.activate(0, at),
        |b, at| b.activate_in_place(0, at),
        |b, at| {
            b.select(0, at);
            b.activate_focused();
        },
    ];
    for route in routes {
        for (at, opens) in [(0, cfg!(target_os = "macos")), (1, false)] {
            browser.navigate(dir.clone());
            events.borrow_mut().clear();
            route(&browser, at);
            let opened = has_ev!(events, BrowserEvent::OpenRequested { .. });
            assert_eq!(opened, opens, "entry {at}");
            let target = dir.child(OsStr::new(["Calculator.app", "Projects"][at]));
            let entered = (0..3).any(|depth| browser.location_at(depth) == target);
            assert_eq!(entered, !opens, "entry {at}");
        }
    }
}
