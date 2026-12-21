// SPDX-License-Identifier: MIT

use std::{fs, path::Path};

use super::{encode, home_trash, is_trash_folder, matches, prune, records_for, write_record_at};
use crate::adapters::trash_restore::{decode_trashinfo_path, trash_folders};

fn recorded_path(record: &Path) -> Option<std::path::PathBuf> {
    let text = fs::read_to_string(record).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("Path="))
        .and_then(decode_trashinfo_path)
}

/// A record names where its item came from, and holds only while that item is in the Trash
/// under its name: not after it leaves, and not for another item given the same name.
#[test]
fn records_follow_the_trashed_item_and_never_another_with_its_name() {
    let temp = tempfile::tempdir().expect("temp");
    let (trash, records) = (temp.path().join("Trash"), temp.path().join("records"));
    fs::create_dir_all(&trash).expect("trash");
    fs::create_dir_all(&records).expect("records");
    let original = Path::new("/Users/someone/Résumé 100%.pdf");
    let trashed = trash.join("Résumé 100%.pdf");
    fs::write(&trashed, b"cv").expect("trashed");
    let record = records.join("Résumé 100%.pdf.trashinfo");

    write_record_at(&record, original, &trashed).expect("recorded");
    assert!(matches(&record, &trashed));
    assert_eq!(recorded_path(&record).as_deref(), Some(original));

    let put_back = temp.path().join("put back.pdf");
    fs::rename(&trashed, &put_back).expect("put back while it still exists");
    fs::write(&trashed, b"another item").expect("same name, another inode");
    assert!(
        !matches(&record, &trashed),
        "another item under the old name"
    );

    prune(&records, &trash);
    assert!(!record.exists(), "pruned once its item left");
}

#[test]
fn paths_are_escaped_as_the_trash_spec_requires() {
    assert_eq!(encode(Path::new("/a b/100%/ü")), "/a%20b/100%25/%C3%BC");
    assert_eq!(
        decode_trashinfo_path(&encode(Path::new("/a b/100%/ü"))).as_deref(),
        Some(Path::new("/a b/100%/ü"))
    );
}

/// The user's Trash keeps its items in place and its records in Strata's data folder.
#[test]
fn the_home_trash_keeps_items_in_place_and_records_aside() {
    let trash = home_trash();
    assert!(is_trash_folder(&trash));
    assert!(!is_trash_folder(&trash.join("folder")));
    assert_eq!(trash_folders(&trash), (records_for(&trash), trash.clone()));
    let linux = Path::new("/home/someone/.local/share/Trash");
    assert_eq!(
        trash_folders(linux),
        (linux.join("info"), linux.join("files"))
    );
}
