//! Raster masks for the bundled vector artwork, tinted at the current DPI.
use super::Color;
use crate::{geometry::Size, pixels::Bitmap};
use std::collections::BTreeMap;
#[cfg(target_arch = "x86_64")]
mod atlas;
#[derive(Clone, Copy)]
#[repr(usize)]
#[expect(dead_code, reason = "indices follow assets/symbols.json")]
pub enum Icon {
    Open,
    Info,
    Keys,
    Min,
    Max,
    Restore,
    Close,
    Full,
    Unfull,
    More,
    Next,
    Prev,
    Down,
    Rotate,
    Minus,
    Plus,
    Fit,
    Width,
    Copy,
    Film,
    One,
    Image,
    Broken,
    Check,
    Folder,
    Book,
    Panel,
    Brand,
}
const SYMBOLS: &[u8; 62208] = include_bytes!("../../assets/symbols.bin");
const BRAND: &[u8; 16384] = include_bytes!("../../assets/logo.rgba");
#[derive(Default)]
pub struct Symbols {
    saved: BTreeMap<(usize, i32, Color, Color), Bitmap>,
}
impl Symbols {
    pub(super) fn mask(&mut self, icon: Icon, n: i32, fg: Color, bg: Color) -> &Bitmap {
        if self.saved.len() >= 160 {
            self.saved.clear()
        }
        self.saved
            .entry((icon as usize, n, fg, bg))
            .or_insert_with(|| {
                let size = n.clamp(1, 256) as usize;
                let logo = matches!(icon, Icon::Brand);
                let mask = mask_data(icon);
                let source = if logo { 64 } else { 48 };
                let mut pixels = vec![0u8; size * size * 4];
                let steps = if size < 32 { 3 } else { 2 };
                for y in 0..size {
                    for x in 0..size {
                        let mut rgb = [0u32; 3];
                        for j in 0..steps {
                            let yy = ((2 * (y * steps + j) + 1) * source) / (size * 2 * steps);
                            for i in 0..steps {
                                let xx = ((2 * (x * steps + i) + 1) * source) / (size * 2 * steps);
                                let index = yy * source + xx;
                                let (a, tint) = if logo {
                                    let p = &BRAND[index * 4..index * 4 + 4];
                                    (
                                        p[3] as u32,
                                        (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32,
                                    )
                                } else {
                                    (alpha(&mask, index) as u32, fg)
                                };
                                for (c, value) in rgb.iter_mut().enumerate() {
                                    *value += ((tint >> (8 * c)) & 255) * a
                                        + ((bg >> (8 * c)) & 255) * (255 - a);
                                }
                            }
                        }
                        let index = (y * size + x) * 4;
                        for c in 0..3 {
                            pixels[index + c] = (rgb[c] / (steps as u32 * steps as u32 * 255)) as u8
                        }
                        pixels[index + 3] = 255;
                    }
                }
                Bitmap::from_raw(Size::new(size as u32, size as u32), pixels)
            })
    }
}

// ARM64 reads the original table in place. Only x64 expands a mask.
// Keep bounds errors at the sampling call site on both targets.
#[cfg(target_arch = "aarch64")]
fn mask_data(icon: Icon) -> usize {
    icon as usize * 48 * 48
}

#[cfg(target_arch = "aarch64")]
#[track_caller]
fn alpha(offset: &usize, index: usize) -> u8 {
    SYMBOLS[*offset + index]
}

#[cfg(target_arch = "x86_64")]
fn mask_data(icon: Icon) -> [u8; 48 * 48] {
    atlas::unpack(icon as usize)
}

#[cfg(target_arch = "x86_64")]
#[track_caller]
fn alpha(mask: &[u8; 48 * 48], index: usize) -> u8 {
    mask[index]
}
