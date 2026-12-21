// SPDX-License-Identifier: MIT

use rune::Shortcut;

use super::ENTRIES;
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
