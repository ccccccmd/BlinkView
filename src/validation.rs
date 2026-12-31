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

#[test]
fn opening_keeps_the_quarter_grid_when_it_fits() {
    use crate::{geometry::Rect, raster};
    let src = Size::new(6000, 4000);
    let port = Size::new(1260, 749);
    let name = "lake-24MP-seq.jpg";
    let photo = open(name, Goal::Open(port), 0);
    let progressive = open("lake-24MP.jpg", Goal::Open(port), 0);
    assert_eq!(photo.bitmap.encoded(), progressive.bitmap.encoded());
    assert!(photo.bitmap.bgra() == progressive.bitmap.bgra());
    let neighbor = open(name, Goal::Fit(port), 0);
    assert!(!neighbor.bitmap.encoded());
    assert!(photo.cost() <= neighbor.cost());
    if !photo.bitmap.encoded() {
        assert!(photo.bitmap.pixels == neighbor.bitmap.pixels);
        return;
    }
    let reference = open(name, Goal::Tile(src.bounds(), 0.25), 0);
    assert!(photo.covers(src.bounds(), 1.2 * port.h as f64 / src.h as f64));
    assert!(photo.bitmap.bgra() == reference.bitmap.pixels);
    let render = |frame: &Frame, size: Size| {
        let dest = Rect::new(0, 0, size.w as i32, size.h as i32);
        let mut result = Vec::new();
        raster::bands(&frame.bitmap, dest, dest, |_, band| {
            result.extend_from_slice(band.as_flattened())
        });
        result
    };
    let fit = src.fit(port);
    assert!(render(&photo, fit) == neighbor.bitmap.bgra());
    let step = src.scaled(1.2 * port.h as f64 / src.h as f64);
    assert!(render(&photo, step) == render(&reference, step));
    let turn = photo.clockwise(&|| false).unwrap();
    assert!(turn.bitmap.pixels == neighbor.clockwise(&|| false).unwrap().bitmap.pixels);
}

#[test]
fn one_wheel_step_uses_the_display_tolerance_at_125_percent_dpi() {
    let src = Size::new(6000, 4000);
    let grid = Size::new(1500, 1000);
    let port = Size::new(1575, 839);
    let step = 1.2 * src.fit_scale(port);
    assert!(Frame::covers_scale(grid, src, step));
    assert!(!Frame::covers_scale(
        grid,
        src,
        1.2 * src.fit_scale(Size::new(1575, 841))
    ));
    let name = "lake-24MP-seq.jpg";
    let photo = open(name, Goal::Open(port), 0);
    let fitted = open(name, Goal::Fit(port), 0);
    assert!(photo.cost() <= fitted.cost());
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")) {
        return;
    }
    assert!(photo.bitmap.encoded());
    assert!(photo.covers(src.bounds(), step));
    assert!(photo.bitmap.bgra() == open(name, Goal::Tile(src.bounds(), 0.25), 0).bitmap.pixels);
}

#[test]
fn projected_jpeg_tile_matches_the_aligned_dct_crop() {
    use crate::{geometry::Rect, raster};
    let region = Area {
        x: 433,
        y: 202,
        w: 4001,
        h: 2985,
    };
    for k in [0.27, 0.39] {
        let snapped = open("lake-24MP-seq.jpg", Goal::Tile(region, k), 0);
        let raw = open("lake-24MP-seq.jpg", Goal::Tile(region, 0.5), 0);
        assert_eq!(snapped.area, raw.area);
        assert!(snapped.covers(region, k));
        assert!(snapped.cost() < raw.cost());
        let size = snapped.area.size().scaled(k);
        assert_eq!(snapped.bitmap.size, size);
        let r = Rect::new(0, 0, size.w as i32, size.h as i32);
        let mut pixels = Vec::new();
        raster::bands(&raw.bitmap, r, r, |_, b| {
            pixels.extend_from_slice(b.as_flattened())
        });
        assert!(pixels == snapped.bitmap.bgra());
    }
}

#[test]
fn native_opaque_wic_photo_matches_original_bgra() {
    let area = Size::new(3840, 2160);
    let image = open("screen-4k.png", Goal::Fit(area), 0);
    let original = open("screen-4k.png", Goal::Copy, 0);
    assert_eq!(image.src, area);
    assert_eq!(image.bitmap.size, area);
    assert!(image.cost() <= original.cost());
    assert!(image.bitmap.bgra() == original.bitmap.pixels);
}

