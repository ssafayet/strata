// SPDX-License-Identifier: MIT

use super::{super::Cancellation, png};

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
    let made = png(&image, 256, &Cancellation::default()).expect("a thumbnail");
    let (width, height) = png_size(&made);
    assert!(
        width <= 256 && height <= 256 && width > height,
        "{width}×{height}"
    );

    let missing = folder.path().join("missing.png");
    assert!(png(&missing, 256, &Cancellation::default()).is_err());

    let cancelled = Cancellation::default();
    cancelled.cancel();
    assert!(png(&image, 256, &cancelled).is_err());
}

/// An image preview reports the image's own size, not the size it was drawn at.
#[test]
fn image_previews_report_the_size_of_the_image() {
    let folder = tempfile::tempdir().expect("a folder");
    let image = folder.path().join("tall.png");
    image::RgbaImage::new(300, 1200)
        .save(&image)
        .expect("the image");
    let drawn = super::render(
        &image,
        &super::super::ParseOperation::PreviewImage,
        &Cancellation::default(),
    )
    .expect("Quick Look answers image previews")
    .expect("a preview");
    assert_eq!(drawn.source_size, Some((300, 1200)));
}
