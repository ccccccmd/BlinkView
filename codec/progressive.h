/* libjpeg's virtual block interface, only for buffered progressive previews.
 * The first interleaved DC scan has exactly one coefficient per 8x8 block.
 * Keep just DC values and an access window for the first (usually luma) plane.
 * All entropy, IDCT, upsampling and color conversion stay in libjpeg. */
struct Plane {
    JDIMENSION width, height, capacity, start, count, filled;
    int dirty;
    size_t released;
    JBLOCKARRAY rows;
    JBLOCKROW window, blocks;
    JCOEF *dc;
};

struct BlockStore {
    struct Plane planes[3];
    uint64_t remaining;
    unsigned count;
    int preview, final_pass;
};

static void release_blocks(struct BlockStore *store) {
    for (unsigned i=0; i<store->count; ++i) {
        struct Plane *p=&store->planes[i];
        if (p->blocks) VirtualFree(p->blocks,0,MEM_RELEASE);
        if (p->dc) VirtualFree(p->dc,0,MEM_RELEASE);
    }
}

static void *zero_pages(j_common_ptr c, size_t bytes) {
    void *mem=VirtualAlloc(NULL,bytes,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE);
    if (!mem) {
        ((struct Session *)c)->error=4;
        failed(c);
    }
    return mem;
}

static jvirt_barray_ptr request_blocks(j_common_ptr c,int pool,boolean clear,
                                        JDIMENSION w,JDIMENSION h,JDIMENSION cap) {
    struct BlockStore *store=((struct Session *)c)->store;
    if (pool!=JPOOL_IMAGE || !clear || !w || !h || !cap ||
        w>8200 || h>8200 || cap>20 || store->count>=3) failed(c);
    if (cap>h) cap=h;
    size_t bytes=(size_t)w*h*sizeof(JBLOCK);
    if (bytes>store->remaining) {
        ((struct Session *)c)->error=4;
        failed(c);
    }
    store->remaining-=bytes;
    struct Plane *p=&store->planes[store->count++];
    p->width=w; p->height=h; p->capacity=cap;
    p->rows=(*c->mem->alloc_large)(c,JPOOL_IMAGE,h*sizeof(JBLOCKROW));
    /* Subsequent planes are usually subsampled chroma. Let the first scan
     * fill them in place instead of copying them on the next pass. */
    if (store->count!=1) {
        p->blocks=zero_pages(c,bytes);
        for (JDIMENSION y=0; y<h; ++y) p->rows[y]=p->blocks+(size_t)y*w;
        return (jvirt_barray_ptr)p;
    }
    size_t offset=((size_t)w*h*sizeof(JCOEF)+63)&~(size_t)63;
    p->dc=zero_pages(c,offset+(size_t)w*cap*sizeof(JBLOCK));
    p->window=(JBLOCKROW)((unsigned char *)p->dc+offset);
    for (JDIMENSION i=0; i<cap; ++i) p->rows[i]=p->window+(size_t)i*w;
    return (jvirt_barray_ptr)p;
}

static void save_dc(struct Plane *p) {
    if (!p->dirty) return;
    JCOEF *dest=p->dc+(size_t)p->start*p->width;
    size_t count=(size_t)p->count*p->width;
    for (size_t i=0; i<count; ++i) dest[i]=p->window[i][0];
    p->dirty=0;
}

static JBLOCKARRAY access_blocks(j_common_ptr c,jvirt_barray_ptr opaque,
                                 JDIMENSION start,JDIMENSION count,boolean write) {
    struct Session *s=(struct Session *)c;
    struct Plane *p=(struct Plane *)opaque;
    if (!count || count>p->capacity || start>p->height-count) failed(c);
    if (!p->blocks && s->store->preview && s->d.input_scan_number==1 && !s->d.Ss && !s->d.Se) {
        if (p->start!=start || p->count!=count) {
            save_dc(p);
            p->start=start;
            p->count=count;
            const JCOEF *src=p->dc+(size_t)start*p->width;
            /* The other 63 coefficients remain zero throughout a DC-only scan. */
            for (size_t i=0; i<(size_t)count*p->width; ++i) p->window[i][0]=src[i];
        }
        if (write) p->dirty=1;
        return p->rows;
    }

    /* A subsequent scan walks a component one band at a time. Populate its
     * DC values as each row is first requested so the decoder can reuse the
     * same cache lines. Padded rows need not be visited in order. */
    if (!p->blocks) {
        save_dc(p);
        p->blocks=zero_pages(c,(size_t)p->width*p->height*sizeof(JBLOCK));
        memset(p->rows,0,p->height*sizeof(JBLOCKROW));
    }
    if (s->store->final_pass) {
        size_t offset=(size_t)start*p->width*sizeof(JBLOCK);
        if (write || offset<p->released) failed(c);
        /* This last read is forward-only with block smoothing disabled.
         * Subsampled planes reach the same image row with fewer blocks.
         * Drop their prefix at about the same time as the first plane,
         * before the fitted output buffer is allocated. One call per plane. */
        const struct Plane *first=&s->store->planes[0];
        size_t prefix=2u<<20;
        if (p->width<=first->width/2) prefix/=2;
        if (p->height<=first->height/2) prefix/=2;
        if (!p->released && offset>=prefix &&
            VirtualFree(p->blocks,prefix,MEM_DECOMMIT))
            p->released=prefix;
    }
    if (p->dc) {
        for (JDIMENSION y=start; y<start+count; ++y) {
            if (p->rows[y]) continue;
            size_t base=(size_t)y*p->width;
            p->rows[y]=p->blocks+base;
            for (JDIMENSION x=0; x<p->width; ++x) p->rows[y][x][0]=p->dc[base+x];
            p->filled++;
        }
        if (p->filled==p->height) {
            VirtualFree(p->dc,0,MEM_RELEASE);
            p->dc=NULL;
        }
    }
    return p->rows+start;
}
