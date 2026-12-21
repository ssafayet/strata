// SPDX-License-Identifier: MIT

//! macOS's thumbnails, from Quick Look. Strata's preview sandbox does not run on macOS, and
//! Quick Look renders in Apple's own sandboxed generators, which also cover more types.

use std::path::Path;

use strata_core::file_activity;
use strata_preview::sandbox::{Cancellation, browser::Thumbnail, quick_look};

const EDGE: u32 = 256;

/// Quick Look's thumbnail of `path`, at most 256 px a side. The file is held from file
/// operations while Quick Look reads it, as the sandbox holds it: one that is being changed is
/// refused, and an operation that starts stops Quick Look.
pub(crate) fn thumbnail(path: &Path, cancellation: &Cancellation) -> Result<Thumbnail, String> {
    if !path.is_file() {
        return Err("the file is not there".into());
    }
    let real = path.canonicalize().map_err(|error| error.to_string())?;
    let stop = cancellation.clone();
    let hold = file_activity::hold([path, &real], move || stop.cancel())?;
    hold.settle(render(path, cancellation))
}

fn render(path: &Path, cancellation: &Cancellation) -> Result<Thumbnail, String> {
    Ok(Thumbnail {
        png: quick_look::png(path, EDGE, cancellation)?,
        metadata: None,
    })
}
