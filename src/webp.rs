//! WebP decoding with scaled, externally owned BGRA output. Native allocations
//! are scoped to a single call. Animation support is limited to the first canvas.
use crate::{
    geometry::{Area, Orient, Size},
    pixels::{Bitmap, Failure, Frame, Goal, Result, bytes},
};
use libwebp_sys::{
    self as webp,
    VP8StatusCode::VP8_STATUS_OK,
    WEBP_CSP_MODE::{MODE_BGR, MODE_BGRA, MODE_bgrA},
};
use std::{fs::File, io::Read, ptr::null_mut};

pub fn decode(
    mut file: File,
    len: u64,
    orient: Orient,
    goal: Goal,
    cancelled: &dyn Fn() -> bool,
) -> Result<Frame> {
    if len > 128 << 20 || matches!(goal, Goal::Warm(_) | Goal::Thumb(_)) && len > 16 << 20 {
        return Err(Failure::TooBig);
    }
    let mut input = bytes(len as usize)?;
    for chunk in input.chunks_mut(64 << 10) {
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        file.read_exact(chunk).map_err(|_| Failure::Io)?;
    }
    decode_bytes(input, orient, goal, cancelled)
}

fn decode_bytes(
    input: Vec<u8>,
    orient: Orient,
    goal: Goal,
    cancelled: &dyn Fn() -> bool,
) -> Result<Frame> {
    let len = input.len() as u64;
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    let mut config = webp::WebPDecoderConfig::new().map_err(|_| Failure::Unsupported)?;
    // SAFETY: input is immutable for this call and config belongs to this worker.
    if unsafe { webp::WebPGetFeatures(input.as_ptr(), input.len(), &mut config.input) }
        != VP8_STATUS_OK
    {
        return Err(Failure::Invalid);
    }
    let size = Size::new(config.input.width as u32, config.input.height as u32);
    let src = orient.size(size);
    let (requested, desired) = goal.desired(src)?;
    let animated = config.input.has_animation != 0;
    let max = if animated {
        8_000_000
    } else if goal.is_thumb() || matches!(goal, Goal::Warm(_)) {
        12_000_000
    } else {
        28_000_000
    };
    if size.pixels() > max {
        return Err(Failure::TooBig);
    }
    let mode = if goal.is_copy() { MODE_BGRA } else { MODE_bgrA };
    let (mut bitmap, area) = if animated {
        (first_canvas(&input, size, mode)?, src.bounds())
    } else {
        let raw = orient.inverse().area(requested, src);
        let (crop, dst) = aligned(raw, orient.size(desired), goal);
        let packed = config.input.has_alpha == 0
            && matches!(goal, Goal::Open(_) | Goal::Fit(_) | Goal::Warm(_))
            && dst != crop.size();
        let mut out = if packed {
            Bitmap::bgr(dst)?
        } else {
            Bitmap::blank(dst)?
        };
        let options = &mut config.options;
        if crop != size.bounds() {
            options.use_cropping = 1;
            options.crop_left = crop.x as i32;
            options.crop_top = crop.y as i32;
            options.crop_width = crop.w as i32;
            options.crop_height = crop.h as i32;
        }
        if dst != crop.size() {
            options.use_scaling = 1;
            options.scaled_width = dst.w as i32;
            options.scaled_height = dst.h as i32;
        }
        config.output.colorspace = if packed { MODE_BGR } else { mode };
        config.output.is_external_memory = 1;
        config.output.u.RGBA = webp::WebPRGBABuffer {
            rgba: out.pixels.as_mut_ptr(),
            stride: out.stride() as i32,
            size: out.pixels.len(),
        };
        // SAFETY: the destination is exactly stride * height bytes and remains
        // exclusively owned by out. WebPFreeDecBuffer leaves external bytes alone.
        let status = unsafe {
            let result = webp::WebPDecode(input.as_ptr(), input.len(), &mut config);
            webp::WebPFreeDecBuffer(&mut config.output);
            result
        };
        if status != VP8_STATUS_OK {
            return Err(Failure::Invalid);
        }
        (out, orient.area(crop, size))
    };
    drop(input);
    if cancelled() {
        return Err(Failure::Cancelled);
    }
    if !goal.is_copy() && (config.input.has_alpha != 0 || animated) {
        bitmap.background(orient.inverse().area(area, src))
    }
    if let Goal::Thumb(limit) = goal
        && animated
    {
        bitmap = Bitmap::preview(&bitmap.pixels, size, size.fit(orient.size(limit)))?;
    }
    Ok(Frame {
        bitmap: bitmap.orient(orient)?,
        src,
        area,
        bytes: len,
        partial: false,
    })
}

