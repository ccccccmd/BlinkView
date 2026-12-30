//! Only the worker that created a WIC factory may use it. JPEG does not need COM.
use crate::geometry::{Orient, Size};
use crate::header::{Codec, inspect};
use crate::jpeg;
use crate::pixels::{Bitmap, Failure, Frame, Goal, Result};
use std::fs::File;
use std::io::Seek;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::{
    Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::*},
    core::{Interface, PCWSTR},
};

pub fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}
impl From<windows::core::Error> for Failure {
    fn from(_: windows::core::Error) -> Self {
        Failure::Invalid
    }
}
#[derive(Default)]
pub struct Decoder {
    factory: Option<IWICImagingFactory>,
    com: bool,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.factory.take();
        if self.com {
            unsafe { CoUninitialize() }
        }
    }
}
impl Decoder {
    fn wic(&mut self) -> Result<&IWICImagingFactory> {
        if !self.com {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            }
            self.com = true;
        }
        if self.factory.is_none() {
            self.factory = Some(unsafe {
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?
            });
        }
        self.factory.as_ref().ok_or(Failure::Unsupported)
    }
    pub fn decode(
        &mut self,
        path: &Path,
        goal: Goal,
        turns: u8,
        cancelled: &dyn Fn() -> bool,
        publish: &dyn Fn(Frame),
    ) -> Result<Frame> {
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        let mut file = File::open(path).map_err(|_| Failure::Io)?;
        let meta = inspect(&mut file).map_err(|_| Failure::Invalid)?;
        let orientation = Orient::new(meta.exif, turns);
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        if matches!(meta.codec, Codec::WebP) {
            file.rewind().map_err(|_| Failure::Io)?;
            return crate::webp::decode(file, meta.bytes, orientation, goal, cancelled);
        }
        drop(file);
        let path = wide(path);
        let mut embedded_only = false;
        if let Codec::Jpeg {
            dimensions,
            progressive,
            components,
        } = meta.codec
            && (components == 1 || components == 3)
        {
            match jpeg::decode(
                jpeg::Source {
                    path: &path,
                    src: dimensions,
                    progressive,
                    orientation,
                    bytes: meta.bytes,
                },
                goal,
                cancelled,
                publish,
            ) {
                Err(Failure::Unsupported) => {}
                // A large progressive JPEG can require tens of MiB of coefficients.
                // Only use the embedded thumbnail in this case, never a full WIC decode.
                Err(Failure::TooBig) if goal.is_thumb() => embedded_only = true,
                res => return res,
            }
        }
        unsafe {
            let factory = self.wic()?;
            let input = factory.CreateDecoderFromFilename(
                PCWSTR(path.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = input.GetFrame(0)?;
            let mut source: IWICBitmapSource = if embedded_only {
                frame.GetThumbnail().map_err(|_| Failure::TooBig)?
            } else {
                frame.cast()?
            };
            let mut size = Size::default();
            source.GetSize(&mut size.w, &mut size.h)?;
            if embedded_only && size.pixels() > 1_048_576 {
                return Err(Failure::TooBig);
            }
            let src = orientation.size(size);
            let (area, dest) = goal.desired(src)?;
            let bounds = orientation.inverse().area(area, src);
            let dst = orientation.size(dest);
            if goal.is_thumb() && size.pixels() > 45_000_000 {
                return Err(Failure::TooBig);
            }
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            let crop = WICRect {
                X: bounds.x as i32,
                Y: bounds.y as i32,
                Width: bounds.w as i32,
                Height: bounds.h as i32,
            };
            let cropped = bounds != size.bounds();
            let scale = bounds.size() != dst;
            if scale {
                if cropped {
                    let clipped = factory.CreateBitmapClipper()?;
                    clipped.Initialize(&source, &crop)?;
                    source = clipped.cast()?;
                }
                let scaler = factory.CreateBitmapScaler()?;
                let interp = if goal.is_thumb() {
                    WICBitmapInterpolationModeLinear
                } else {
                    WICBitmapInterpolationModeFant
                };
                scaler.Initialize(&source, dst.w, dst.h, interp)?;
                source = scaler.cast()?;
            }
            let format = if goal.is_copy() {
                GUID_WICPixelFormat32bppBGRA
            } else {
                GUID_WICPixelFormat32bppPBGRA
            };
            if source.GetPixelFormat()? != format {
                let converter = factory.CreateFormatConverter()?;
                converter.Initialize(
                    &source,
                    &format,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )?;
                source = converter.cast()?;
            }
            let mut bmp = Bitmap::blank(dst)?;
            let rect = if cropped && !scale {
                &crop
            } else {
                std::ptr::null()
            };
            source.CopyPixels(rect, dst.w * 4, &mut bmp.pixels)?;
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            if !goal.is_copy() {
                bmp.background(bounds)
            }
            Ok(Frame {
                bitmap: bmp.orient(orientation)?,
                src,
                area,
                bytes: meta.bytes,
                partial: false,
            })
        }
    }
}
