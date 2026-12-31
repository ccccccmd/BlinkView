//! Decode directly into the final BGRA buffer. Use libjpeg's DCT scaling and
//! horizontal crop, and consume a progressive image only once.
use crate::geometry::{Area, Orient, Size};
use crate::pixels::{Bitmap, DISPLAY_PIXELS, Failure, Frame, Goal, Result};
use core::ffi::{c_int, c_void};
mod strips;
use strips::Feed as Strips;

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
        strip: Option<unsafe extern "C" fn(*mut c_void, u32, u32) -> c_int>,
        ctx: *mut c_void,
    ) -> c_int;
}
struct Context<'a> {
    cancelled: &'a dyn Fn() -> bool,
    show: &'a dyn Fn(Frame),
    ptr: *const u8,
    strips: Option<Strips>,
    capacity_rows: u32,
    size: Size,
    source: Size,
    orientation: Orient,
    bytes: u64,
}
unsafe extern "C" fn receive(ctx: *mut c_void, y: u32, rows: u32) -> c_int {
    // SAFETY: C calls synchronously with initialized BGRA rows, reusing the
    // scratch allocation only after we return. No borrowed pixels escape.
    let c = unsafe { &mut *ctx.cast::<Context<'_>>() };
    if (c.cancelled)() {
        return 2;
    }
    if rows == 0 || rows > c.capacity_rows || y >= c.size.h || rows > c.size.h - y {
        return 1;
    }
    let len = rows as usize * c.size.w as usize * 4;
    let data = unsafe { std::slice::from_raw_parts(c.ptr, len) };
    if c.strips.as_mut().is_some_and(|s| s.push(y, data)) {
        0
    } else {
        1
    }
}

unsafe extern "C" fn checkpoint(ctx: *mut c_void, preview: c_int) -> c_int {
    // SAFETY: the C shim is synchronous and never keeps a pointer after returning.
    let c = unsafe { &mut *ctx.cast::<Context<'_>>() };
    if (c.cancelled)() {
        return 1;
    }
    if preview != 0 {
        let preview = if let Some(strips) = &mut c.strips {
            strips.preview()
        } else {
            // In direct mode C validated the full allocation and filled every row.
            let pixels =
                unsafe { std::slice::from_raw_parts(c.ptr, (c.size.pixels() * 4) as usize) };
            Bitmap::preview(pixels, c.size, c.size.fit(Size::new(900, 600)))
        };
        if let Ok(bitmap) = preview.and_then(|b| b.orient(c.orientation)) {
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
    if matches!(goal, Goal::Open(_) | Goal::Fit(_) | Goal::Warm(_)) && area == full.bounds() {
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
    // Even a single progressive component needs one 16-bit coefficient
    // per source pixel. Reject over-budget warmups before allocating output.
    if progressive && src.pixels() * 2 > max_coefficients {
        return Err(Failure::TooBig);
    }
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
    // Exact-size fit buffers avoid repeated interpolation on every repaint.
    // A cropped tile uses the projected size of the aligned iMCU rectangle.
    // Keep the original DCT grid for native copy, rotation and halftone.
    let sized = match goal {
        Goal::Thumb(dst) => Some(r.size().fit(orientation.size(dst))),
        Goal::Tile(_, k) if orientation == Orient::default() && k > 0. && k < 1. => {
            let dst = area.size().scaled(k);
            (dst.w >= 256
                && dst.w <= r.w
                && dst.h <= r.h
                && r.w <= 2 * dst.w
                && r.h <= 2 * dst.h
                && dst.pixels() <= DISPLAY_PIXELS)
                .then_some(dst)
        }
        Goal::Open(_) | Goal::Fit(_) | Goal::Warm(_)
            if orientation == Orient::default() && area == full.bounds() =>
        {
            let (_, dst) = goal.desired(full)?;
            // Near-identical sizes don't repay the extra strip bookkeeping.
            (dst.pixels() * 8 <= r.size().pixels() * 7
                && dst.w >= 256
                && dst.w <= r.w
                && dst.h <= r.h
                && r.w <= 2 * dst.w
                && r.h <= 2 * dst.h)
                .then_some(dst)
        }
        _ => None,
    }
    .filter(|&size| size != r.size());
    let retained = sized.unwrap_or(r.size()).pixels();
    if retained == 0
        || retained > crate::pixels::MAX_COPY
        || matches!(goal, Goal::Warm(_)) && retained * 4 > crate::cache::NEIGHBOR_BYTES
    {
        return Err(Failure::TooBig);
    }
    let strips = sized
        .map(|dst| Strips::new(r.size(), dst, early, goal, full))
        .transpose()?;
    let height = if strips.is_some() {
        r.h.min(strips::band_height(r.w, early))
    } else {
        r.h
    };
    let len = height as usize * r.w as usize * 4;
    // Hand spare capacity to libjpeg. Zero-filling a surface that the decoder
    // always overwrites costs both a memory pass and earlier page commitment.
    let mut pixels = Vec::<u8>::new();
    pixels.try_reserve_exact(len).map_err(|_| Failure::TooBig)?;
    let ptr = pixels.as_mut_ptr();
    let mut state = Context {
        cancelled,
        show,
        ptr,
        strips,
        capacity_rows: height,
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
            if sized.is_some() { Some(receive) } else { None },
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
    let image = if let Some(strips) = state.strips {
        strips.finish()?
    } else {
        // SAFETY: direct mode verified the destination length and completed
        // exactly h scanlines of w BGRA pixels before reporting success.
        unsafe { pixels.set_len(len) };
        Bitmap::from_raw(r.size(), pixels)
    };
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
