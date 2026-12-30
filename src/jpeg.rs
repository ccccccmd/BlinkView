//! Decode directly into the final BGRA buffer. Use libjpeg's DCT scaling and
//! horizontal crop, and consume a progressive image only once.
use crate::geometry::{Area, Orient, Size};
use crate::pixels::{Bitmap, DISPLAY_PIXELS, Failure, Frame, Goal, Result};
use core::ffi::{c_int, c_void};

#[repr(C)]
struct Request {
    iw: u32,
    ih: u32,
    eighths: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    progressive: u32,
    preview: u32,
    max_coefficients: u64,
}
unsafe extern "C" {
    fn bv_jpeg(
        path: *const u16,
        job: *const Request,
        dst: *mut u8,
        len: usize,
        check: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
        ctx: *mut c_void,
    ) -> c_int;
}
struct Context<'a> {
    cancelled: &'a dyn Fn() -> bool,
    show: &'a dyn Fn(Frame),
    ptr: *const u8,
    size: Size,
    source: Size,
    orientation: Orient,
    bytes: u64,
}
unsafe extern "C" fn checkpoint(ctx: *mut c_void, preview: c_int) -> c_int {
    // SAFETY: the C shim is synchronous and never keeps a pointer after returning.
    let c = unsafe { &*ctx.cast::<Context<'_>>() };
    if (c.cancelled)() {
        return 1;
    }
    if preview != 0 {
        // The C decoder pauses after the first scan. Keep a small, independent
        // preview, so the second pass can overwrite its own buffer immediately.
        let pixels = unsafe { std::slice::from_raw_parts(c.ptr, (c.size.pixels() * 4) as usize) };
        let tiny = c.size.fit(Size::new(900, 600));
        if let Ok(bitmap) =
            Bitmap::preview(pixels, c.size, tiny).and_then(|b| b.orient(c.orientation))
        {
            (c.show)(Frame {
                bitmap,
                src: c.source,
                area: c.source.bounds(),
                bytes: c.bytes,
                partial: true,
            });
        }
    }
    0
}

fn select(src: Size, orient: Orient, goal: Goal) -> Result<(u32, Area, Area)> {
    let physical = orient.size(src);
    let (rect, wanted) = goal.desired(physical)?;
    let raw = orient.inverse().area(rect, physical);
    let req = orient.size(wanted);
    let div = [8, 4, 2, 1]
        .into_iter()
        .find(|&n| raw.w.div_ceil(n) >= req.w && raw.h.div_ceil(n) >= req.h)
        .unwrap_or(1);
    let x = raw.x / div / 96 * 96; // common multiple of 8, 16, 24 and 32 pixel iMCUs
    let y = raw.y / div;
    let w = raw.right().div_ceil(div) - x;
    let h = raw.bottom().div_ceil(div) - y;
    let aligned = Area {
        x: x * div,
        y: y * div,
        w: (w * div).min(src.w - x * div),
        h: (h * div).min(src.h - y * div),
    };
    let out = Area { x, y, w, h };
    if !goal.is_copy() && out.size().pixels() > DISPLAY_PIXELS * 2 {
        // A power-of-two step can overshoot a small destination by nearly 4x.
        // Reduce once more rather than allocating a full 100+ MiB bitmap.
        if div == 8 {
            return Err(Failure::TooBig);
        }
        let reduced = Area {
            x: x / 2,
            y: y / 2,
            w: (x + w).div_ceil(2) - x / 2,
            h: (y + h).div_ceil(2) - y / 2,
        };
        let d = div * 2;
        let cx = reduced.x / 96 * 96;
        let roi = Area {
            x: cx,
            w: reduced.right() - cx,
            ..reduced
        };
        let phys = Area {
            x: roi.x * d,
            y: roi.y * d,
            w: (roi.w * d).min(src.w - roi.x * d),
            h: (roi.h * d).min(src.h - roi.y * d),
        };
        return Ok((d, roi, orient.area(phys, src)));
    }
    Ok((div, out, orient.area(aligned, src)))
}

pub struct Source<'a> {
    pub path: &'a [u16],
    pub src: Size,
    pub progressive: bool,
    pub orientation: Orient,
    pub bytes: u64,
}
pub fn decode(
    source: Source<'_>,
    goal: Goal,
    cancelled: &dyn Fn() -> bool,
    show: &dyn Fn(Frame),
) -> Result<Frame> {
    let Source {
        path,
        src,
        progressive,
        orientation,
        bytes,
    } = source;
    let (divisor, mut r, area) = select(src, orientation, goal)?;
    let full = orientation.size(src);
    let mut eighths = 8 / divisor;
    if matches!(goal, Goal::Fit(_) | Goal::Warm(_)) && area == full.bounds() {
        let (_, wanted) = goal.desired(full)?;
        let needed = orientation.size(wanted);
        // 3/8, 5/8, 6/8 and 7/8 avoid allocating a full image just above a power-of-two step.
        for k in 1..eighths {
            let candidate = Size::new((src.w * k).div_ceil(8), (src.h * k).div_ceil(8));
            if candidate.w >= needed.w && candidate.h >= needed.h {
                r = candidate.bounds();
                eighths = k;
                break;
            }
        }
    }
    // A preview of a medium-sized image can still be painting when the final
    // scan arrives. Reserve that extra surface for larger photos.
    let early = progressive && src.pixels() >= 6_000_000 && goal.is_fit() && area == full.bounds();
    let max_coefficients = if matches!(goal, Goal::Warm(_)) {
        24 << 20
    } else if goal.is_thumb() {
        20 << 20
    } else if goal.is_copy() {
        100 << 20
    } else {
        144 << 20
    };
    let job = Request {
        iw: src.w,
        ih: src.h,
        eighths,
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        progressive: progressive.into(),
        preview: early.into(),
        max_coefficients,
    };
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    let len = (r.size().pixels() * 4) as usize;
    if len == 0
        || r.size().pixels() > crate::pixels::MAX_COPY
        || matches!(goal, Goal::Warm(_)) && len > 28 << 20
    {
        return Err(Failure::TooBig);
    }
    // Hand spare capacity to libjpeg. Zero-filling a surface that the decoder
    // always overwrites costs both a memory pass and earlier page commitment.
    let mut pixels = Vec::<u8>::new();
    pixels.try_reserve_exact(len).map_err(|_| Failure::TooBig)?;
    let ptr = pixels.as_mut_ptr();
    let mut state = Context {
        cancelled,
        show,
        ptr,
        size: r.size(),
        source: full,
        orientation,
        bytes,
    };
    // Both sides verify dimensions and destination length. Errors and cancellation
    // leave this function without publishing partially initialized pixels.
    let status = unsafe {
        bv_jpeg(
            path.as_ptr(),
            &job,
            ptr,
            len,
            checkpoint,
            (&mut state as *mut Context<'_>).cast(),
        )
    };
    match status {
        0 => (),
        2 => return Err(Failure::Cancelled),
        3 => return Err(Failure::Unsupported),
        4 => return Err(Failure::TooBig),
        _ => return Err(Failure::Invalid),
    }
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    // SAFETY: status 0 requires exactly h successful scanlines of w BGRA pixels.
    // The shim verifies the dimensions, components and byte count before writing.
    unsafe { pixels.set_len(len) };
    let mut image = Bitmap::from_raw(r.size(), pixels);
    if let Goal::Thumb(dst) = goal {
        let small = r.size().fit(orientation.size(dst));
        if small != r.size() {
            image = Bitmap::preview(&image.pixels, r.size(), small)?
        }
    }
    let bitmap = image.orient(orientation)?;
    Ok(Frame {
        bitmap,
        src: full,
        area,
        bytes,
        partial: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dct_matches_view() {
        let (d, b, a) = select(
            Size::new(6000, 4000),
            Orient::default(),
            Goal::Fit(Size::new(1440, 900)),
        )
        .unwrap();
        assert_eq!(d, 4);
        assert_eq!(b.size(), Size::new(1500, 1000));
        assert_eq!(a, Size::new(6000, 4000).bounds());
    }
    #[test]
    fn tile_covers_each_orientation() {
        let s = Size::new(6001, 4005);
        for tag in 1..=8 {
            let o = Orient::new(tag, 0);
            let a = Area {
                x: 999,
                y: 443,
                w: 1295,
                h: 901,
            };
            for factor in [0.2, 0.3, 0.72, 1., 3.] {
                let (_, b, mapped) = select(s, o, Goal::Tile(a, factor)).unwrap();
                assert_eq!(b.x % 96, 0);
                assert!(mapped.contains(a));
                assert!(o.size(s).bounds().contains(mapped))
            }
        }
    }
}
