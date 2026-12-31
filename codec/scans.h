/* A buffered progressive decoder normally revisits every coefficient plane
 * once per scan. Keep independent libjpeg input cursors instead. Advance
 * them in order per component over one iMCU band, then let the original
 * decoder perform the IDCT and color conversion. No entropy decoding here. */
#if defined(__x86_64__)
#define BV_SCAN_LIMIT 32
#define BV_HEADER_START 4096u
#define BV_INPUT_LIMIT (32u << 20)
#else
#define BV_SCAN_LIMIT 12
#define BV_INPUT_LIMIT (8u << 20)
#endif
#define BV_HEADER_LIMIT (64u << 10)

struct Scan {
    struct jpeg_decompress_struct d;
    struct jpeg_error_mgr err;
    struct Session *owner;
    unsigned planes;
    const uint8_t *begin, *end;
    size_t header, sos;
#if defined(__x86_64__)
    int group;
    jmp_buf *trap;
    void *(*small)(j_common_ptr,int,size_t);
#endif
};

#if defined(__x86_64__)
#include "parallel_x64.h"
#endif

struct Scans {
    struct jpeg_source_mgr source;
    FILE *file;
    size_t size, loaded;
    struct Scan scan[BV_SCAN_LIMIT];
    unsigned count, created;
    JDIMENSION next;
    int bits[3][DCTSIZE2];
#if defined(__x86_64__)
    struct ScanWork work;
    uint8_t *arena, *input;
    size_t used, capacity;
    /* Keep the table buffer last. Most JPEGs need less than one page,
     * leaving room for more scan cursors without raising peak commit. */
    uint8_t header[BV_HEADER_LIMIT];
#else
    uint8_t header[BV_HEADER_LIMIT];
    uint8_t *input;
#endif
};

static void close_scans(struct Scans *set) {
    if (!set) return;
#if defined(__x86_64__)
    if (set->work.task) CloseThreadpoolWork(set->work.task);
    if (set->work.pool) CloseThreadpool(set->work.pool);
#endif
    for (unsigned i=0; i<set->created; i++)
        jpeg_destroy_decompress(&set->scan[i].d);
#if defined(__x86_64__)
    if (set->arena) VirtualFree(set->arena,0,MEM_RELEASE);
#endif
    VirtualFree(set,0,MEM_RELEASE);
}

#if defined(__x86_64__)
/* Move over stuffed 0xff bytes in bulk. Keep one byte of lookahead
 * within the snapshot so an 0xff at the end of a vector is safe. */
static const uint8_t *find_marker(const uint8_t *p,size_t length) {
    const __m128i ff=_mm_set1_epi8(-1);
    while (length>=17) {
        __m128i v=_mm_loadu_si128((const __m128i *)p);
        __m128i is_ff=_mm_cmpeq_epi8(v,ff);
        __m128i next=_mm_loadu_si128((const __m128i *)(p+1));
        __m128i stuffed=_mm_cmpeq_epi8(next,_mm_setzero_si128());
        unsigned mask=_mm_movemask_epi8(_mm_andnot_si128(stuffed,is_ff));
        if (mask) return p+__builtin_ctz(mask);
        p+=16;
        length-=16;
    }
    return memchr(p,0xff,length);
}
#endif

/* Keep table redefinitions in order. Each cursor sees the frame header,
 * all tables up to its scan and only its own SOS. Unsupported markers,
 * unusual padding and large inputs retain the single-reader path. */
