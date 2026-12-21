// SPDX-License-Identifier: MIT

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use crate::services::MediaPreviewSize;

use super::{MediaPreviewBackend, ParseOperation, PdfRenderSize, sandbox_command};

mod command_and_gpu;
// These start real renderers, which only bubblewrap confines.
#[cfg(target_os = "linux")]
mod lifecycle_and_output;

const MEDIA_PREVIEW: ParseOperation = ParseOperation::PreviewMedia(MediaPreviewSize {
    width: 640,
    height: 800,
});
const PDF_PREVIEW: ParseOperation = ParseOperation::PreviewPdf(PdfRenderSize {
    width: 640,
    height: 800,
});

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
}

fn args_of(c: &Command) -> Vec<String> {
    c.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}
fn joined(i: &str, op: ParseOperation, v: i32, b: MediaPreviewBackend, d: &[PathBuf]) -> String {
    args_of(&cmd(i, op, v, b, d)).join(" ")
}

#[track_caller]
fn has_all(hay: &str, needles: &[&str]) {
    for n in needles {
        assert!(hay.contains(n), "missing {n:?} in {hay}");
    }
}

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

/// Off Linux nothing confines Strata's helpers, so they refuse before reading the file; macOS
/// draws still images with Quick Look, outside Strata's process.
#[cfg(not(target_os = "linux"))]
#[test]
fn without_a_sandbox_native_parsers_refuse_and_quick_look_draws_stills() {
    let refused = super::no_sandbox_on_this_system();
    let dir = tempfile::tempdir().expect("dir");
    let input = dir.path().join("picture.png");
    std::fs::write(&input, b"\x89PNG\r\n\x1a\n").expect("write");
    let cancellation = super::Cancellation::default();
    let parsed = |operation| {
        super::parse(
            &input,
            operation,
            0,
            MediaPreviewBackend::Software,
            &cancellation,
        )
        .err()
    };

    // Strata's own parsers need the Linux sandbox.
    for operation in [
        ParseOperation::MediaMetadata,
        ParseOperation::InspectImage,
        ParseOperation::DocumentImage,
    ] {
        assert_eq!(
            parsed(operation.clone()),
            Some(refused.clone()),
            "{operation:?}"
        );
    }
    // macOS draws still images with Quick Look instead.
    if cfg!(target_os = "macos") {
        image::RgbaImage::new(64, 48)
            .save(&input)
            .expect("a real image");
        for operation in [
            ParseOperation::ThumbnailImage,
            ParseOperation::PreviewImage,
            PDF_PREVIEW,
        ] {
            let drawn = super::parse(
                &input,
                operation.clone(),
                0,
                MediaPreviewBackend::Software,
                &cancellation,
            );
            assert!(
                drawn.is_ok_and(|output| output.data.starts_with(b"\x89PNG")),
                "{operation:?}"
            );
        }
    }
    assert_eq!(
        super::browser::thumbnail(&input, ParseOperation::ThumbnailImage, &cancellation).err(),
        Some(refused.clone())
    );
    assert_eq!(
        super::stage_secret_anon(b"secret").err(),
        Some(refused.clone())
    );
    assert_eq!(
        super::browser::run(|_, _| unreachable!()).err(),
        Some(refused)
    );
}
