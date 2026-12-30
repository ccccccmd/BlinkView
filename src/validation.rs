use crate::{
    codec::Decoder,
    geometry::{Area, Size},
    pixels::{Failure, Frame, Goal},
};
use std::{cell::Cell, path::PathBuf};
fn sample(name: &str) -> PathBuf {
    let dir = std::env::var_os("BLINKVIEW_SAMPLES")
        .map(PathBuf::from)
        .unwrap_or(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("samples"),
        );
    dir.join(name)
}
fn open(name: &str, g: Goal, t: u8) -> Frame {
    Decoder::default()
        .decode(&sample(name), g, t, &|| false, &|_| {})
        .unwrap()
}
#[test]
fn tile_matches_full_resolution() {
    for name in ["lake-24MP-seq.jpg", "lake-24MP.jpg", "scroll.png"] {
        let full = open(name, Goal::Copy, 0);
        let req = Area {
            x: 331,
            y: 617,
            w: 803,
            h: 603,
        };
        let tile = open(name, Goal::Tile(req, 1.), 0);
        assert!(tile.area.contains(req));
        assert_eq!(tile.bitmap.size, tile.area.size());
        assert!(tile.cost() < 4 * 1024 * 1024);
        for y in req.y + 1..req.bottom() - 1 {
            let p = ((y * full.src.w + req.x) * 4) as usize;
            let q = (((y - tile.area.y) * tile.area.w + req.x - tile.area.x) * 4) as usize;
            let n = (req.w * 4) as usize;
            // Skip the two edge pixels affected by JPEG chroma interpolation at a crop.
            assert_eq!(
                &full.bitmap.pixels[p + 8..p + n - 8],
                &tile.bitmap.pixels[q + 8..q + n - 8],
                "{name}: row {y}"
            );
        }
    }
}
#[test]
fn preview_and_final() {
    let target = Size::new(1440, 900);
    let goal = Goal::Fit(target);
    let issued = Cell::new(0);
    let image = Decoder::default()
        .decode(&sample("lake-24MP.jpg"), goal, 0, &|| false, &|tiny| {
            assert!(tiny.partial && tiny.bitmap.size.w <= 900);
            issued.set(issued.get() + 1)
        })
        .unwrap();
    let seq = open("lake-24MP-seq.jpg", goal, 0);
    assert_eq!(issued.get(), 1);
    assert!(seq.bitmap.pixels == image.bitmap.pixels)
}
#[test]
fn cancel_large_jpeg() {
    let c = Cell::new(0);
    let r = Decoder::default().decode(
        &sample("lake-24MP.jpg"),
        Goal::Fit(Size::new(1400, 900)),
        0,
        &|| {
            c.set(c.get() + 1);
            c.get() > 8
        },
        &|_| {},
    );
    assert!(matches!(r, Err(Failure::Cancelled)));
}
#[test]
fn cancel_during_progressive_expansion_then_reopen() {
    let mut decoder = Decoder::default();
    let src = sample("lake-24MP.jpg");
    let target = Goal::Fit(Size::new(1500, 1000));
    let previewed = Cell::new(false);
    let polls = Cell::new(0);
    let cancel = || {
        if previewed.get() {
            polls.set(polls.get() + 1);
        }
        polls.get() >= 4
    };
    let aborted = decoder.decode(&src, target, 0, &cancel, &|frame| {
        assert!(frame.partial);
        previewed.set(true);
    });
    assert!(previewed.get());
    assert!(matches!(aborted, Err(Failure::Cancelled)));

    let reopened = decoder.decode(&src, target, 0, &|| false, &|_| {}).unwrap();
    let reference = open("lake-24MP-seq.jpg", target, 0);
    assert!(!reopened.partial);
    assert_eq!(reopened.bitmap.size, reference.bitmap.size);
    assert!(reopened.bitmap.pixels == reference.bitmap.pixels);
}

#[test]
fn four_rotations_preserve_every_pixel() {
    let g = Goal::Fit(Size::new(1440, 900));
    let original = open("lake-24MP-seq.jpg", g, 0);
    let mut frame = original.clockwise(&|| false).unwrap();
    assert_eq!(frame.src, original.src.flipped());
    for _ in 1..4 {
        frame = frame.clockwise(&|| false).unwrap();
    }
    assert_eq!(frame.bitmap.size, original.bitmap.size);
    assert!(frame.bitmap.pixels == original.bitmap.pixels);
    assert!(matches!(
        original.clockwise(&|| true),
        Err(Failure::Cancelled)
    ));
}
#[test]
fn damaged_file_recovers() {
    let mut d = Decoder::default();
    let g = Goal::Fit(Size::new(1280, 720));
    assert!(
        d.decode(&sample("broken.jpg"), g, 0, &|| false, &|_| {})
            .is_err()
    );
    assert_eq!(
        d.decode(&sample("icon.png"), g, 0, &|| false, &|_| {})
            .unwrap()
            .src,
        Size::new(192, 192)
    );
    assert!(
        d.decode(&sample("road.webp"), g, 0, &|| false, &|_| {})
            .is_ok()
    );
}

#[test]
fn compact_fit_matches_full_dct_render_and_saves_space() {
    use crate::{geometry::Rect, raster};
    let src = Size::new(6000, 4000);
    let goal = Goal::Fit(Size::new(1440, 900));
    let raw = open("lake-24MP-seq.jpg", Goal::Tile(src.bounds(), 0.25), 0);
    let expected = Rect::new(0, 0, 1350, 900);
    let mut rendered = Vec::new();
    raster::bands(&raw.bitmap, expected, expected, |_, band| {
        rendered.extend_from_slice(band.as_flattened())
    });
    for name in ["lake-24MP-seq.jpg", "lake-24MP.jpg"] {
        let photo = open(name, goal, 0);
        assert_eq!(photo.bitmap.size, Size::new(1350, 900));
        assert!(photo.cost() < raw.cost());
        assert!(photo.bitmap.bgra() == rendered);
        assert_eq!(photo.cost(), (1350usize * 3).next_multiple_of(4) * 900);
    }
}

#[test]
fn shortened_first_page_keeps_the_full_scalers_pixel_grid() {
    let area = Area {
        x: 0,
        y: 0,
        w: 1280,
        h: 1349,
    };
    for k in [0.826, 0.55, 1., 1.25] {
        let full = open("scroll.png", Goal::Tile(area, k), 0);
        let page = open("scroll.png", Goal::FirstPage(area, k, 1093), 0);
        assert_eq!(page.area.h, 1093);
        assert!(page.cost() < full.cost());
        assert!(page.bitmap.pixels == full.bitmap.pixels[..page.bitmap.pixels.len()]);
        assert!(page.covers(page.area, k));
    }
}
