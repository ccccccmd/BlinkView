//! Bounded metadata probes. Opening the first file does not enumerate its directory.
use crate::geometry::Size;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};

#[derive(Clone, Copy, Debug)]
pub enum Codec {
    Jpeg {
        dimensions: Size,
        progressive: bool,
        components: u8,
    },
    WebP,
    Png,
    Wic,
}
pub struct Header {
    pub codec: Codec,
    pub exif: u16,
    pub bytes: u64,
}

const PROBE_BYTES: usize = 8192;

// Avoid opening small PNG files twice. A WIC stream borrows the bytes
// only until the worker has copied the requested pixels.
pub fn inspect(src: &mut File) -> io::Result<(Header, Vec<u8>)> {
    let bytes = src.metadata()?.len();
    if !(8..=1024 * 1024 * 1024).contains(&bytes) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if bytes <= PROBE_BYTES as u64 {
        let mut data = vec![0; bytes as usize];
        src.read_exact(&mut data)?;
        return Ok((probe(io::Cursor::new(&data), bytes)?, data));
    }
    let mut reader = BufReader::with_capacity(PROBE_BYTES, src);
    let small_png = bytes <= 128 * 1024
        && std::io::BufRead::fill_buf(&mut reader)?.starts_with(b"\x89PNG\r\n\x1a\n");
    if small_png {
        let mut data = vec![0; bytes as usize];
        reader.read_exact(&mut data)?;
        let header = probe(io::Cursor::new(&data), bytes)?;
        return Ok((header, data));
    }
    Ok((probe(reader, bytes)?, Vec::new()))
}