static int index_scans(struct Scans *set, size_t size) {
    const uint8_t *src=set->input;
    if (size<4 || src[0]!=0xff || src[1]!=0xd8) return 0;
    memcpy(set->header,src,2);
    size_t used=2, pos=2;
    int frame=0, dc=0;
#if defined(__x86_64__)
    size_t capacity=BV_HEADER_START;
#endif
    while (size-pos>=2) {
        const uint8_t *marker=src+pos;
        if (marker[0]!=0xff) return 0;
        int code=marker[1];
        if (code==0xd9) return set->count!=0;
        if (size-pos<4) return 0;
        size_t length=2+((size_t)marker[2]<<8)+marker[3];
        if (length<4 || length>size-pos) return 0;
        pos+=length;
        if (code==0xfe || (code>=0xe0 && code<=0xef)) continue;
        if (length>BV_HEADER_LIMIT-used) return 0;
#if defined(__x86_64__)
        /* open_scan also borrows this space for each SOS, including the
         * last marker even though it isn't appended to the table list. */
        if (used+length>capacity) {
            if (!VirtualAlloc(set->header+capacity,BV_HEADER_LIMIT-capacity,
                              MEM_COMMIT,PAGE_READWRITE)) return 0;
            capacity=BV_HEADER_LIMIT;
        }
#endif
        if (code==0xc2 && !frame && !dc) frame=1;
        else if (code!=0xc4 && code!=0xdb && code!=0xdd && code!=0xda) return 0;
        if (code!=0xda) {
            memcpy(set->header+used,marker,length);
            used+=length;
            continue;
        }
        if (!frame || length<10) return 0;
        const uint8_t *begin=src+pos;
        for (;;) {
#if defined(__x86_64__)
            const uint8_t *p=find_marker(src+pos,size-pos);
#else
            const uint8_t *p=memchr(src+pos,0xff,size-pos);
#endif
            if (!p || p==src+size-1) return 0;
            pos=(size_t)(p-src);
            if (p[1] && (p[1]<0xd0 || p[1]>0xd7)) break;
            pos+=2;
        }
        if (!dc) {
            dc=1;
            continue;
        }
        if (set->count==BV_SCAN_LIMIT) return 0;
        struct Scan *scan=&set->scan[set->count++];
        scan->begin=begin;
        scan->end=src+pos;
        scan->sos=length;
        scan->header=used;
    }
    return 0;
}

static void scan_failed(j_common_ptr c) {
#if defined(__x86_64__)
    struct Scan *r=(struct Scan *)c;
    if (r->trap) longjmp(*r->trap,1);
#endif
    failed((j_common_ptr)((struct Scan *)c)->owner);
}

static void scan_message(j_common_ptr c, int level) {
    if (level<0) scan_failed(c);
}

static jvirt_barray_ptr scan_plane(j_common_ptr c,int pool,boolean clear,
                                    JDIMENSION w,JDIMENSION h,JDIMENSION cap) {
    struct Scan *r=(struct Scan *)c;
    struct BlockStore *store=r->owner->store;
    if (pool!=JPOOL_IMAGE || !clear || r->planes>=store->count || !r->d.coef_bits)
        scan_failed(c);
    /* The pinned libjpeg-turbo initializes coef_bits before requesting
     * the virtual planes, then validates the SOS against it. Supply the
     * actual progression of the preceding scans, including DC. */
    unsigned i=r->planes++;
    struct Plane *p=&store->planes[i];
    if (p->depth>cap || p->depth*p->bands!=h || p->count!=(size_t)w*p->depth)
        scan_failed(c);
    memcpy(r->d.coef_bits[i],store->scans->bits[i],sizeof(store->scans->bits[i]));
    return (jvirt_barray_ptr)p;
}

static JBLOCKARRAY scan_window(j_common_ptr c,jvirt_barray_ptr ptr,
                                JDIMENSION start,JDIMENSION count,boolean write) {
    struct Plane *p=(struct Plane *)ptr;
    const struct Scans *set=((struct Scan *)c)->owner->store->scans;
    if (!write || count!=p->depth || set->next>=p->bands || start!=set->next*p->depth)
        scan_failed(c);
    return p->rows;
}

#if defined(__x86_64__)
/* Small tables for all cursors share one lifetime. Keep libjpeg-turbo's
 * 32-byte SIMD alignment and fall back to its allocator if the arena fills.
 * Only serial setup can allocate here. Restore the allocator before use. */
static void *cursor_small(j_common_ptr c,int pool,size_t n) {
    struct Scan *r=(struct Scan *)c;
    struct Scans *set=r->owner->store->scans;
    if (n && n<=set->capacity-set->used) {
        void *p=set->arena+set->used;
        set->used+=(n+31)&~(size_t)31;
        return p;
    }
    return r->small(c,pool,n);
}
#endif

