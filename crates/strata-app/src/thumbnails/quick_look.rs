// SPDX-License-Identifier: MIT

//! macOS's thumbnails, from Quick Look. Strata's preview sandbox does not run on macOS, and
//! Quick Look renders in Apple's own sandboxed generators, which also cover more types.

use std::{
    ffi::OsStr,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use strata_core::file_activity;
use strata_preview::sandbox::{Cancellation, browser::Thumbnail};

/// How long Quick Look may take over one file.
const LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);

/// `qlmanage -t` writes `<name>.png`, at most 256 px a side, into a folder of the caller's. The
/// file is held from file operations while Quick Look reads it, as the sandbox holds it: one
/// that is being changed is refused, and an operation that starts stops Quick Look.
pub(crate) fn thumbnail(path: &Path, cancellation: &Cancellation) -> Result<Thumbnail, String> {
    let name = path.file_name().ok_or("the file has no name")?;
    // Quick Look waits out its whole limit for a file that is not there.
    if !path.is_file() {
        return Err("the file is not there".into());
    }
    let real = path.canonicalize().map_err(|error| error.to_string())?;
    let stop = cancellation.clone();
    let hold = file_activity::hold([path, &real], move || stop.cancel())?;
    hold.settle(render(path, name, cancellation))
}

fn render(path: &Path, name: &OsStr, cancellation: &Cancellation) -> Result<Thumbnail, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut child = Command::new("/usr/bin/qlmanage")
        .args(["-t", "-s", "256", "-o"])
        .arg(folder.path())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let started = Instant::now();
    while child
        .try_wait()
        .map_err(|error| error.to_string())?
        .is_none()
    {
        if cancellation.is_cancelled() || started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Quick Look did not finish".into());
        }
        std::thread::sleep(POLL);
    }
    let mut made = name.to_owned();
    made.push(".png");
    let png = std::fs::read(folder.path().join(made))
        .map_err(|_| "Quick Look made no thumbnail".to_owned())?;
    Ok(Thumbnail {
        png,
        metadata: None,
    })
}

#[cfg(test)]
mod tests;
