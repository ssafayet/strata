// SPDX-License-Identifier: MIT

//! macOS's menu bar: Strata's commands under File, Go and View, and Settings in the
//! application menu. Rune adds AppKit's standard items (About, Hide, Quit, the Edit menu,
//! Window), whose keys reach the window first.
//!
//! An item runs its command as the keyboard would. Its key equivalent is the command's default
//! key, shown in the menu; the window's own key handling sees that key first (`keys_first`), so
//! a key the user rebinds runs the rebound command, and the menu item still runs when picked.

use rune::{Label, MenuItem, Shortcut, Tx};
use strata_core::{i18n::tr, model::Location};

use crate::{
    App,
    commands::{self, On},
    shell,
};

/// One command in a menu: the command's id, its title, and its default key.
pub(crate) struct Entry {
    pub(crate) menu: Option<&'static str>,
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) key: Option<&'static str>,
}

const fn entry(
    menu: Option<&'static str>,
    id: &'static str,
    title: &'static str,
    key: Option<&'static str>,
) -> Entry {
    Entry {
        menu,
        id,
        title,
        key,
    }
}

const FILE: Option<&str> = Some("File");
const GO: Option<&str> = Some("Go");
const VIEW: Option<&str> = Some("View");

/// The items in their menus' order; `None` is the application menu.
pub(crate) const ENTRIES: &[Entry] = &[
    entry(None, "settings", "Settings…", Some("mod+comma")),
    entry(FILE, "new-window", "New Window", Some("mod+n")),
    entry(FILE, "tab-new", "New Tab", Some("mod+t")),
    entry(FILE, "new-folder", "New Folder", Some("mod+shift+n")),
    entry(FILE, "properties", "Properties", Some("alt+enter")),
    entry(FILE, "trash", "Move to Trash", None),
    entry(GO, "history-back", "Back", Some("alt+left")),
    entry(GO, "history-forward", "Forward", Some("alt+right")),
    entry(GO, "parent-folder", "Enclosing Folder", Some("alt+up")),
    entry(GO, "home-folder", "Home", Some("alt+home")),
    entry(VIEW, "view-columns", "As Columns", Some("mod+1")),
    entry(VIEW, "view-icons", "As Icons", Some("mod+2")),
    entry(VIEW, "view-list", "As List", Some("mod+3")),
    entry(
        VIEW,
        "hidden",
        "Show Hidden Files",
        Some("mod+shift+period"),
    ),
    entry(VIEW, "toggle-sidebar", "Show Sidebar", Some("mod+b")),
    entry(VIEW, "refresh", "Refresh", None),
];

/// Adds Strata's items to the menu bar, and names AppKit's in Strata's language.
pub(crate) fn install(app: rune::App<App>) -> rune::App<App> {
    rune::set_labels(standard_name);
    let app = ENTRIES
        .iter()
        .fold(app, |app, entry| app.menu_item(item(entry)));
    app.menu_item(
        MenuItem::with_action(tr("Trash"), go_to_trash)
            .id("go-trash")
            .menu(tr("Go")),
    )
}

fn item(entry: &'static Entry) -> MenuItem<App> {
    let id = entry.id;
    let mut item = MenuItem::with_action(tr(entry.title), move |app: &mut App, tx: &mut Tx| {
        commands::run(app, id, On::Focus, tx);
    })
    .id(id);
    if let Some(menu) = entry.menu {
        item = item.menu(tr(menu));
    }
    if let Some(key) = entry.key.and_then(|key| key.parse::<Shortcut>().ok()) {
        item = item.key_equivalent(key).keys_first();
    }
    item
}

/// The name in Strata's language of an item or menu Rune adds: AppKit's application, Edit, and
/// Window menus, and a text field's menu. `None` keeps Rune's English, and Strata's own menus,
/// named already.
pub(crate) fn standard_name(label: Label<'_>) -> Option<String> {
    let plain = match label {
        Label::About(app) => return Some(rust_i18n::t!("About %{app}", app = app).into_owned()),
        Label::Hide(app) => return Some(rust_i18n::t!("Hide %{app}", app = app).into_owned()),
        Label::Quit(app) => return Some(rust_i18n::t!("Quit %{app}", app = app).into_owned()),
        Label::Menu(name @ ("Edit" | "Window")) => name,
        Label::Services => "Services",
        Label::HideOthers => "Hide Others",
        Label::ShowAll => "Show All",
        Label::Undo => "Undo",
        Label::Redo => "Redo",
        Label::Cut => "Cut",
        Label::Copy => "Copy",
        Label::Paste => "Paste",
        Label::SelectAll => "Select All",
        Label::StartDictation => "Start Dictation…",
        Label::EmojiAndSymbols => "Emoji & Symbols",
        Label::SpellingAndGrammar => "Spelling and Grammar",
        Label::CheckSpellingWhileTyping => "Check Spelling While Typing",
        Label::Substitutions => "Substitutions",
        Label::SmartQuotes => "Smart Quotes",
        Label::SmartDashes => "Smart Dashes",
        Label::TextReplacement => "Text Replacement",
        Label::Minimize => "Minimize",
        Label::Zoom => "Zoom",
        Label::Close => "Close",
        Label::BringAllToFront => "Bring All to Front",
        _ => return None,
    };
    Some(tr(plain))
}

fn go_to_trash(app: &mut App, tx: &mut Tx) {
    shell::publish(app);
    app.browser.navigate(Location::trash());
    shell::settle(app, tx);
}

#[cfg(test)]
mod tests;
