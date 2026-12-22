// SPDX-License-Identifier: MIT
//! The `PATH` a macOS login shell builds, for an app the Dock or Finder started.
//!
//! An app started by launchd gets only `/usr/bin:/bin:/usr/sbin:/sbin`, so Homebrew's tools, a
//! terminal installed with it, and the programs custom actions name are not found. A login shell
//! adds the directories `/etc/paths` and `/etc/paths.d` list (macOS's `path_helper`), and
//! Homebrew's own; Strata adds the same ones after whatever `PATH` it was given.

use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
mod tests;

/// Where Homebrew installs, on Apple silicon and on Intel.
const HOMEBREW: [&str; 3] = ["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin"];

/// `current` with the login shell's directories it lacks appended, or `None` if it has them all.
pub fn completed(current: Option<&OsStr>) -> Option<OsString> {
    completed_with(current, &login_directories(Path::new("/etc")))
}

fn login_directories(etc: &Path) -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = HOMEBREW
        .iter()
        .map(PathBuf::from)
        .filter(|directory| directory.is_dir())
        .collect();
    directories.extend(listed_in(&etc.join("paths")));
    let mut lists: Vec<PathBuf> = fs::read_dir(etc.join("paths.d"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    lists.sort();
    for list in lists {
        directories.extend(listed_in(&list));
    }
    directories
}

/// The absolute directories `list` names, one to a line, as `path_helper` reads them.
fn listed_in(list: &Path) -> Vec<PathBuf> {
    fs::read_to_string(list)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from)
        .collect()
}

fn completed_with(current: Option<&OsStr>, login: &[PathBuf]) -> Option<OsString> {
    let mut directories: Vec<PathBuf> = current
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    let before = directories.len();
    for directory in login {
        if !directories.contains(directory) {
            directories.push(directory.clone());
        }
    }
    if directories.len() == before {
        return None;
    }
    std::env::join_paths(directories).ok()
}
