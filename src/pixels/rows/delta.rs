//! Lossless, independently readable rows for an opaque scaled JPEG.
//! Blocks of eight pixels store horizontal differences of G, B-G and R-G.
//! One tag per block at the start of the row lets the next layout load
//! independently of the previous block. Each plane takes 0..8 bytes.
//! No encoded bytes originate outside this module.
use core::arch::x86_64::*;

pub(super) fn available() -> bool {
    is_x86_feature_detected!("ssse3") && is_x86_feature_detected!("bmi2")
}

// Each byte selects three plane widths. Round color widths up to
// one of five lossless sizes so 5 * 9 * 5 combinations fit in one byte.
pub(super) const BLOCK_BYTES: usize = 25;
const COLOR: [usize; 5] = [0, 2, 3, 4, 8];

fn color_index(value: u64) -> usize {
    match width(value) {
        0 => 0,
        1 | 2 => 1,
        3 => 2,
        4 => 3,
        _ => 4,
    }
}

#[derive(Clone, Copy)]
struct Layout {
    b: u64,
    g: u64,
    r: u64,
    bytes: u8,
    green_at: u8,
    red_at: u8,
}
static LAYOUT: [Layout; 256] = {
    let mut result = [Layout {
        b: 0,
        g: 0,
        r: 0,
        bytes: 0,
        green_at: 0,
        red_at: 0,
    }; 256];
    let mut i = 0;
    while i < 225 {
        let b = COLOR[i % 5] as u8;
        let g = (i / 25) as u8;
        let r = COLOR[(i / 5) % 5] as u8;
        result[i] = Layout {
            b: mask(b as usize),
            g: mask(g as usize),
            r: mask(r as usize),
            bytes: b + g + r,
            green_at: b,
            red_at: b + g,
        };
        i += 1;
    }
    result
};
// Replicate each green channel into the blue and red positions.
#[target_feature(enable = "ssse3")]
fn green(p: __m128i) -> __m128i {
    _mm_shuffle_epi8(
        p,
        _mm_setr_epi8(1, -1, 1, -1, 5, -1, 5, -1, 9, -1, 9, -1, 13, -1, 13, -1),
    )
}
const ONES: u64 = 0x0101010101010101;
const fn mask(bits: usize) -> u64 {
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
    let (tags, dst) = dst.split_at_mut_checked(blocks.len())?;
    let mut n = 0;
    let mut prev = _mm_setzero_si128();
    for (tag, block) in tags.iter_mut().zip(blocks) {
        let buf = dst.get_mut(n..n + BLOCK_BYTES - 1)?;
        // SAFETY: two groups of four pixels, each exactly one SSE register.
        let a = unsafe { _mm_loadu_si128(block.as_ptr().cast()) };
        let b = unsafe { _mm_loadu_si128(block.as_ptr().add(4).cast()) };
        let a = _mm_sub_epi8(a, green(a));
        let b = _mm_sub_epi8(b, green(b));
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
        let ib = color_index(b);
        let ir = color_index(r);
        *tag = (ib + 5 * ir + 25 * ng) as u8;
        let (nb, nr) = (COLOR[ib], COLOR[ir]);
        // Writes overlap only in unused high bytes of the preceding word.
        for (start, x, bits) in [(0, b, nb), (nb, g, ng), (nb + ng, r, nr)] {
            buf[start..start + 8].copy_from_slice(&_pext_u64(x, mask(bits)).to_le_bytes());
        }
        n += nb + ng + nr;
    }
    let bytes = tail.as_flattened();
    dst.get_mut(n..n + bytes.len())?.copy_from_slice(bytes);
    Some(tags.len() + n + bytes.len())
}

#[target_feature(enable = "ssse3,bmi2")]
pub(super) unsafe fn decode(src: &[u8], dst: &mut [[u8; 4]]) {
    let (blocks, tail) = dst.as_chunks_mut::<8>();
    let (tags, src) = src.split_at(blocks.len());
    let mut n = 0;
    let mut prev = _mm_setzero_si128();
    for (block, &tag) in blocks.iter_mut().zip(tags) {
        let layout = &LAYOUT[tag as usize];
        let extract = |i: usize, bits| {
            let v = u64::from_le_bytes(src[i..i + 8].try_into().unwrap());
            _mm_cvtsi64_si128(_pdep_u64(v, bits) as i64)
        };
        let b = extract(n, layout.b);
        let g = extract(n + layout.green_at as usize, layout.g);
        let r = extract(n + layout.red_at as usize, layout.r);
        n += layout.bytes as usize;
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
            let color = _mm_add_epi8(pixels, green(pixels));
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
