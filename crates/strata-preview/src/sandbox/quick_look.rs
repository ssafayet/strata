// SPDX-License-Identifier: MIT

//! Still images from Quick Look, on macOS. Strata's own parsers need the Linux sandbox; Quick
//! Look renders in Apple's sandboxed generators, outside Strata's process, and covers images,
//! camera RAW, PDFs (their first page), video frames, and documents.

use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{Cancellation, ImageRenderEdge, ParseOperation, ParseOutput};

/// How long Quick Look may take over one file.
const LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(20);
const THUMBNAIL_EDGE: u32 = 256;

/// `operation`'s still image from Quick Look, or `None` for an operation it does not answer.
pub(super) fn render(
    input: &Path,
    operation: &ParseOperation,
    cancellation: &Cancellation,
) -> Option<Result<ParseOutput, String>> {
    let edge = match operation {
        ParseOperation::ThumbnailImage
        | ParseOperation::ThumbnailRaw
        | ParseOperation::ThumbnailPdf
        | ParseOperation::ThumbnailVideo
        | ParseOperation::ThumbnailCover(_) => THUMBNAIL_EDGE,
        ParseOperation::PreviewImage
        | ParseOperation::PreviewRaw
        | ParseOperation::PreviewCover(_) => ImageRenderEdge::DEFAULT,
        ParseOperation::PreviewImageAt(edge) => edge.get(),
        ParseOperation::PreviewPdf(size) => size.width.max(size.height).unsigned_abs(),
        _ => return None,
    };
    let image = matches!(
        operation,
        ParseOperation::PreviewImage
            | ParseOperation::PreviewImageAt(_)
            | ParseOperation::PreviewRaw
    );
    Some(png(input, edge, cancellation).map(|data| ParseOutput {
        data,
        page: 0,
        // Quick Look draws only a document's first page.
        pages: 1,
        source_size: image.then(|| pixel_size(input)).flatten(),
        text_layer: None,
        model_mesh: None,
    }))
}

/// An image's width and height in pixels, read by `sips` outside Strata's process.
fn pixel_size(path: &Path) -> Option<(u32, u32)> {
    let output = Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let text = String::from_utf8_lossy(&output.stdout);
    let value = |key: &str| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(key)?.trim().parse::<u32>().ok())
    };
    Some((value("pixelWidth:")?, value("pixelHeight:")?))
}

/// `path` drawn by Quick Look as a PNG at most `edge` pixels a side. The caller holds the file
/// from file operations while this reads it.
pub fn png(path: &Path, edge: u32, cancellation: &Cancellation) -> Result<Vec<u8>, String> {
    let name = path.file_name().ok_or("The file has no name")?;
    // Quick Look waits out its whole limit for a file that is not there.
    if !path.is_file() {
        return Err("Preview input is not a regular file".into());
    }
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let mut child = Command::new("/usr/bin/qlmanage")
        .args(["-t", "-s", &edge.to_string(), "-o"])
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
    std::fs::read(folder.path().join(made)).map_err(|_| "Quick Look made no preview".to_owned())
}

#[cfg(test)]
mod tests;
