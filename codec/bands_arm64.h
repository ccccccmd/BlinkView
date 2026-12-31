#if defined(_MSC_VER) && !defined(__clang__)
#include <arm64_neon.h>
#else
#include <arm_neon.h>
#endif

/* One tag per block describes four groups of 16 signed coefficients.
 * Empty, 4-bit, 8-bit and full-width groups cost 0, 8, 16 and 32 bytes.
 * An incompressible band is stored verbatim, without any tag overhead. */
static size_t pack_band(const JBLOCK *blocks, size_t count, uint8_t *dst) {
    size_t limit=count*sizeof(JBLOCK), n=0;
    for (size_t i=0; i<count; ++i) {
        if (n==limit) return limit;
        size_t tag=n++;
        unsigned modes=0;
        for (unsigned j=0; j<4; ++j) {
            const JCOEF *v=blocks[i]+16*j;
            int16x8_t a=vld1q_s16(v), b=vld1q_s16(v+8);
            /* Unsigned magnitude also covers INT16_MIN. */
            uint16x8_t hi=vmaxq_u16(vreinterpretq_u16_s16(vabsq_s16(a)),
                                     vreinterpretq_u16_s16(vabsq_s16(b)));
            unsigned peak=vmaxvq_u16(hi);
            if (!peak) continue;
            unsigned mode=peak<8 ? 1 : peak<128 ? 2 : 3;
            size_t len=(size_t)4<<mode;
            if (n+len>=limit) return limit;
            modes|=mode<<(2*j);
            if (mode==1) {
                uint8x8_t lo=vand_u8(vreinterpret_u8_s8(vmovn_s16(a)),vdup_n_u8(15));
                uint8x8_t top=vshl_n_u8(vreinterpret_u8_s8(vmovn_s16(b)),4);
                vst1_u8(dst+n,vorr_u8(lo,top));
            } else if (mode==2) {
                vst1q_s8((int8_t *)(dst+n),vcombine_s8(vmovn_s16(a),vmovn_s16(b)));
            } else {
                memcpy(dst+n,v,32);
            }
            n+=len;
        }
        dst[tag]=(uint8_t)modes;
    }
    return n;
}

static int unpack_band(const uint8_t *src, size_t len, JBLOCKROW blocks, size_t count) {
    size_t n=0;
    for (size_t i=0; i<count; ++i) {
        if (n>=len) return 0;
        unsigned modes=src[n++];
        for (unsigned j=0; j<4; ++j, modes>>=2) {
            unsigned mode=modes&3;
            JCOEF *v=blocks[i]+16*j;
            if (!mode) {
                memset(v,0,32);
                continue;
            }
            size_t bytes=(size_t)4<<mode;
            if (n+bytes>len) return 0;
            if (mode==1) {
                int8x8_t d=vld1_s8((const int8_t *)(src+n));
                vst1q_s16(v,vmovl_s8(vshr_n_s8(vshl_n_s8(d,4),4)));
                vst1q_s16(v+8,vmovl_s8(vshr_n_s8(d,4)));
            } else if (mode==2) {
                int8x16_t d=vld1q_s8((const int8_t *)(src+n));
                vst1q_s16(v,vmovl_s8(vget_low_s8(d)));
                vst1q_s16(v+8,vmovl_s8(vget_high_s8(d)));
            } else {
                memcpy(v,src+n,32);
            }
            n+=bytes;
        }
    }
    return n==len;
}