static void open_scan(struct Session *s, struct Scan *r) {
    struct Scans *set=s->store->scans;
    j_decompress_ptr d=&r->d;
    r->owner=s;
    d->err=jpeg_std_error(&r->err);
    r->err.error_exit=scan_failed;
    r->err.emit_message=scan_message;
    set->created++;
    jpeg_create_decompress(d);
#if defined(__x86_64__)
    r->small=d->mem->alloc_small;
    d->mem->alloc_small=cursor_small;
#endif
    uint8_t saved[16];
    if (r->sos>sizeof(saved)) scan_failed((j_common_ptr)d);
    uint8_t *tail=set->header+r->header;
    memcpy(saved,tail,r->sos);
    memcpy(tail,r->begin-r->sos,r->sos);
    jpeg_mem_src(d,set->header,(unsigned long)(r->header+r->sos));
    if (jpeg_read_header(d,TRUE)!=JPEG_HEADER_OK || d->arith_code || !d->progressive_mode ||
        d->num_components!=s->d.num_components || d->image_width!=s->d.image_width ||
        d->image_height!=s->d.image_height || d->data_precision!=8) failed((j_common_ptr)s);
    memcpy(tail,saved,r->sos);
    jpeg_mem_src(d,r->begin,(unsigned long)(r->end+2-r->begin));
    d->raw_data_out=TRUE;
    d->buffered_image=TRUE;
    d->do_block_smoothing=FALSE;
    d->scale_num=1;
    d->scale_denom=8;
    d->mem->request_virt_barray=scan_plane;
    d->mem->access_virt_barray=scan_window;
    if (!jpeg_start_decompress(d) || d->total_iMCU_rows!=s->d.total_iMCU_rows ||
        r->planes!=s->store->count) failed((j_common_ptr)s);
#if defined(__x86_64__)
    d->mem->alloc_small=r->small;
#endif
    for (unsigned i=0; i<r->planes; i++)
        memcpy(set->bits[i],d->coef_bits[i],sizeof(set->bits[i]));
}

static int advance_scans(struct Session *s, JDIMENSION band) {
    struct BlockStore *store=s->store;
    struct Scans *set=store->scans;
    if (band<set->next) return band+1==set->next;
    if (band!=set->next || band>=s->d.total_iMCU_rows) return 0;
    if ((band&7)==0 && s->check(s->context,0)) {
        s->error=2;
        return 0;
    }
    for (unsigned i=0; i<store->count; i++) {
        struct Plane *p=&store->planes[i];
        JBLOCKROW blocks=p->rows[0];
        const JCOEF *values=p->dc+band*p->count;
        memset(blocks,0,p->raw);
        for (size_t j=0; j<p->count; ++j) blocks[j][0]=values[j];
    }
    int last=band+1==s->d.total_iMCU_rows;
#if defined(__x86_64__)
    if (set->work.task) {
        if (!parallel_scans(&set->work,set->scan,set->count,last)) return 0;
        set->next++;
        return 1;
    }
#endif
    for (unsigned i=0; i<set->count; i++) {
        struct Scan *r=&set->scan[i];
        if (jpeg_consume_input(&r->d)!=(last ? JPEG_SCAN_COMPLETED : JPEG_ROW_COMPLETED))
            return 0;
        if (last) {
            const uint8_t *cursor=r->d.src->next_input_byte;
            if (cursor!=r->end+(r->d.unread_marker ? 2 : 0)) return 0;
        }
    }
    set->next++;
    return 1;
}

/* Reserve stable addresses for libjpeg but commit only the input needed
 * for the DC preview. Never re-read that prefix on the multi-scan path. */
static int extend_snapshot(struct Scans *set, size_t n) {
    if (!n) return 1;
    uint8_t *dst=set->input+set->loaded;
    if (!VirtualAlloc(dst,n,MEM_COMMIT,PAGE_READWRITE) ||
        fread(dst,1,n,set->file)!=n) return 0;
    set->loaded+=n;
    return 1;
}

static boolean preview_refill(j_decompress_ptr d) {
    struct Scans *set=(struct Scans *)d->src;
    size_t n=set->size-set->loaded;
    if (n>(128u<<10)) n=128u<<10;
    if (!n || !extend_snapshot(set,n)) failed((j_common_ptr)d);
    set->source.next_input_byte=set->input+set->loaded-n;
    set->source.bytes_in_buffer=n;
    return TRUE;
}

