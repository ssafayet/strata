// SPDX-License-Identifier: MIT

use super::thumbnail;
use strata_preview::sandbox::Cancellation;

fn png_size(png: &[u8]) -> (u32, u32) {
    let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().expect("a PNG header"));
    assert_eq!(&png[1..4], b"PNG");
    (word(16), word(20))
}

/// Quick Look draws a PNG of at most 256 px for an image, and says so when it makes none.
#[test]
fn quick_look_draws_bounded_pngs_and_reports_files_it_cannot_draw() {
    let folder = tempfile::tempdir().expect("a folder");
    let image = folder.path().join("wide.png");
    image::RgbaImage::new(900, 300)
        .save(&image)
        .expect("the image");
    let made = thumbnail(&image, &Cancellation::default()).expect("a thumbnail");
    let (width, height) = png_size(&made.png);
    assert!(
        width <= 256 && height <= 256 && width > height,
        "{width}×{height}"
    );

    let missing = folder.path().join("missing.png");
    assert!(thumbnail(&missing, &Cancellation::default()).is_err());

    let cancelled = Cancellation::default();
    cancelled.cancel();
    assert!(thumbnail(&image, &cancelled).is_err());
}