#[test]
fn small_view_keeps_exact_jpeg_samples_within_fit_budget() {
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")) {
        return;
    }
    let src = Size::new(6000, 4000);
    let port = Size::new(901, 592);
    let step = src.fit_scale(port) * 1.2;
    for (name, alternate) in [
        ("lake-24MP-seq.jpg", "lake-24MP.jpg"),
        ("coast-24MP.jpg", "coast-progressive.jpg"),
    ] {
        let fitted = open(name, Goal::Fit(port), 0);
        let photo = open(name, Goal::Open(port), 0);
        let progressive = open(alternate, Goal::Open(port), 0);
        let original = open(name, Goal::Tile(src.bounds(), 0.25), 0);
        for frame in [photo, progressive] {
            assert!(frame.cost() <= fitted.cost());
            assert!(frame.covers(src.bounds(), step));
            assert!(frame.bitmap.bgra() == original.bitmap.pixels);
            assert!(frame.bitmap.fitted().unwrap().pixels == fitted.bitmap.pixels);
        }
    }
}

#[test]
fn progressive_bands_match_sequential_pixels_through_the_last_partial_mcu() {
    for sampling in ["gray", "444", "422"] {
        let goal = Goal::Fit(Size::new(3001, 2003));
        let reference = open(&format!("odd-{sampling}-standard.jpg"), goal, 0);
        let previewed = Cell::new(false);
        let image = Decoder::default()
            .decode(
                &sample(&format!("odd-{sampling}-progressive.jpg")),
                goal,
                0,
                &|| false,
                &|frame| previewed.set(frame.partial),
            )
            .unwrap();
        assert!(previewed.get());
        assert_eq!(image.bitmap.size, Size::new(3001, 2003));
        assert!(image.bitmap.pixels == reference.bitmap.pixels, "{sampling}");
    }
}

#[test]
fn photo_scans_match_at_fit_and_at_the_first_zoom_step() {
    let port = Size::new(901, 592);
    for goal in [Goal::Fit(port), Goal::Open(port)] {
        let reference = open("coast-24MP.jpg", goal, 0);
        for name in [
            "progressive",
            "restart",
            "many",
            "comments",
            "fallback",
            "tables",
        ] {
            let path = sample(&format!("coast-{name}.jpg"));
            let partial = Cell::new(false);
            let frame = Decoder::default()
                .decode(&path, goal, 0, &|| false, &|view| partial.set(view.partial))
                .unwrap();
            assert!(partial.get());
            assert_eq!(frame.bitmap.size, reference.bitmap.size);
            assert_eq!(frame.cost(), reference.cost());
            assert!(frame.bitmap.bgra() == reference.bitmap.bgra(), "{name}");
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn progressive_zoom_matches_the_sequential_crop_across_skipped_bands() {
    // The first case skips whole iMCU rows and ends mid-image. The second
    // includes a partial final iMCU and the right edge of an odd-sized image.
    let region = Area {
        x: 433,
        y: 1703,
        w: 4201,
        h: 851,
    };
    let goal = Goal::Tile(region, 0.27);
    let reference = open("coast-24MP.jpg", goal, 0);
    for kind in [
        "progressive",
        "restart",
        "many",
        "comments",
        "fallback",
        "tables",
    ] {
        let tile = open(&format!("coast-{kind}.jpg"), goal, 0);
        assert_eq!(tile.area, reference.area);
        assert_eq!(tile.bitmap.size, reference.bitmap.size);
        assert!(tile.bitmap.bgra() == reference.bitmap.bgra(), "{kind}");
    }

    let corner = Area {
        x: 1685,
        y: 1766,
        w: 1316,
        h: 237,
    };
    for sampling in ["gray", "444", "422"] {
        let goal = Goal::Tile(corner, 0.5);
        let reference = open(&format!("odd-{sampling}-standard.jpg"), goal, 0);
        let tile = open(&format!("odd-{sampling}-progressive.jpg"), goal, 0);
        assert_eq!(tile.area, reference.area);
        assert_eq!(tile.bitmap.size, reference.bitmap.size);
        assert!(tile.bitmap.bgra() == reference.bitmap.bgra(), "{sampling}");
    }
}