static void scan_source(struct Session *s, FILE *file) {
    int64_t size=_filelengthi64(_fileno(file));
    if (size>=4 && size<=BV_INPUT_LIMIT) {
        struct Scans *set=VirtualAlloc(NULL,sizeof(*set)+(size_t)size,
                                       MEM_RESERVE,PAGE_READWRITE);
#if defined(__x86_64__)
        size_t initial=offsetof(struct Scans,header)+BV_HEADER_START;
        if (set && VirtualAlloc(set,initial,MEM_COMMIT,PAGE_READWRITE)) {
#else
        if (set && VirtualAlloc(set,sizeof(*set),MEM_COMMIT,PAGE_READWRITE)) {
#endif
            /* Freshly committed pages are zero-filled. */
            set->input=(uint8_t *)(set+1);
            set->size=(size_t)size;
            set->file=file;
            set->source=(struct jpeg_source_mgr){
                NULL,0,noop_source,preview_refill,skip_input,jpeg_resync_to_restart,noop_source
            };
            s->store->scans=set;
            s->d.src=&set->source;
            return;
        }
        if (set) VirtualFree(set,0,MEM_RELEASE);
    }
    file_source(&s->d,file);
}

#if defined(__x86_64__)
/* Keep libjpeg's pending marker. Resume at the actual cursor, even if
 * the input buffer has read beyond it or the snapshot was extended. */
static void resume_file(struct Session *s, size_t consumed) {
    struct Scans *set=s->store->scans;
    if (fseek(set->file,(long)consumed,SEEK_SET)) failed((j_common_ptr)s);
    file_source(&s->d,set->file);
    s->store->scans=NULL;
    close_scans(set);
}
#endif

static int start_scans(struct Session *s) {
    struct BlockStore *store=s->store;
    struct Scans *set=store->scans;
    if (!set) return 0;
    size_t consumed=set->loaded-set->source.bytes_in_buffer;
#if defined(__x86_64__)
    /* Check for a newer request between reads of larger inputs. */
    const size_t chunk=2u<<20;
    while (set->size-set->loaded>chunk) {
        if (s->check(s->context,0)) {
            s->error=2;
            failed((j_common_ptr)s);
        }
        if (!extend_snapshot(set,chunk)) {
            resume_file(s,consumed);
            return 0;
        }
    }
#endif
    if (!store->count || !s->d.coef_bits || s->d.input_scan_number!=1 ||
        !extend_snapshot(set,set->size-set->loaded) || !index_scans(set,set->size)) {
        /* Keep libjpeg's pending marker. Resume after the consumed bytes,
         * not at the position reached by the input buffer's read-ahead. */
        if (fseek(set->file,(long)consumed,SEEK_SET)) failed((j_common_ptr)s);
        file_source(&s->d,set->file);
        store->scans=NULL;
        close_scans(set);
        return 0;
    }
    set->source.next_input_byte=set->input+consumed;
    set->source.bytes_in_buffer=set->size-consumed;
    for (unsigned i=0; i<store->count; i++) {
        struct Plane *p=&store->planes[i];
        if (p->dirty) save_band((j_common_ptr)s,p);
        p->dirty=0;
        memcpy(set->bits[i],s->d.coef_bits[i],sizeof(set->bits[i]));
    }
#if defined(__x86_64__)
    size_t amount=set->count*(8u<<10);
    set->arena=VirtualAlloc(NULL,amount,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE);
    if (set->arena) set->capacity=amount;
#endif
    for (unsigned i=0; i<set->count; i++) open_scan(s,&set->scan[i]);
#if defined(__x86_64__)
    /* The cursors now reference only AC and refinement data. The primary
     * reader resumes at consumed. Release only full pages inside the
     * consumed prefix, leaving all control structures and markers intact. */
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    if (store->count==3 && info.dwNumberOfProcessors>1)
        prepare_work(&set->work,set->scan,set->count);
    uintptr_t mask=(uintptr_t)info.dwPageSize-1;
    uintptr_t first=((uintptr_t)set->input+mask)&~mask;
    uintptr_t end=(uintptr_t)(set->input+consumed)&~mask;
    if (first<end && set->input+consumed<=set->scan[0].begin)
        VirtualFree((void *)first,end-first,MEM_DECOMMIT);
#endif
    return 1;
}
