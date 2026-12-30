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
    Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*},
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
    // Fields drop in declaration order, so release the factory before COM.
    apartment: Option<crate::on_demand::Apartment>,
}
impl Decoder {
    fn wic(&mut self) -> Result<(&IWICImagingFactory, &crate::on_demand::Apartment)> {
        if self.factory.is_none() {
            let apt = crate::on_demand::Apartment::enter()?;
            self.factory = Some(apt.create(&CLSID_WICImagingFactory)?);
            self.apartment = Some(apt);
        }
        self.factory
            .as_ref()
            .zip(self.apartment.as_ref())
            .ok_or(Failure::Unsupported)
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
        let (meta, compact) = inspect(&mut file).map_err(|_| Failure::Invalid)?;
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
            let (factory, apartment) = self.wic()?;
            let filename = PCWSTR(path.as_ptr());
            let discover = || {
                factory.CreateDecoderFromFilename(
                    filename,
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
            };
            let input = if matches!(meta.codec, Codec::Png) {
                // Skip codec discovery for a known PNG. The memory stream and all
                // dependent COM objects are dropped before the local byte buffer.
                let png = || -> windows::core::Result<IWICBitmapDecoder> {
                    let stream = factory.CreateStream()?;
                    if compact.is_empty() {
                        stream.InitializeFromFilename(filename, GENERIC_READ.0)?;
                    } else {
                        stream.InitializeFromMemory(&compact)?;
                    }
                    let decoder: IWICBitmapDecoder = apartment.create(&CLSID_WICPngDecoder2)?;
                    decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
                    Ok(decoder)
                };
                png().or_else(|_| discover())?
            } else {
                discover()?
            };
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
                // Thumbnails are now decoded close to display size. Area
                // filtering preserves thin lines without a larger intermediate.
                scaler.Initialize(&source, dst.w, dst.h, WICBitmapInterpolationModeFant)?;
                source = scaler.cast()?;
            }
            let format = if goal.is_copy() {
                GUID_WICPixelFormat32bppBGRA
            } else {
                GUID_WICPixelFormat32bppPBGRA
            };
            let input_format = source.GetPixelFormat()?;
            // These WIC formats have no alpha channel. Conversion to PBGRA
            // already supplies opaque alpha, so no checkerboard scan is needed.
            let opaque = input_format == GUID_WICPixelFormat24bppBGR
                || input_format == GUID_WICPixelFormat24bppRGB
                || input_format == GUID_WICPixelFormat32bppBGR
                || input_format == GUID_WICPixelFormat8bppGray;
            // Native-size opaque photos also benefit when browsing. Keep
            // unscaled detail and copy buffers in their native BGRA layout.
            let packed = input_format == GUID_WICPixelFormat24bppBGR
                && dst.w >= 256
                && match goal {
                    Goal::Open(_) | Goal::Fit(_) | Goal::Warm(_) => true,
                    Goal::Tile(_, _) | Goal::FirstPage(_, _, _) => scale,
                    Goal::Copy | Goal::Thumb(_) => false,
                };
            let format = if packed { input_format } else { format };
            if input_format != format {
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
            // Keep the scaler's original ratio. Copy just a prefix of its
            // output, so changing overscan does not shift any visible row.
            let mut area = area;
            let mut output = dst;
            let first_page;
            let rect = if let Goal::FirstPage(_, k, rows) = goal
                && matches!(meta.codec, Codec::Png)
                && orientation == Orient::default()
                && area.x == 0
                && area.y == 0
                && rows > 0
                && rows < area.h
                && dst == area.size().scaled(k.clamp(0.001, 1.0))
            {
                area.h = rows;
                output.h = area.size().scaled(k.clamp(0.001, 1.0)).h;
                first_page = WICRect {
                    X: 0,
                    Y: 0,
                    Width: output.w as i32,
                    Height: output.h as i32,
                };
                &first_page
            } else if cropped && !scale {
                &crop
            } else {
                std::ptr::null()
            };
            let mut bmp = if packed {
                Bitmap::bgr(output)?
            } else {
                Bitmap::blank(output)?
            };
            source.CopyPixels(rect, bmp.stride() as u32, &mut bmp.pixels)?;
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            if !goal.is_copy() && !opaque {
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
