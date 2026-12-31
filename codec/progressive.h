/* Buffered progressive decode with smoothing disabled. libjpeg reads
 * or writes one iMCU band per component at a time. Only those windows need
 * unpacked JBLOCKs. Keep the other bands lossless across refinement scans. */
#if defined(_M_ARM64)
#include "bands_arm64.h"
#else
#include "bands_x64.h"
#endif

struct Plane {
    size_t count, raw;
    JDIMENSION depth, bands, active, next;
    int dirty, dc_only;
    JBLOCKARRAY rows;
    JCOEF *dc;
    uint8_t *storage, *scratch;
    size_t *length;
};

struct BlockStore {
    struct Scans *scans;
    struct Plane planes[3];
    uint64_t remaining;
    unsigned count;
    int preview, final_pass, stream;
#if defined(__x86_64__)
    int tile;
#endif
};

/* The progressive Huffman reader sets coef_bits at the start of each
 * scan. Once every coefficient reaches bit zero, this AC scan completes
 * the image. In buffered mode libjpeg can decode it one iMCU ahead of
 * output. An incomplete progression still takes the full input path. */
static int last_ac_scan(const struct Session *s) {
    const struct jpeg_decompress_struct *d=&s->d;
    if (!s->store->count || !d->coef_bits || d->input_iMCU_row ||
        !d->Ss || d->Al || d->comps_in_scan!=1 || d->do_block_smoothing) return 0;
    for (int i=0; i<d->num_components; ++i)
        for (int k=0; k<DCTSIZE2; ++k)
            if (d->coef_bits[i][k]!=0) return 0;
    return 1;
}

static void close_scans(struct Scans *set);

static void release_blocks(struct BlockStore *store) {
    close_scans(store->scans);
    for (unsigned i=0; i<store->count; ++i) {
        if (store->planes[i].storage) VirtualFree(store->planes[i].storage,0,MEM_RELEASE);
    }
}

static void *workspace(j_common_ptr c, size_t size) {
    return (*c->mem->alloc_large)(c,JPOOL_IMAGE,size);
}

static jvirt_barray_ptr request_blocks(j_common_ptr c,int pool,boolean clear,
                                        JDIMENSION w,JDIMENSION h,JDIMENSION cap) {
    struct Session *s=(struct Session *)c;
    struct BlockStore *store=s->store;
    if (pool!=JPOOL_IMAGE || !clear || !w || !h || !cap || w>8200 || h>8200 ||
        store->count>=3 || store->count>=(unsigned)s->d.num_components) failed(c);
    JDIMENSION depth=s->d.comp_info[store->count].v_samp_factor;
    if (!depth || depth>4 || depth>cap || h%depth) failed(c);
    size_t bytes=(size_t)w*h*sizeof(JBLOCK);
    if (bytes>store->remaining) {
        s->error=4;
        failed(c);
    }
    store->remaining-=bytes;
    struct Plane *p=&store->planes[store->count++];
    p->depth=depth;
    p->bands=h/depth;
    p->active=p->bands;
    p->count=(size_t)w*depth;
    p->raw=p->count*sizeof(JBLOCK);
    /* Reserve the original coefficient budget, commit only the pages
     * containing live data. Slots may share a page but never a byte. */
    size_t reserve=bytes;
#if !defined(_M_ARM64)
    /* Keep the DC plane and live window outside the process heap. Both
     * are zero-filled on commit, and released with the reserved bands. */
    size_t work=(size_t)w*h*sizeof(JCOEF)+p->raw;
    reserve+=work;
#endif
    p->storage=VirtualAlloc(NULL,reserve,MEM_RESERVE,PAGE_READWRITE);
    if (!p->storage) {
        s->error=4;
        failed(c);
    }
    p->length=workspace(c,p->bands*sizeof(size_t));
    memset(p->length,0,p->bands*sizeof(size_t));
#if defined(_M_ARM64)
    p->dc=workspace(c,(size_t)w*h*sizeof(JCOEF));
    memset(p->dc,0,(size_t)w*h*sizeof(JCOEF));
    p->scratch=workspace(c,p->raw);
    p->rows=workspace(c,depth*sizeof(JBLOCKROW));
    p->rows[0]=workspace(c,p->raw);
#else
    uint8_t *window=VirtualAlloc(p->storage+bytes,work,MEM_COMMIT,PAGE_READWRITE);
    if (!window) {
        s->error=4;
        failed(c);
    }
    /* VirtualAlloc rounds down to a page. Use the exact slot boundary. */
    p->rows=workspace(c,depth*sizeof(JBLOCKROW));
    p->rows[0]=(JBLOCKROW)(p->storage+bytes);
    p->dc=(JCOEF *)(p->storage+bytes+p->raw);
#endif
    for (JDIMENSION i=1; i<depth; ++i) p->rows[i]=p->rows[0]+(size_t)i*w;
    return (jvirt_barray_ptr)p;
}

