//! Lossless, compile-time storage for the mostly empty 48 × 48 icon masks.
//! Only a cache miss expands a mask. The temporary pixels stay on the stack.
use super::{Icon, SYMBOLS};

const PIXELS: usize = 48 * 48;
const COUNT: usize = Icon::Brand as usize;
const INK: usize = {
    let (mut i, mut n) = (0, 0);
    while i < SYMBOLS.len() {
        n += (SYMBOLS[i] != 0) as usize;
        i += 1;
    }
    n
};

struct Atlas {
    starts: [u16; COUNT],
    bits: [[u64; PIXELS / 64]; COUNT],
    alpha: [u8; INK],
}

static ATLAS: Atlas = {
    assert!(INK <= u16::MAX as usize && SYMBOLS.len() == COUNT * PIXELS);
    let mut atlas = Atlas {
        starts: [0; COUNT],
        bits: [[0; PIXELS / 64]; COUNT],
        alpha: [0; INK],
    };
    let (mut icon, mut n) = (0, 0);
    while icon < COUNT {
        atlas.starts[icon] = n as u16;
        let mut i = 0;
        while i < PIXELS {
            let a = SYMBOLS[icon * PIXELS + i];
            if a != 0 {
                atlas.bits[icon][i / 64] |= 1 << (i % 64);
                atlas.alpha[n] = a;
                n += 1;
            }
            i += 1;
        }
        icon += 1;
    }
    atlas
};

pub(super) fn unpack(index: usize) -> [u8; PIXELS] {
    let mut mask = [0; PIXELS];
    if index == COUNT {
        return mask; // The brand uses its own RGBA pixels.
    }
    let mut n = ATLAS.starts[index] as usize;
    for (dst, &block) in mask
        .as_chunks_mut::<64>()
        .0
        .iter_mut()
        .zip(&ATLAS.bits[index])
    {
        let mut bits = block;
        while bits != 0 {
            dst[bits.trailing_zeros() as usize] = ATLAS.alpha[n];
            bits &= bits - 1;
            n += 1;
        }
    }
    mask
}

#[test]
fn every_alpha_byte_matches_the_source() {
    for (i, original) in SYMBOLS.as_chunks::<PIXELS>().0.iter().enumerate() {
        assert!(&unpack(i) == original, "mask {i}");
    }
    assert!(unpack(Icon::Brand as usize) == [0; PIXELS]);
}
