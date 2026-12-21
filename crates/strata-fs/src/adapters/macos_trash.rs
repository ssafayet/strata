// SPDX-License-Identifier: MIT

//! Where trashed items came from, on macOS. Finder keeps that in its private `.DS_Store`
//! records, so Strata keeps its own: a freedesktop.org `.trashinfo` record per item it trashes,
//! under Strata's data folder, with the trashed item's device and inode. A record whose item is
//! gone, or whose name now holds another item, is never used.

use std::{
    ffi::OsStr,
    fs,
    io::Write as _,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _},
    path::{Path, PathBuf},
};

const RECORD_SUFFIX: &[u8] = b".trashinfo";
const DEVICE_KEY: &str = "X-Strata-Device=";
const INODE_KEY: &str = "X-Strata-Inode=";

/// The user's Trash.
pub(crate) fn home_trash() -> PathBuf {
    glib::home_dir().join(".Trash")
}

/// Whether `folder` is a Trash macOS moves items into: `~/.Trash`, or a volume's
/// `.Trashes/<uid>`.
pub(crate) fn is_trash_folder(folder: &Path) -> bool {
    if folder == home_trash() {
        return true;
    }
    let uid = rustix::process::getuid().as_raw().to_string();
    folder.file_name() == Some(OsStr::new(&uid))
        && folder.parent().and_then(Path::file_name) == Some(OsStr::new(".Trashes"))
}

/// The folder holding the records for the items in the Trash `folder`.
pub(crate) fn records_for(folder: &Path) -> PathBuf {
    // FNV-1a keeps one short, stable folder name per Trash.
    let key = folder
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    strata_core::storage::data_directory()
        .join("trash")
        .join(format!("{key:016x}"))
        .join("info")
}

fn record_path(trashed: &Path) -> Option<PathBuf> {
    let folder = trashed.parent().filter(|folder| is_trash_folder(folder))?;
    let mut name = trashed.file_name()?.as_bytes().to_vec();
    name.extend_from_slice(RECORD_SUFFIX);
    Some(records_for(folder).join(OsStr::from_bytes(&name)))
}

/// The record for the trashed item at `trashed`, when it is still the item that was trashed.
pub(crate) fn record_for(trashed: &Path) -> Option<PathBuf> {
    let record = record_path(trashed)?;
    matches(&record, trashed).then_some(record)
}

/// Whether `record` describes the item now at `trashed`.
pub(crate) fn matches(record: &Path, trashed: &Path) -> bool {
    let (Ok(text), Ok(meta)) = (fs::read_to_string(record), fs::symlink_metadata(trashed)) else {
        return false;
    };
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.parse::<u64>().ok())
    };
    value(DEVICE_KEY) == Some(meta.dev()) && value(INODE_KEY) == Some(meta.ino())
}

/// Records that the item now at `trashed` came from `original`. Records of items no longer in
/// that Trash are dropped. Failing leaves the item trashed but not restorable by Strata.
pub(crate) fn record(original: &Path, trashed: &Path) {
    if let Err(error) = write_record(original, trashed) {
        tracing::debug!(%error, "could not record where a trashed item came from");
    }
}

fn write_record(original: &Path, trashed: &Path) -> std::io::Result<()> {
    let record = record_path(trashed).ok_or(std::io::ErrorKind::InvalidInput)?;
    write_record_at(&record, original, trashed)
}

fn write_record_at(record: &Path, original: &Path, trashed: &Path) -> std::io::Result<()> {
    let folder = record.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    prune(
        folder,
        trashed.parent().ok_or(std::io::ErrorKind::InvalidInput)?,
    );
    let meta = fs::symlink_metadata(trashed)?;
    let date = glib::DateTime::now_local()
        .and_then(|now| now.format("%Y-%m-%dT%H:%M:%S"))
        .map(|date| date.to_string())
        .unwrap_or_default();
    let text = format!(
        "[Trash Info]\nPath={}\nDeletionDate={date}\n{DEVICE_KEY}{}\n{INODE_KEY}{}\n",
        encode(original),
        meta.dev(),
        meta.ino()
    );
    let mut stage = tempfile::NamedTempFile::new_in(folder)?;
    stage.write_all(text.as_bytes())?;
    stage.persist(record).map_err(|error| error.error)?;
    Ok(())
}

/// Drops the records in `records` whose item is no longer in the Trash `folder`.
fn prune(records: &Path, folder: &Path) {
    let Ok(entries) = fs::read_dir(records) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(item) = name.as_bytes().strip_suffix(RECORD_SUFFIX) else {
            continue;
        };
        if !matches(&entry.path(), &folder.join(OsStr::from_bytes(item))) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The freedesktop.org Trash spec's escaping of `Path=`.
fn encode(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .fold(String::new(), |mut text, &byte| {
            if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
                text.push(char::from(byte));
            } else {
                text.push_str(&format!("%{byte:02X}"));
            }
            text
        })
}

#[cfg(test)]
mod tests;
