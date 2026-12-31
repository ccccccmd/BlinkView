/* Fallback for progressive inputs that cannot use independent scan cursors.
 * A pair of SSE2 loads covers exactly 16 signed coefficients. */
#include <emmintrin.h>

static int zero_vector(__m128i v) {
    return _mm_movemask_epi8(_mm_cmpeq_epi8(v,_mm_setzero_si128()))==0xffff;
}

static unsigned group_mode(__m128i a, __m128i b) {
    if (zero_vector(_mm_or_si128(a,b))) return 0;
    /* Bias a signed range to [0,2^bits). The high bits also reject
     * negative values below the interval and positive wrap-around. */
    __m128i bias=_mm_set1_epi16(8);
    __m128i v=_mm_or_si128(_mm_add_epi16(a,bias),_mm_add_epi16(b,bias));
    if (zero_vector(_mm_srli_epi16(v,4))) return 1;
    bias=_mm_set1_epi16(128);
    v=_mm_or_si128(_mm_add_epi16(a,bias),_mm_add_epi16(b,bias));
    return zero_vector(_mm_srli_epi16(v,8)) ? 2 : 3;
}

static size_t pack_band(const JBLOCK *blocks, size_t count, uint8_t *dst) {
    size_t limit=count*sizeof(JBLOCK), n=0;
    for (size_t i=0; i<count; ++i) {
        if (n==limit) return limit;
        size_t tag=n++;
        unsigned modes=0;
        for (unsigned j=0; j<4; ++j) {
            const JCOEF *v=blocks[i]+16*j;
            __m128i a=_mm_loadu_si128((const __m128i *)v);
            __m128i b=_mm_loadu_si128((const __m128i *)(v+8));
            unsigned mode=group_mode(a,b);
            if (!mode) continue;
            size_t len=(size_t)4<<mode;
            if (n+len>=limit) return limit;
            modes|=mode<<(2*j);
            if (mode==1) {
                __m128i low=_mm_and_si128(a,_mm_set1_epi16(15));
                __m128i high=_mm_and_si128(_mm_slli_epi16(b,4),_mm_set1_epi16(240));
                __m128i both=_mm_or_si128(low,high);
                _mm_storel_epi64((__m128i *)(dst+n),_mm_packus_epi16(both,both));
            } else if (mode==2) {
                _mm_storeu_si128((__m128i *)(dst+n),_mm_packs_epi16(a,b));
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
                __m128i d=_mm_loadl_epi64((const __m128i *)(src+n));
                d=_mm_unpacklo_epi8(_mm_setzero_si128(),d);
                _mm_storeu_si128((__m128i *)v,_mm_srai_epi16(_mm_slli_epi16(d,4),12));
                _mm_storeu_si128((__m128i *)(v+8),_mm_srai_epi16(d,12));
            } else if (mode==2) {
                __m128i d=_mm_loadu_si128((const __m128i *)(src+n));
                _mm_storeu_si128((__m128i *)v,_mm_srai_epi16(_mm_unpacklo_epi8(d,d),8));
                _mm_storeu_si128((__m128i *)(v+8),_mm_srai_epi16(_mm_unpackhi_epi8(d,d),8));
            } else {
                memcpy(v,src+n,32);
            }
            n+=bytes;
        }
    }
    return n==len;
}
