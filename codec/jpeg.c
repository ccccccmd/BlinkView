/* BlinkView's C boundary for the libjpeg ABI. A codec error only unwinds C
 * frames. A Rust callback never invokes libjpeg or owns a longjmp target. */
#define WIN32_LEAN_AND_MEAN 1
#include <stdio.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <wchar.h>
/* The x86_64-pc-windows-gnu Rust runtime links msvcrt, not UCRT. */
#if defined(__MINGW32__) && defined(_UCRT)
#undef _UCRT
#endif
#include <setjmp.h>
#include <windows.h>
#include <jpeglib.h>
#include <io.h>
#include <stdlib.h>

#if defined(__x86_64__)
#include <cpuid.h>

/* GNU ld redirects the sequential Huffman initializer here. The original
 * object still supplies the portable path and all progressive helpers. */
extern void __real_jinit_huff_decoder(j_decompress_ptr d);
extern void bv_init_bmi2(j_decompress_ptr d);

void __wrap_jinit_huff_decoder(j_decompress_ptr d) {
    unsigned a,b,c,other;
    if (__get_cpuid_count(7,0,&a,&b,&c,&other) && (b&bit_BMI2))
        bv_init_bmi2(d);
    else
        __real_jinit_huff_decoder(d);
}
#endif

typedef int (*Check)(void *context, int preview);
typedef int (*Strip)(void *context, uint32_t start, uint32_t count);
struct Request {
    uint32_t iw, ih, eighths, x, y, w, h, progressive, preview;
    uint64_t max_coefficients;
};
struct Session {
    struct jpeg_decompress_struct d;
    struct jpeg_error_mgr err;
    jmp_buf abort;
    Check check;
    Strip strip;
    uint32_t capacity;
    void *context;
    int error;
    struct BlockStore *store;
};

static void failed(j_common_ptr c) {
    struct Session *s=(struct Session *)c;
    longjmp(s->abort, 1);
}
#include "progressive.h"
#if defined(__x86_64__)
#include "tiles_x64.h"
#endif