// Chroma samples are shared by a 2x2 block. Include the preceding row/column
// when the region starts at an odd offset, keeping the coordinates exact.
fn aligned(raw: Area, desired: Size, goal: Goal) -> (Area, Size) {
    if let Goal::Tile(_, k) | Goal::FirstPage(_, k, _) = goal {
        let x = raw.x & !1;
        let y = raw.y & !1;
        let area = Area {
            x,
            y,
            w: raw.right() - x,
            h: raw.bottom() - y,
        };
        (
            area,
            area.size()
                .scaled(k.clamp(0.001, 1.))
                .limited(crate::pixels::DISPLAY_PIXELS),
        )
    } else {
        (raw, desired)
    }
}
fn first_canvas(input: &[u8], size: Size, mode: webp::WEBP_CSP_MODE) -> Result<Bitmap> {
    let data = webp::WebPData {
        bytes: input.as_ptr(),
        size: input.len(),
    };
    let options = webp::WebPAnimDecoderOptions {
        color_mode: mode,
        use_threads: 0,
        padding: [0; 7],
    };
    let mut out = Bitmap::blank(size)?;
    // SAFETY: the decoder borrows input for this scope only. Check the actual
    // canvas dimensions before copying the complete, composed first frame.
    unsafe {
        let dec = webp::WebPAnimDecoderNewInternal(&data, &options, webp::WebPGetDemuxABIVersion());
        if dec.is_null() {
            return Err(Failure::Invalid);
        }
        let mut ptr = null_mut();
        let mut ts = 0;
        let mut info = std::mem::zeroed::<webp::WebPAnimInfo>();
        let ok = webp::WebPAnimDecoderGetInfo(dec, &mut info) != 0
            && info.canvas_width == size.w
            && info.canvas_height == size.h
            && webp::WebPAnimDecoderGetNext(dec, &mut ptr, &mut ts) != 0
            && !ptr.is_null();
        if ok {
            std::ptr::copy_nonoverlapping(ptr, out.pixels.as_mut_ptr(), out.pixels.len());
        }
        webp::WebPAnimDecoderDelete(dec);
        if !ok {
            return Err(Failure::Invalid);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> (Vec<u8>, Vec<u8>) {
        let mut pixels = Vec::new();
        for i in 0..240u8 {
            pixels.extend([i, 124, 224, if i % 3 == 1 { 75 } else { 255 }]);
        }
        let mut encoded = null_mut();
        unsafe {
            let n = webp::WebPEncodeLosslessBGRA(pixels.as_ptr(), 20, 12, 20 * 4, &mut encoded);
            assert!(n > 0 && !encoded.is_null());
            let bytes = std::slice::from_raw_parts(encoded, n).to_vec();
            webp::WebPFree(encoded.cast());
            (pixels, bytes)
        }
    }
    #[test]
    fn webp_copy_keeps_straight_alpha_and_rotated_crops_align() {
        let (pixels, bytes) = sample();
        let copy = decode_bytes(bytes.clone(), Orient::default(), Goal::Copy, &|| false).unwrap();
        assert_eq!(copy.bitmap.pixels, pixels);
        for turn in 0..4 {
            let orient = Orient::new(1, turn);
            let a = Area {
                x: 3,
                y: 3,
                w: 7,
                h: 5,
            };
            let t = decode_bytes(bytes.clone(), orient, Goal::Tile(a, 1.), &|| false).unwrap();
            assert!(t.area.contains(a));
            assert_eq!(t.area.size(), t.bitmap.size);
            let all = decode_bytes(bytes.clone(), orient, Goal::Fit(Size::new(40, 40)), &|| {
                false
            })
            .unwrap();
            for y in a.y..a.bottom() {
                for x in a.x..a.right() {
                    let i = ((y * all.src.w + x) * 4) as usize;
                    let j = (((y - t.area.y) * t.area.w + x - t.area.x) * 4) as usize;
                    assert_eq!(all.bitmap.pixels[i..i + 4], t.bitmap.pixels[j..j + 4]);
                }
            }
        }
    }
    #[test]
    fn animated_webp_first_canvas() {
        let (original, encoded) = sample();
        fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
            let mut out = id.to_vec();
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
            if data.len() % 2 == 1 {
                out.push(0)
            }
            out
        }
        let mut animation = b"WEBP".to_vec();
        animation.extend(chunk(b"VP8X", &[18, 0, 0, 0, 19, 0, 0, 11, 0, 0]));
        animation.extend(chunk(b"ANIM", &[0; 6]));
        let mut frame = vec![0, 0, 0, 0, 0, 0, 19, 0, 0, 11, 0, 0, 80, 0, 0, 2];
        frame.extend_from_slice(&encoded[12..]);
        animation.extend(chunk(b"ANMF", &frame));
        animation.extend(chunk(b"ANMF", &frame));
        let raw = chunk(b"RIFF", &animation);
        let pic = decode_bytes(raw, Orient::default(), Goal::Copy, &|| false).unwrap();
        assert_eq!(pic.bitmap.pixels, original);
    }
}
