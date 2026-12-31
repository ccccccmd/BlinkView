/* A buffered progressive decoder normally revisits every coefficient plane
 * once per scan. Keep independent libjpeg input cursors instead. Advance
 * them in file order over ONE shared iMCU band, then let the original
 * decoder perform the IDCT and color conversion. No entropy decoding here. */
#define BV_SCAN_LIMIT 12
#define BV_HEADER_LIMIT (64u << 10)
#define BV_INPUT_LIMIT (8u << 20)

struct Scan {
    struct jpeg_decompress_struct d;
    struct jpeg_error_mgr err;
    struct Session *owner;
    unsigned planes;
    const uint8_t *begin, *end;
    size_t header, sos;
};

struct Scans {
    struct Scan scan[BV_SCAN_LIMIT];
    unsigned count, created;
    JDIMENSION next;
    int bits[3][DCTSIZE2];
    uint8_t header[BV_HEADER_LIMIT];
    uint8_t *input;
};

static void close_scans(struct Scans *set) {
    if (!set) return;
    for (unsigned i=0; i<set->created; i++)
        jpeg_destroy_decompress(&set->scan[i].d);
    free(set->input);
    free(set);
}

/* Keep table redefinitions in order. Each cursor sees the frame header,
 * all tables up to its scan and only its own SOS. Unsupported markers,
 * unusual padding and large inputs retain the single-reader path. */
static int index_scans(struct Scans *set, size_t size) {
    const uint8_t *src=set->input;
    if (size<4 || src[0]!=0xff || src[1]!=0xd8) return 0;
    memcpy(set->header,src,2);
    size_t used=2, pos=2;
    int frame=0, dc=0;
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
            const uint8_t *p=memchr(src+pos,0xff,size-pos);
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

static void open_scan(struct Session *s, struct Scan *r) {
    struct Scans *set=s->store->scans;
    j_decompress_ptr d=&r->d;
    r->owner=s;
    d->err=jpeg_std_error(&r->err);
    r->err.error_exit=scan_failed;
    r->err.emit_message=scan_message;
    set->created++;
    jpeg_create_decompress(d);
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

/* Take a bounded snapshot before libjpeg sees the input. Never keep
 * a second copy of a file or stage it on disk. */
static void scan_source(struct Session *s, FILE *file) {
    int64_t size=_filelengthi64(_fileno(file));
    if (size>=4 && size<=BV_INPUT_LIMIT) {
        struct Scans *set=calloc(1,sizeof(*set));
        if (set) {
            set->input=malloc((size_t)size);
            if (set->input && fread(set->input,1,(size_t)size,file)==(size_t)size &&
                index_scans(set,(size_t)size)) {
                s->store->scans=set;
                jpeg_mem_src(&s->d,set->input,(unsigned long)size);
                return;
            }
            close_scans(set);
            if (fseek(file,0,SEEK_SET)) failed((j_common_ptr)s);
        }
    }
    file_source(&s->d,file);
}

static int start_scans(struct Session *s) {
    struct BlockStore *store=s->store;
    struct Scans *set=store->scans;
    if (!set || !store->count || !s->d.coef_bits || s->d.input_scan_number!=1) return 0;
    for (unsigned i=0; i<store->count; i++) {
        struct Plane *p=&store->planes[i];
        if (p->dirty) save_band((j_common_ptr)s,p);
        p->dirty=0;
        memcpy(set->bits[i],s->d.coef_bits[i],sizeof(set->bits[i]));
    }
    for (unsigned i=0; i<set->count; i++) open_scan(s,&set->scan[i]);
    return 1;
}