static void quiet(j_common_ptr c,int level){
    if (level < 0) {
        c->err->num_warnings++;
        if (c->err->num_warnings > 128) failed(c);
    }
}
static void visit(j_common_ptr c) {
    struct Session *s=(struct Session *)c;
    if (s->d.input_scan_number > 128) failed(c);
    if ((c->progress->pass_counter & 31)==0 && s->check(s->context,0)) {
        s->error=2;
        failed(c);
    }
#if defined(__x86_64__)
    top_up(&s->d);
#endif
}
static int rows(struct Session *s,uint8_t *dst,uint32_t w,uint32_t h) {
    struct jpeg_decompress_struct *d=&s->d;
    uint32_t buffered=0;
    for (unsigned y=0;y<h;y++){
        if ((y&31)==0 && s->check(s->context,0)) return 2;
        JSAMPROW row=dst+(size_t)w*4*buffered;
        if (jpeg_read_scanlines(d,&row,1)!=1) return 1;
        buffered++;
        /* No libjpeg call while Rust borrows the initialized rows. */
        if (s->strip && (buffered==s->capacity || y+1==h)) {
            int status=s->strip(s->context,y+1-buffered,buffered);
            if (status) return status;
            buffered=0;
        }
    }
    return 0;
}
static int unpack(struct Session *s, FILE *file, const struct Request *r, uint8_t *dst) {
    struct jpeg_decompress_struct *d=&s->d;
    struct jpeg_progress_mgr progress={0};
    if (setjmp(s->abort)) return s->error;
    jpeg_create_decompress(d);
    progress.progress_monitor=visit;
    d->progress=&progress;
    int bands=r->preview!=0;
#if defined(__x86_64__)
    bands|=s->store->tile;
#endif
    if (bands) scan_source(s,file);
    else file_source(d,file);
    if (jpeg_read_header(d,TRUE)!=JPEG_HEADER_OK) return 1;
    if (d->image_width!=r->iw || d->image_height!=r->ih ||
        d->data_precision!=8 || d->num_components>3 ||
        !!d->progressive_mode!=!!r->progressive) return 3;
    uint64_t bytes=0;
    if (jpeg_has_multiple_scans(d)) {
        for (int i=0;i<d->num_components;i++) {
            const jpeg_component_info *c=&d->comp_info[i];
            bytes+=((uint64_t)c->width_in_blocks+4)*(c->height_in_blocks+4)*sizeof(JBLOCK);
        }
        if (bytes>r->max_coefficients) return 4;
    }
    if (s->check(s->context,0)) return 2;
    d->scale_num=r->eighths; d->scale_denom=8;
    d->out_color_space=JCS_EXT_BGRA;
    int dc_first=d->progressive_mode && !d->arith_code &&
        d->comps_in_scan==d->num_components && d->Ss==0 && d->Se==0 && d->Ah==0;
#if defined(__x86_64__)
    /* Keep at least half of the uncompressed coefficient budget free
     * of input bytes, accounting for grayscale and chroma sampling. */
    struct Scans *set=s->store->scans;
    if (set && (!dc_first || set->size>bytes/2))
        resume_file(s,set->loaded-set->source.bytes_in_buffer);
    if (s->store->tile && !s->store->scans) {
        s->store->tile=0;
        bands=0;
    }
#endif
    d->buffered_image=bands;
    if (bands) d->do_block_smoothing=FALSE;
    if (bands && dc_first) {
        s->store->remaining=r->max_coefficients;
        s->store->preview=1;
        d->mem->request_virt_barray=request_blocks;
        d->mem->access_virt_barray=access_blocks;
    }
    if (!jpeg_start_decompress(d) || d->output_components!=4 ||
        r->w>d->output_width || r->h>d->output_height ||
        r->x>d->output_width-r->w || r->y>d->output_height-r->h) return 1;
    if (r->preview) {
        if (r->x||r->y||d->output_width!=r->w||d->output_height!=r->h) return 1;
        if (!jpeg_start_output(d,1)) return 1;
        int status=rows(s,dst,r->w,r->h);
        if (status) return status;
        if (s->check(s->context,1)) return 2;
        s->store->preview=0;
        if (start_scans(s)) {
            /* The DC-only pass has consumed scan 1. Reading output 1
             * again leaves the primary input cursor at scan 2. The
             * virtual planes now supply all refinements band by band. */
            if (!jpeg_finish_output(d) || d->input_scan_number!=2 ||
                !jpeg_start_output(d,1)) return 1;
            s->store->final_pass=1;
            status=rows(s,dst,r->w,r->h);
            if (status) return status;
            if (s->store->scans->next!=d->total_iMCU_rows ||
                !jpeg_finish_output(d) || s->err.num_warnings) return 1;
            return 0;
        }
        if (!jpeg_finish_output(d)) return 1;
        unsigned count=0;
        while(!jpeg_input_complete(d)) {
            if (last_ac_scan(s)) {
                s->store->stream=1;
                break;
            }
            if (jpeg_consume_input(d)==JPEG_SUSPENDED || d->input_scan_number>128) return 1;
            if ((++count&31)==0 && s->check(s->context,0)) return 2;
        }
        if (!jpeg_start_output(d,d->input_scan_number)) return 1;
        s->store->final_pass=1;
    } else {
#if defined(__x86_64__)
        if (s->store->tile) {
            int status=begin_tile(s);
            if (status) return status;
        }
#endif
        if (r->x||r->w!=d->output_width) {
            unsigned x=r->x,w=r->w;
            jpeg_crop_scanline(d,&x,&w);
            if (x!=r->x || w!=r->w || d->output_width!=r->w) return 3;
        }
        if (r->y && jpeg_skip_scanlines(d,r->y)!=r->y) return 1;
    }
    if (d->output_width!=r->w) return 1;
    int status=rows(s,dst,r->w,r->h);
    if (status) return status;
#if defined(__x86_64__)
    if (s->store->tile) return end_tile(s);
#endif
    if (r->preview && !jpeg_finish_output(d)) return 1;
    /* A further scan after full precision is a malformed progression. */
    if (s->store->stream && !jpeg_input_complete(d)) return 1;
    /* Do not scan to the end of a sequential file when only a tile was needed. */
    if (r->y+r->h==d->output_height && !jpeg_finish_decompress(d)) return 1;
    if (s->err.num_warnings && r->x==0 && r->y==0 && r->h==d->output_height) return 1;
    return 0;
}

static int decode_file(FILE *f,const struct Request *r,uint8_t *dst,size_t len,
                       Check check,Strip strip,void *ctx,int tile) {
    struct Session s={0};
    struct BlockStore store={0};
#if defined(__x86_64__)
    store.tile=tile;
#else
    (void)tile;
#endif
    s.store=&store;
    s.d.err=jpeg_std_error(&s.err);
    s.err.error_exit=failed;
    s.err.emit_message=quiet;
    s.check=check; s.context=ctx; s.error=1;
    s.strip=strip; s.capacity=(uint32_t)(len/(4u*r->w));
    int status=unpack(&s,f,r,dst);
    jpeg_destroy_decompress(&s.d);
    release_blocks(&store);
    return status;
}

int bv_jpeg(const wchar_t *path,const struct Request *r,uint8_t *dst,
            size_t len,Check check,Strip strip,void *ctx) {
    if (!r->eighths || r->eighths>8 || !r->w || !r->h || r->w>65535 || r->h>65535 ||
        !len || len%(4u*r->w) || len>(size_t)r->w*r->h*4 ||
        (!strip && len!=(size_t)r->w*r->h*4)) return 1;
    FILE *f=_wfopen(path,L"rb");
    if (!f) return 1;
    setvbuf(f,NULL,_IONBF,0);
    int tile=0;
#if defined(__x86_64__)
    tile=tile_candidate(r);
#endif
    int status=decode_file(f,r,dst,len,check,strip,ctx,tile);
#if defined(__x86_64__)
    if (tile && status==RETRY_TILE) {
        status=fseek(f,0,SEEK_SET) ? 1 : decode_file(f,r,dst,len,check,strip,ctx,0);
    }
#endif
    fclose(f);
    return status;
}
