// SPDX-License-Identifier: MIT
//! Recent on macOS: the files Spotlight says were used lately, as Finder's Recents lists them.
//! GVfs's `recent:///` registry lists them on Linux. Spotlight keeps no entry to remove, so
//! these entries carry no `recent_uri`, and Remove from Recent is not offered.

use std::{cell::RefCell, collections::VecDeque, path::PathBuf, process::Command, rc::Rc};

use super::*;

#[cfg(test)]
mod tests;

const ATTRIBUTE: &str = "kMDItemLastUsedDate";

/// Files used in the last 30 days, in the user's home, as Finder's Recents shows them.
const QUERY: &str =
    "kMDItemLastUsedDate >= $time.today(-30) && kMDItemContentTypeTree != \"public.folder\"";

#[derive(Default)]
pub(in crate::adapters::local_files) struct SpotlightRecentSource {
    found: Rc<RefCell<VecDeque<(PathBuf, i64)>>>,
}

impl RecentEnumerationSource for SpotlightRecentSource {
    fn open(&self, deadline: Instant) -> RecentEnumerationFuture<Result<(), RecentSourceError>> {
        let found = self.found.clone();
        Box::pin(async move {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(RecentSourceError::TimedOut);
            }
            let query = gio::spawn_blocking(run_query);
            match glib::future_with_timeout(remaining, query).await {
                Ok(Ok(Ok(used))) => {
                    found.replace(used.into());
                    Ok(())
                }
                Ok(Ok(Err(error))) => Err(RecentSourceError::Failed(error)),
                Ok(Err(_)) => Err(RecentSourceError::Failed("mdfind stopped".to_owned())),
                Err(_) => Err(RecentSourceError::TimedOut),
            }
        })
    }

    fn next_batch(
        &self,
        batch_size: usize,
        include_metadata: bool,
        deadline: Instant,
    ) -> RecentEnumerationFuture<Result<Option<Vec<RecentEntryResolution>>, RecentSourceError>>
    {
        let batch: Vec<(PathBuf, i64)> = {
            let mut found = self.found.borrow_mut();
            let count = batch_size.min(found.len());
            found.drain(..count).collect()
        };
        Box::pin(async move {
            if batch.is_empty() {
                return Ok(None);
            }
            let infos = batch
                .into_iter()
                .map(|(path, used)| {
                    let uri = gio::File::for_path(&path).uri().to_string();
                    let info = gio::FileInfo::new();
                    info.set_attribute_string(gio::FILE_ATTRIBUTE_STANDARD_TARGET_URI, &uri);
                    info.set_attribute_int64(gio::FILE_ATTRIBUTE_RECENT_MODIFIED, used);
                    (info, uri)
                })
                .collect();
            let resolved = resolve_recent_batch(infos, include_metadata, deadline).await;
            Ok(Some(resolved.into_iter().map(without_handle).collect()))
        })
    }
}

fn without_handle(resolution: RecentEntryResolution) -> RecentEntryResolution {
    match resolution {
        RecentEntryResolution::Entry(mut entry) => {
            entry.recent_uri = None;
            RecentEntryResolution::Entry(entry)
        }
        other => other,
    }
}

fn run_query() -> Result<Vec<(PathBuf, i64)>, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let output = Command::new("/usr/bin/mdfind")
        .arg("-0")
        .arg("-onlyin")
        .arg(home)
        .args(["-attr", ATTRIBUTE, QUERY])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err("mdfind failed".to_owned());
    }
    Ok(parse(&output.stdout))
}

/// `mdfind -0 -attr kMDItemLastUsedDate` prints each path with its last use, as
/// `<path>   kMDItemLastUsedDate = 2026-12-18 05:11:47 +0000`, each record ending in a NUL.
/// Newest first.
pub(super) fn parse(output: &[u8]) -> Vec<(PathBuf, i64)> {
    use std::os::unix::ffi::OsStrExt;

    let marker = format!("   {ATTRIBUTE} = ");
    let mut used: Vec<(PathBuf, i64)> = output
        .split(|byte| *byte == 0)
        .filter_map(|record| {
            let at = record
                .windows(marker.len())
                .rposition(|window| window == marker.as_bytes())?;
            let path = std::ffi::OsStr::from_bytes(&record[..at]);
            let when = std::str::from_utf8(&record[at + marker.len()..]).ok()?;
            Some((PathBuf::from(path), unix_seconds(when.trim())?))
        })
        .filter(|(path, _)| path.is_absolute())
        .collect();
    used.sort_by_key(|(_, used)| std::cmp::Reverse(*used));
    used
}

/// `2026-12-18 05:11:47 +0000` as seconds since the epoch.
fn unix_seconds(when: &str) -> Option<i64> {
    let (date, rest) = when.split_once(' ')?;
    let (time, zone) = rest.split_once(' ')?;
    let iso = format!("{date}T{time}{zone}");
    glib::DateTime::from_iso8601(&iso, None)
        .ok()
        .map(|time| time.to_unix())
}