static void save_band(j_common_ptr c, struct Plane *p) {
    JBLOCKROW blocks=p->rows[0];
    if (p->dc_only) {
        JCOEF *dst=p->dc+p->active*p->count;
        for (size_t i=0; i<p->count; ++i) dst[i]=blocks[i][0];
        return;
    }
#if !defined(_M_ARM64)
    /* Independent scan cursors never save a non-DC band. */
    if (!p->scratch) p->scratch=workspace(c,p->raw);
#endif
    size_t len=pack_band(blocks,p->count,p->scratch);
    uint8_t *slot=p->storage+p->active*p->raw;
    if (len>p->length[p->active] && !VirtualAlloc(slot,len,MEM_COMMIT,PAGE_READWRITE)) {
        ((struct Session *)c)->error=4;
        failed(c);
    }
    memcpy(slot,len==p->raw ? (const void *)blocks : p->scratch,len);
    p->length[p->active]=len;
}

#include "source.h"
#include "scans.h"

static JBLOCKARRAY access_blocks(j_common_ptr c,jvirt_barray_ptr opaque,
                                 JDIMENSION start,JDIMENSION count,boolean write) {
    struct Session *s=(struct Session *)c;
    struct Plane *p=(struct Plane *)opaque;
    if (count!=p->depth || start%p->depth) failed(c);
    JDIMENSION band=start/p->depth;
    if (band>=p->bands) failed(c);
    if (s->store->final_pass) {
#if defined(__x86_64__)
        if (s->store->tile && !write && band>p->next) {
            /* jpeg_skip_scanlines can skip whole iMCUs without asking for
             * their samples. The entropy cursors must still advance. */
            struct Scans *set=s->store->scans;
            while (set->next<band)
                if (!advance_scans(s,set->next)) failed(c);
            p->next=band;
        }
#endif
        if (band!=p->next || (write && !s->store->stream)) failed(c);
        if (!write) p->next++;
        if (s->store->scans && s->store->scans->created) {
            if (!advance_scans(s,band)) failed(c);
            return p->rows;
        }
    }
    /* DC refinement touches one coefficient per block. The AC scans
     * neither read nor modify that coefficient. Keep their backing store
     * untouched throughout every DC-only scan, including refinements. */
    int dc=write ? (s->d.Ss==0 && s->d.Se==0) : s->store->preview;
    if (band!=p->active || dc!=p->dc_only) {
        if (p->dirty) save_band(c,p);
        p->dirty=0;
        p->active=band;
        size_t len=p->length[band];
        JBLOCKROW blocks=p->rows[0];
        const uint8_t *slot=p->storage+band*p->raw;
        if (dc) {
            if (!p->dc_only) memset(blocks,0,p->raw);
            const JCOEF *values=p->dc+band*p->count;
            for (size_t i=0; i<p->count; ++i) blocks[i][0]=values[i];
        } else if (!len) {
            memset(blocks,0,p->raw);
        } else if (len==p->raw) {
            memcpy(blocks,slot,len);
        } else if (!unpack_band(slot,len,blocks,p->count)) {
            failed(c);
        }
        p->dc_only=dc;
    }
    if (write) p->dirty=1;
    if (!write && !dc) {
        /* Final reads advance strictly forward. Never repack a band
         * after the last refinement has reached its inverse DCT. */
        p->dirty=0;
        const JCOEF *values=p->dc+band*p->count;
        JBLOCKROW blocks=p->rows[0];
        for (size_t i=0; i<p->count; ++i) blocks[i][0]=values[i];
    }
    return p->rows;
}