fn probe(mut input: impl Read + Seek, bytes: u64) -> io::Result<Header> {
    let mut head = [0u8; 12];
    input.read_exact(&mut head)?;
    let mut meta = Header {
        codec: Codec::Wic,
        exif: 1,
        bytes,
    };
    if head[..2] == [255, 216] {
        input.seek_relative(-10)?;
        jpeg(&mut input, &mut meta)?;
    } else if &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        meta.codec = Codec::WebP;
        if let Some(o) = chunk_orientation(&mut input, bytes, false) {
            meta.exif = o
        }
    } else if head[..8] == [137, 80, 78, 71, 13, 10, 26, 10] {
        meta.codec = Codec::Png;
        input.seek_relative(-4)?;
        if let Some(o) = chunk_orientation(&mut input, bytes, true) {
            meta.exif = o
        }
    }
    Ok(meta)
}
fn chunk_orientation(buf: &mut (impl Read + Seek), bytes: u64, png: bool) -> Option<u16> {
    // A simple WebP or a PNG with IDAT needs no extra full data scan.
    for _ in 0..96 {
        let mut b = [0u8; 8];
        buf.read_exact(&mut b).ok()?;
        let (key, len) = if png {
            (&b[4..], u32::from_be_bytes(b[0..4].try_into().ok()?))
        } else {
            (&b[..4], u32::from_le_bytes(b[4..].try_into().ok()?))
        };
        if key == b"IDAT" || key == b"IEND" {
            return None;
        }
        if key == b"EXIF" || key == b"eXIf" {
            if len > 65536 {
                return None;
            }
            let mut v = vec![0; len as usize];
            buf.read_exact(&mut v).ok()?;
            return orientation(&v);
        }
        let skip = if png { 4 } else { (len & 1) as i64 };
        if !png && key == b"VP8X" && len > 0 {
            let mut flags = [0u8];
            buf.read_exact(&mut flags).ok()?;
            if flags[0] & 8 == 0 {
                return None;
            }
            buf.seek(SeekFrom::Current(-1)).ok()?;
        }
        if buf.seek(SeekFrom::Current(len as i64 + skip)).ok()? >= bytes {
            return None;
        }
    }
    None
}
fn jpeg(buf: &mut (impl Read + Seek), out: &mut Header) -> io::Result<()> {
    fn read_u8(b: &mut impl Read) -> io::Result<u8> {
        let mut v = [0];
        b.read_exact(&mut v)?;
        Ok(v[0])
    }
    for _ in 0..256 {
        if read_u8(buf)? != 0xff {
            break;
        }
        let mut marker = read_u8(buf)?;
        let mut pad = 0;
        while marker == 0xff {
            pad += 1;
            if pad > 128 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            marker = read_u8(buf)?;
        }
        match marker {
            0xd9 | 0xda => break,
            0x01 | 0xd0..=0xd8 => continue,
            _ => (),
        }
        let mut l = [0; 2];
        buf.read_exact(&mut l)?;
        let n = u16::from_be_bytes(l)
            .checked_sub(2)
            .ok_or(io::ErrorKind::InvalidData)? as usize;
        match marker {
            0xe1 if n >= 8 => {
                let mut app = vec![0; n];
                buf.read_exact(&mut app)?;
                if app.starts_with(b"Exif\0\0") {
                    out.exif = orientation(&app).unwrap_or(1);
                }
            }
            0xc0..=0xc2 if n >= 6 => {
                let mut v = [0; 6];
                buf.read_exact(&mut v)?;
                let dimensions = Size::new(
                    u16::from_be_bytes([v[3], v[4]]) as u32,
                    u16::from_be_bytes([v[1], v[2]]) as u32,
                );
                if dimensions.pixels() == 0 || v[0] != 8 || !(1..=4).contains(&v[5]) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                out.codec = Codec::Jpeg {
                    dimensions,
                    progressive: marker == 0xc2,
                    components: v[5],
                };
                break;
            }
            _ => {
                buf.seek_relative(n as i64)?;
            }
        }
    }
    Ok(())
}
fn orientation(data: &[u8]) -> Option<u16> {
    let bytes = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
    let le = match bytes.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let get = |i: usize| -> Option<u16> {
        let pair = bytes.get(i..i + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    };
    if get(2)? != 42 {
        return None;
    }
    let raw: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
    let off = if le {
        u32::from_le_bytes(raw)
    } else {
        u32::from_be_bytes(raw)
    } as usize;
    for i in 0..usize::from(get(off)?).min(1024) {
        let p = off + 2 + 12 * i;
        if get(p)? == 0x112 && get(p + 2)? == 3 {
            let v = get(p + 8)?;
            return (1..=8).contains(&v).then_some(v);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_exif_endians() {
        let block = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        assert_eq!(orientation(block), Some(6));
        for i in 0..block.len() {
            let _ = orientation(&block[..i]);
        }
        assert_eq!(
            orientation(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x08\0\0"),
            Some(8)
        );
        assert!(orientation(b"II*\0\xff\xff\xff\xff").is_none())
    }
    #[test]
    fn png_detection_uses_signature_and_honors_orientation() {
        let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x1aeXIf".to_vec();
        data.extend_from_slice(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x08\0\0\0\0\0\0");
        data.extend_from_slice(b"\0\0\0\0");
        let h = probe(io::Cursor::new(&data), data.len() as u64).unwrap();
        assert!(matches!(h.codec, Codec::Png));
        assert_eq!(h.exif, 8);
        data[0] = 0;
        let h = probe(io::Cursor::new(&data), data.len() as u64).unwrap();
        assert!(matches!(h.codec, Codec::Wic));
    }
    #[test]
    fn jpg_marker_bounds() {
        let mut x = Header {
            codec: Codec::Wic,
            bytes: 0,
            exif: 1,
        };
        let mut data = io::Cursor::new([255, 0xc2, 0, 8, 8, 0, 33, 1, 1, 3]);
        jpeg(&mut data, &mut x).unwrap();
        assert!(matches!(
            x.codec,
            Codec::Jpeg {
                dimensions: Size { w: 257, h: 33 },
                progressive: true,
                components: 3
            }
        ));
        let mut data = io::Cursor::new([255, 0xe1, 0, 1]);
        assert!(jpeg(&mut data, &mut x).is_err())
    }
}
