// SPDX-License-Identifier: MIT

use std::{ffi::OsStr, fs, path::PathBuf};

use super::{completed_with, listed_in};

fn paths(text: &[&str]) -> Vec<PathBuf> {
    text.iter().map(PathBuf::from).collect()
}

#[test]
fn the_login_directories_follow_the_given_path_and_a_complete_path_is_left_alone() {
    let login = paths(&["/opt/homebrew/bin", "/usr/bin", "/usr/local/bin"]);
    assert_eq!(
        completed_with(Some(OsStr::new("/usr/bin:/bin")), &login).as_deref(),
        Some(OsStr::new("/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin"))
    );
    assert_eq!(
        completed_with(
            Some(OsStr::new("/usr/local/bin:/opt/homebrew/bin:/usr/bin")),
            &login
        ),
        None
    );
    assert_eq!(
        completed_with(None, &login).as_deref(),
        Some(OsStr::new("/opt/homebrew/bin:/usr/bin:/usr/local/bin"))
    );
}

#[test]
fn path_lists_name_one_absolute_directory_a_line() {
    let dir = tempfile::tempdir().expect("dir");
    let list = dir.path().join("homebrew");
    fs::write(
        &list,
        "/opt/homebrew/bin\n  /opt/homebrew/sbin  \n\nrelative/bin\n",
    )
    .expect("list");
    assert_eq!(
        listed_in(&list),
        paths(&["/opt/homebrew/bin", "/opt/homebrew/sbin"])
    );
    assert!(listed_in(&dir.path().join("missing")).is_empty());
}
