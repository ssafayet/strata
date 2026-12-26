// SPDX-License-Identifier: MIT

use rune::{Label, Shortcut};

use super::{ENTRIES, standard_name};
use crate::{commands, test_support::hosted};

/// Every item names a command the window has, and every key parses into a menu key.
#[test]
fn every_menu_item_runs_a_window_command_by_a_key_it_can_show() {
    hosted(
        "menu_bar::tests",
        "every_menu_item_runs_a_window_command_by_a_key_it_can_show",
        |host| {
            let app = host.app();
            for entry in ENTRIES {
                assert!(commands::has(app, entry.id), "{}", entry.id);
                if let Some(key) = entry.key {
                    assert!(key.parse::<Shortcut>().is_ok(), "{key}");
                }
            }
        },
    );
}

/// AppKit's own items speak Strata's language, and Strata's menus keep the names they were given.
#[test]
fn the_standard_menu_items_are_named_in_strata_language() {
    hosted(
        "menu_bar::tests",
        "the_standard_menu_items_are_named_in_strata_language",
        |_| {
            rust_i18n::set_locale("de");
            let named = |label| standard_name(label);
            assert_eq!(
                named(Label::Quit("Strata")).as_deref(),
                Some("Strata beenden")
            );
            assert_eq!(
                named(Label::About("Strata")).as_deref(),
                Some("Über Strata")
            );
            assert_eq!(named(Label::Menu("Edit")).as_deref(), Some("Bearbeiten"));
            assert_eq!(named(Label::Menu("Window")).as_deref(), Some("Fenster"));
            assert_eq!(
                named(Label::BringAllToFront).as_deref(),
                Some("Alle nach vorne bringen")
            );
            assert_eq!(named(Label::Menu("Ablage")), None);
            assert_eq!(named(Label::OpenLink), None);
            rust_i18n::set_locale("en");
            assert_eq!(named(Label::Hide("Strata")).as_deref(), Some("Hide Strata"));
        },
    );
}
