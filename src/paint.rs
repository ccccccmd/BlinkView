//! One scene, two presentation paths. GDI draws the first frame without initializing
//! a graphics device. Direct2D is available from the viewer's hardware option.

mod d2d;
mod film;
mod labels;
pub use film::Film;
mod symbols;
use crate::{geometry::Rect, pixels::Bitmap};
pub use d2d::Gpu;
use d2d::{fr, rgba};
use std::ptr::null_mut;
pub use symbols::{Icon, Symbols};
use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ROUNDED_RECT};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
pub type Color = u32;
fn bgr(c: Color) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | (c >> 16 & 255)
}
fn raw(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.r(),
        bottom: r.b(),
    }
}
fn bitmap_info(w: i32, h: i32, packed: bool) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: if packed { 24 } else { 32 },
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}
pub struct Canvas<'a> {
    pub dc: HDC,
    pub gpu: Option<&'a mut Gpu>,
    pub dirty: Rect,
    pub symbols: &'a mut Symbols,
    pub film: &'a mut Film,
    pub dpi: u32,
}
impl Canvas<'_> {
    pub fn px(&self, dip: i32) -> i32 {
        (dip * self.dpi as i32 + 48) / 96
    }
    pub fn fill(&mut self, r: Rect, c: Color) {
        self.round(r, 0, c)
    }
    pub fn round(&mut self, r: Rect, radius: i32, c: Color) {
        if r.w <= 0 || r.h <= 0 || !r.overlaps(self.dirty) {
            return;
        }
        unsafe {
            if let Some(gpu) = &self.gpu {
                gpu.brush.SetColor(&rgba(c));
                if radius <= 0 {
                    gpu.target.FillRectangle(&fr(r), &gpu.brush)
                } else {
                    gpu.target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: fr(r),
                            radiusX: radius as f32,
                            radiusY: radius as f32,
                        },
                        &gpu.brush,
                    )
                }
            } else {
                let brush = GetStockObject(DC_BRUSH);
                let saved = SetDCBrushColor(self.dc, bgr(c));
                if radius <= 0 {
                    FillRect(self.dc, &raw(r), brush);
                } else {
                    let old = SelectObject(self.dc, brush);
                    let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
                    RoundRect(
                        self.dc,
                        r.x,
                        r.y,
                        r.r() + 1,
                        r.b() + 1,
                        radius * 2,
                        radius * 2,
                    );
                    SelectObject(self.dc, pen);
                    SelectObject(self.dc, old);
                }
                SetDCBrushColor(self.dc, saved);
            }
        }
    }
    pub fn outline(&mut self, r: Rect, px: i32, c: Color) {
        self.fill(Rect::new(r.x, r.y, r.w, px), c);
        self.fill(Rect::new(r.x, r.b() - px, r.w, px), c);
        self.fill(Rect::new(r.x, r.y, px, r.h), c);
        self.fill(Rect::new(r.r() - px, r.y, px, r.h), c)
    }
    pub fn icon(&mut self, r: Rect, kind: Icon, dp: i32, fg: Color, bg: Color) {
        if !r.overlaps(self.dirty) {
            return;
        }
        let size = self.px(dp);
        let (x, y) = r.center();
        let b = self.symbols.mask(kind, size, fg, bg);
        let rect = Rect::new(x - size / 2, y - size / 2, size, size);
        Self::blit(self.dc, &mut self.gpu, rect, b, true);
    }
    pub fn image(&mut self, r: Rect, bmp: &Bitmap, nearest: bool) {
        if r.w > 0 && r.h > 0 && r.overlaps(self.dirty) {
            Self::blit(self.dc, &mut self.gpu, r, bmp, nearest)
        }
    }
    fn blit(dc: HDC, gpu: &mut Option<&mut Gpu>, r: Rect, b: &Bitmap, nearest: bool) {
        if let Some(g) = gpu {
            if g.blit(r, b, nearest).is_err() {
                g.failed = true
            }
            return;
        }
        if b.encoded()
            && (r.w < 256 || nearest || b.size.w > r.w as u32 * 2 || b.size.h > r.h as u32 * 2)
            && let Ok(fitted) = b.fitted()
        {
            Self::blit(dc, gpu, r, &fitted, nearest);
            return;
        }
        let w = b.size.w as i32;
        let h = b.size.h as i32;
        let info = bitmap_info(w, h, b.packed());
        unsafe {
            if !b.encoded() && r.w == w && r.h == h {
                // A native-size tile can extend well past the visible page.
                // Submit only the visible top-down rows, keeping the full stride.
                let mut header = info;
                let (mut y, mut bottom) = (r.y, r.b());
                if h >= 128 {
                    let mut clip = RECT::default();
                    GetClipBox(dc, &mut clip);
                    y = y.max(clip.top);
                    bottom = bottom.min(clip.bottom);
                    if bottom <= y || clip.right <= r.x || clip.left >= r.r() {
                        return;
                    }
                }
                let height = bottom - y;
                header.bmiHeader.biHeight = -height;
                let offset = (y - r.y) as usize * b.stride();
                SetDIBitsToDevice(
                    dc,
                    r.x,
                    y,
                    w as u32,
                    height as u32,
                    0,
                    0,
                    0,
                    height as u32,
                    b.pixels[offset..].as_ptr().cast(),
                    &header,
                    DIB_RGB_COLORS,
                );
            } else if b.encoded() || (!nearest && w <= r.w * 2 && h <= r.h * 2 && r.w >= 256) {
                let mut clip = RECT::default();
                let region = GetClipBox(dc, &mut clip);
                let x = clip.left.max(r.x);
                let y = clip.top.max(r.y);
                let visible =
                    Rect::new(x, y, clip.right.min(r.r()) - x, clip.bottom.min(r.b()) - y);
                if visible.w > 0 && visible.h > 0 {
                    let mut header = info;
                    // Non-contiguous invalidation (title + dock) need not
                    // resample the entire photo between them.
                    let draw = |part: Rect, pixels: &[[u8; 4]]| {
                        header.bmiHeader.biBitCount = 32;
                        header.bmiHeader.biWidth = part.w;
                        header.bmiHeader.biHeight = -part.h;
                        SetDIBitsToDevice(
                            dc,
                            part.x,
                            part.y,
                            part.w as u32,
                            part.h as u32,
                            0,
                            0,
                            0,
                            part.h as u32,
                            pixels.as_ptr().cast(),
                            &header,
                            DIB_RGB_COLORS,
                        );
                    };
                    if region == COMPLEXREGION {
                        let mut draw = draw;
                        // Reject the gaps between controls before expanding JPEG rows.
                        let step = if cfg!(target_arch = "x86_64") && b.encoded() {
                            16
                        } else {
                            64
                        };
                        for y in (visible.y..visible.b()).step_by(step as usize) {
                            let band =
                                Rect::new(visible.x, y, visible.w, (visible.b() - y).min(step));
                            if RectVisible(dc, &raw(band)) != 0 {
                                crate::raster::bands(b, r, band, &mut draw);
                            }
                        }
                    } else {
                        crate::raster::bands(b, r, visible, draw);
                    }
                }
            } else {
                SetStretchBltMode(dc, if nearest { COLORONCOLOR } else { HALFTONE });
                SetBrushOrgEx(dc, 0, 0, null_mut());
                StretchDIBits(
                    dc,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    0,
                    0,
                    w,
                    h,
                    b.pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
        }
    }
    pub fn clip(&mut self, r: Rect) {
        unsafe {
            if let Some(g) = &self.gpu {
                g.target
                    .PushAxisAlignedClip(&fr(r), D2D1_ANTIALIAS_MODE_ALIASED)
            } else {
                SaveDC(self.dc);
                IntersectClipRect(self.dc, r.x, r.y, r.r(), r.b());
            }
        }
    }
    pub fn unclip(&mut self) {
        unsafe {
            if let Some(g) = &self.gpu {
                g.target.PopAxisAlignedClip()
            } else {
                RestoreDC(self.dc, -1);
            }
        }
    }
}
