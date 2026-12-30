//! Direct2D resources are owned by one window and one thread.
use windows::{
    Win32::{
        Foundation::HWND as WinHwnd,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
    core::{Result as WinResult, w},
};

use super::Color;
use crate::{
    geometry::{Rect, Size},
    pixels::Bitmap,
};
use std::collections::{BTreeMap, btree_map::Entry};
use windows_sys::Win32::Foundation::HWND;
pub(super) fn rgba(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (c >> 16 & 255) as f32 / 255.,
        g: (c >> 8 & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: 1.,
    }
}
pub(super) fn fr(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x as f32,
        top: r.y as f32,
        right: r.r() as f32,
        bottom: r.b() as f32,
    }
}
fn dims(s: Size) -> D2D_SIZE_U {
    D2D_SIZE_U {
        width: s.w,
        height: s.h,
    }
}
fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_IGNORE,
    }
}

pub struct Gpu {
    pub(super) target: ID2D1HwndRenderTarget,
    pub(super) brush: ID2D1SolidColorBrush,
    text: IDWriteFactory,
    fonts: BTreeMap<(i32, bool, bool), IDWriteTextFormat>,
    images: BTreeMap<u64, (ID2D1Bitmap, u64)>,
    epoch: u64,
    size: Size,
    pub failed: bool,
}
impl Gpu {
    pub fn new(hwnd: HWND, size: Size) -> WinResult<Self> {
        unsafe {
            let factory = crate::on_demand::drawing_factory()?;
            let target = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                    pixelFormat: pixel_format(),
                    dpiX: 96.,
                    dpiY: 96.,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: WinHwnd(hwnd),
                    pixelSize: dims(size),
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                },
            )?;
            let brush = target.CreateSolidColorBrush(&rgba(0), None)?;
            let text = crate::on_demand::text_factory()?;
            Ok(Self {
                target,
                brush,
                text,
                fonts: BTreeMap::new(),
                images: BTreeMap::new(),
                epoch: 0,
                size,
                failed: false,
            })
        }
    }
    pub fn begin(&mut self, size: Size) -> WinResult<()> {
        unsafe {
            if size != self.size {
                self.target.Resize(&dims(size))?;
                self.size = size;
            }
            self.epoch += 1;
            self.target.BeginDraw();
            Ok(())
        }
    }
    pub fn finish(&mut self) -> bool {
        unsafe {
            let ok = self.target.EndDraw(None, None).is_ok();
            self.images.retain(|_, (_, stamp)| *stamp == self.epoch);
            ok && !self.failed
        }
    }
    pub(super) fn blit(&mut self, rect: Rect, b: &Bitmap, nearest: bool) -> WinResult<()> {
        unsafe {
            let (bmp, stamp) = match self.images.entry(b.id) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let limit = self.target.GetMaximumBitmapSize();
                    if b.size.w > limit || b.size.h > limit {
                        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                            0x80070057u32 as i32,
                        )));
                    }
                    let props = D2D1_BITMAP_PROPERTIES {
                        dpiX: 96.,
                        dpiY: 96.,
                        pixelFormat: pixel_format(),
                    };
                    let texture = if b.packed() {
                        // D2D requires 32-bit pixels. Upload in strips instead of
                        // creating a second, full-size CPU surface.
                        let texture = self.target.CreateBitmap(dims(b.size), None, 0, &props)?;
                        let rows = 32u32.min(b.size.h);
                        let mut band = vec![[0u8; 4]; (b.size.w * rows) as usize];
                        for y in (0..b.size.h).step_by(rows as usize) {
                            let count = rows.min(b.size.h - y);
                            for (line, dst) in band
                                .chunks_exact_mut(b.size.w as usize)
                                .take(count as usize)
                                .enumerate()
                            {
                                b.expand_row(y as usize + line, dst);
                            }
                            let region = D2D_RECT_U {
                                left: 0,
                                top: y,
                                right: b.size.w,
                                bottom: y + count,
                            };
                            texture.CopyFromMemory(
                                Some(&region),
                                band.as_ptr().cast(),
                                b.size.w * 4,
                            )?;
                        }
                        texture
                    } else {
                        self.target.CreateBitmap(
                            dims(b.size),
                            Some(b.pixels.as_ptr().cast()),
                            b.size.w * 4,
                            &props,
                        )?
                    };
                    e.insert((texture, self.epoch))
                }
            };
            *stamp = self.epoch;
            let filter = if nearest {
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
            } else {
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
            };
            self.target
                .DrawBitmap(&*bmp, Some(&fr(rect)), 1., filter, None);
            Ok(())
        }
    }
    pub(super) fn words(
        &mut self,
        r: Rect,
        s: &[u16],
        color: Color,
        height: i32,
        bold: bool,
        center: bool,
    ) -> WinResult<()> {
        unsafe {
            let font = match self.fonts.entry((height, bold, center)) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let weight = if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    };
                    let font = self.text.CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        height as f32,
                        w!("zh-cn"),
                    )?;
                    font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    if center {
                        font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
                    }
                    e.insert(font)
                }
            };
            self.brush.SetColor(&rgba(color));
            self.target.DrawText(
                s,
                &*font,
                &fr(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            Ok(())
        }
    }
}
