//! Lossless, independently readable rows for an opaque scaled JPEG.
//! Blocks of eight pixels store horizontal differences of G, B-G and R-G.
//! Each plane takes 0..8 bytes. When both color differences are constant,
//! a single tag stores just the green width. Other blocks use two bytes.
//! No encoded bytes originate outside this module.
use core::arch::x86_64::*;

pub(super) fn available() -> bool {
    is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")
}

const GREEN_ONLY: u8 = 0xf0;
const ONES: u64 = 0x0101010101010101;
fn mask(bits: usize) -> u64 {
    ((1u64 << bits) - 1) * ONES
}

fn width(x: u64) -> usize {
    let x = x | (x >> 32);
    let x = x | (x >> 16);
    let byte = (x | (x >> 8)) as u8;
    (8 - byte.leading_zeros()) as usize
}

// A tail shorter than one block is a verbatim BGRA suffix. Eight padding
// bytes at the end of each allocation allow full-word loads on short planes.
#[target_feature(enable = "ssse3,bmi2")]
pub(super) unsafe fn encode(src: &[[u8; 4]], dst: &mut [u8]) -> Option<usize> {
    let (blocks, tail) = src.as_chunks::<8>();
    let mut n = 0;
    let mut prev = _mm_setzero_si128();
    for block in blocks {
        let buf = dst.get_mut(n..n + 26)?;
        // SAFETY: two groups of four pixels, each exactly one SSE register.
        let a = unsafe { _mm_loadu_si128(block.as_ptr().cast()) };
        let b = unsafe { _mm_loadu_si128(block.as_ptr().add(4).cast()) };
        let planar = |p| {
            let g = _mm_and_si128(_mm_srli_epi32::<8>(p), _mm_set1_epi32(0xff));
            _mm_sub_epi8(p, _mm_or_si128(g, _mm_slli_epi32::<16>(g)))
        };
        let a = planar(a);
        let b = planar(b);
        let zig = |x| {
            let sign = _mm_cmpgt_epi8(_mm_setzero_si128(), x);
            _mm_xor_si128(_mm_add_epi8(x, x), sign)
        };
        let lo = zig(_mm_sub_epi8(a, _mm_alignr_epi8::<12>(a, prev)));
        let hi = zig(_mm_sub_epi8(b, _mm_alignr_epi8::<12>(b, a)));
        prev = b;
        let collect = _mm_setr_epi8(0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, -1, -1, -1, -1);
        let lo = _mm_shuffle_epi8(lo, collect);
        let hi = _mm_shuffle_epi8(hi, collect);
        let bg = _mm_unpacklo_epi32(lo, hi);
        let red = _mm_unpackhi_epi32(lo, hi);
        let b = _mm_cvtsi128_si64(bg) as u64;
        let g = _mm_cvtsi128_si64(_mm_srli_si128::<8>(bg)) as u64;
        let r = _mm_cvtsi128_si64(red) as u64;
        let ng = width(g);
        if b | r == 0 {
            buf[0] = GREEN_ONLY | ng as u8;
            buf[1..9].copy_from_slice(&_pext_u64(g, mask(ng)).to_le_bytes());
            n += 1 + ng;
            continue;
        }
        let (nb, nr) = (width(b), width(r));
        buf[0] = (nb | (ng << 4)) as u8;
        buf[1] = nr as u8;
        // Writes overlap only in unused high bytes of the preceding word.
        for (start, x, bits) in [(2, b, nb), (2 + nb, g, ng), (2 + nb + ng, r, nr)] {
            buf[start..start + 8].copy_from_slice(&_pext_u64(x, mask(bits)).to_le_bytes());
        }
        n += 2 + nb + ng + nr;
    }
    let bytes = tail.as_flattened();
    dst.get_mut(n..n + bytes.len())?.copy_from_slice(bytes);
    Some(n + bytes.len())
}

#[target_feature(enable = "ssse3,bmi2")]
pub(super) unsafe fn decode(src: &[u8], dst: &mut [[u8; 4]]) {
    let (blocks, tail) = dst.as_chunks_mut::<8>();
    let mut n = 0;
    let mut prev = _mm_setzero_si128();
    for block in blocks {
        let tag = src[n];
        let extract = |i: usize, bits| {
            let v = u64::from_le_bytes(src[i..i + 8].try_into().unwrap());
            _mm_cvtsi64_si128(_pdep_u64(v, mask(bits)) as i64)
        };
        let (b, g, r) = if tag >= GREEN_ONLY {
            let ng = (tag - GREEN_ONLY) as usize;
            let g = extract(n + 1, ng);
            n += 1 + ng;
            (_mm_setzero_si128(), g, _mm_setzero_si128())
        } else {
            let nb = (tag & 15) as usize;
            let ng = (tag >> 4) as usize;
            let nr = src[n + 1] as usize;
            let b = extract(n + 2, nb);
            let g = extract(n + 2 + nb, ng);
            let r = extract(n + 2 + nb + ng, nr);
            n += 2 + nb + ng + nr;
            (b, g, r)
        };
        let bg = _mm_unpacklo_epi8(b, g);
        let ra = _mm_unpacklo_epi8(r, _mm_setzero_si128());
        let mut prefix = |v| {
            let half = _mm_and_si128(_mm_srli_epi16::<1>(v), _mm_set1_epi8(127));
            let sign = _mm_sub_epi8(_mm_setzero_si128(), _mm_and_si128(v, _mm_set1_epi8(1)));
            let d = _mm_xor_si128(half, sign);
            let d = _mm_add_epi8(d, _mm_slli_si128::<4>(d));
            let d = _mm_add_epi8(d, _mm_slli_si128::<8>(d));
            let pixels = _mm_add_epi8(d, prev);
            prev = _mm_shuffle_epi32::<255>(pixels);
            let green = _mm_and_si128(_mm_srli_epi32::<8>(pixels), _mm_set1_epi32(255));
            let color = _mm_add_epi8(pixels, _mm_or_si128(green, _mm_slli_epi32::<16>(green)));
            _mm_or_si128(color, _mm_set1_epi32(-16777216))
        };
        let a = prefix(_mm_unpacklo_epi16(bg, ra));
        let b = prefix(_mm_unpackhi_epi16(bg, ra));
        // SAFETY: block has exactly eight consecutive BGRA pixels.
        unsafe {
            _mm_storeu_si128(block.as_mut_ptr().cast(), a);
            _mm_storeu_si128(block.as_mut_ptr().add(4).cast(), b);
        }
    }
    let bytes = tail.as_flattened_mut();
    bytes.copy_from_slice(&src[n..n + bytes.len()]);
}
