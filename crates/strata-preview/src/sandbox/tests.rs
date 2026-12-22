// SPDX-License-Identifier: MIT

#[cfg(target_os = "linux")]
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "linux")]
use crate::services::MediaPreviewSize;

#[cfg(target_os = "linux")]
use super::{MediaPreviewBackend, ParseOperation, PdfRenderSize, sandbox_command};

// bubblewrap's command lines, and renderers it confines.
#[cfg(target_os = "linux")]
mod command_and_gpu;
#[cfg(target_os = "linux")]
mod lifecycle_and_output;
#[cfg(target_os = "macos")]
mod seatbelt;

#[cfg(target_os = "linux")]
const MEDIA_PREVIEW: ParseOperation = ParseOperation::PreviewMedia(MediaPreviewSize {
    width: 640,
    height: 800,
});
#[cfg(target_os = "linux")]
const PDF_PREVIEW: ParseOperation = ParseOperation::PreviewPdf(PdfRenderSize {
    width: 640,
    height: 800,
});

#[cfg(target_os = "linux")]
fn cmd(
    input: &str,
    op: ParseOperation,
    value: i32,
    backend: MediaPreviewBackend,
    devices: &[PathBuf],
) -> Command {
    sandbox_command(
        Path::new("/usr/bin/bwrap"),
        Path::new("/tmp/strata"),
        Path::new(input),
        Path::new("/tmp/private-output"),
        op,
        value,
        backend,
        devices,
    )
    .expect("a Linux sandbox command")
}

#[cfg(target_os = "linux")]
fn args_of(c: &Command) -> Vec<String> {
    c.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}
#[cfg(target_os = "linux")]
fn joined(i: &str, op: ParseOperation, v: i32, b: MediaPreviewBackend, d: &[PathBuf]) -> String {
    args_of(&cmd(i, op, v, b, d)).join(" ")
}

#[cfg(target_os = "linux")]
#[track_caller]
fn has_all(hay: &str, needles: &[&str]) {
    for n in needles {
        assert!(hay.contains(n), "missing {n:?} in {hay}");
    }
}

#[cfg(target_os = "linux")]
#[track_caller]
fn has_none(hay: &str, needles: &[&str]) {
    for n in needles {
        assert!(!hay.contains(n), "unexpected {n:?} in {hay}");
    }
}

#[cfg(target_os = "linux")]
#[track_caller]
fn check_valid(op: &ParseOperation, cases: &[(&[u8], bool)]) {
    for (d, ok) in cases {
        assert_eq!(super::valid_output(op.clone(), d), *ok, "{op:?}");
    }
}
