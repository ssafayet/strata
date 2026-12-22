// SPDX-License-Identifier: MIT
//! Network shares macOS mounts itself: an `smb://`, `afp://`, `nfs://`, WebDAV (`dav://`,
//! `davs://`), or `ftp://` address mounts under `/Volumes` as Finder's Connect to Server mounts
//! it (NetFS, through AppleScript's `mount volume`), with the system's own password dialog and
//! Keychain; FTP mounts read-only. GVfs mounts these on Linux.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use strata_core::model::Location;

#[cfg(test)]
mod tests;

/// The schemes macOS mounts, each with the scheme NetFS knows it by.
const SCHEMES: [(&str, &str); 6] = [
    ("smb", "smb"),
    ("afp", "afp"),
    ("nfs", "nfs"),
    ("ftp", "ftp"),
    ("dav", "http"),
    ("davs", "https"),
];

/// NetFS's schemes whose whole address is what mounts: no first folder names a share.
const WHOLE_ADDRESS: [&str; 4] = ["nfs", "ftp", "http", "https"];

fn netfs_scheme(scheme: &str) -> Option<&'static str> {
    SCHEMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(scheme))
        .map(|(_, netfs)| *netfs)
}

/// AppleScript's error number for a dialog the user cancelled.
const USER_CANCELED: &str = "(-128)";

/// Whether macOS mounts `location` itself.
pub fn mounts(location: &Location) -> bool {
    location
        .uri_value()
        .and_then(|uri| uri.split_once("://"))
        .is_some_and(|(scheme, _)| netfs_scheme(scheme).is_some())
}

/// What to mount for `uri`, in NetFS's scheme, and the folder inside it the address names. An
/// SMB or AFP share is the address's first folder; without one, macOS asks which share. An NFS
/// export, an FTP server, or a WebDAV site can start at any folder, so the whole address
/// mounts.
pub(super) fn share_and_folder(uri: &str) -> Option<(String, PathBuf)> {
    let (given, rest) = uri.split_once("://")?;
    let scheme = netfs_scheme(given)?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.is_empty() {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut segments = path.split('/').filter(|segment| !segment.is_empty());
    if WHOLE_ADDRESS.contains(&scheme) {
        let address = rest.split(['?', '#']).next()?;
        return Some((format!("{scheme}://{address}"), PathBuf::new()));
    }
    let Some(share) = segments.next() else {
        return Some((format!("{scheme}://{authority}"), PathBuf::new()));
    };
    let mut folder = PathBuf::new();
    for segment in segments {
        let name = glib::Uri::unescape_string(segment, None::<&str>)?;
        if name == "." || name == ".." || name.contains('/') {
            return None;
        }
        folder.push(name.as_str());
    }
    Some((format!("{scheme}://{authority}/{share}"), folder))
}

/// Mounts the share `location` names, or finds it mounted, and returns where the address leads
/// under its mount point. Blocks until the user answers macOS's password dialog.
pub fn mount(location: &Location) -> Result<Location, glib::Error> {
    let uri = location.uri_value().unwrap_or_default();
    let Some((share, folder)) = share_and_folder(uri) else {
        return Err(glib::Error::new(
            gio::IOErrorEnum::InvalidArgument,
            &crate::i18n::tr("Could not connect to the server"),
        ));
    };
    let mounted = run_mount_volume(&share)?;
    Ok(Location::local(mounted.join(folder)))
}

fn run_mount_volume(share: &str) -> Result<PathBuf, glib::Error> {
    let failed = |message: &str| glib::Error::new(gio::IOErrorEnum::Failed, message);
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(&error.to_string()))?;
    // The address goes in the script, not the command line, as an escaped string.
    if let Some(mut input) = child.stdin.take() {
        input
            .write_all(script(share).as_bytes())
            .map_err(|error| failed(&error.to_string()))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| failed(&error.to_string()))?;
    answer(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

pub(super) fn script(share: &str) -> String {
    let quoted = share.replace('\\', "\\\\").replace('"', "\\\"");
    format!("POSIX path of (mount volume \"{quoted}\")\n")
}

/// The mount point `osascript` printed, or the error it gave.
pub(super) fn answer(succeeded: bool, printed: &str, said: &str) -> Result<PathBuf, glib::Error> {
    let point = printed.trim();
    if succeeded && point.starts_with('/') {
        return Ok(PathBuf::from(point.trim_end_matches('/')));
    }
    if said.contains(USER_CANCELED) {
        return Err(glib::Error::new(
            gio::IOErrorEnum::Cancelled,
            "Connecting was cancelled",
        ));
    }
    let message = said
        .trim()
        .split_once("execution error: ")
        .map_or(said.trim(), |(_, message)| message);
    let message = message
        .rsplit_once(" (-")
        .map_or(message, |(message, _)| message);
    Err(glib::Error::new(gio::IOErrorEnum::Failed, message))
}
