/* A cropped zoom has no preview. Consume the interleaved DC scan
 * without running the IDCT, then reuse the same scan cursors as fit.
 * Retry a conventional read only before a single output row escapes. */
enum { RETRY_TILE=5 };

static int tile_candidate(const struct Request *r) {
    if (!r->progressive || r->preview || (uint64_t)r->iw*r->ih<6000000) return 0;
    return r->x || r->y || r->w<((uint64_t)r->iw*r->eighths+7)/8 ||
           r->h<((uint64_t)r->ih*r->eighths+7)/8;
}

static int begin_tile(struct Session *s) {
    j_decompress_ptr d=&s->d;
    int state;
    do {
        if ((d->input_iMCU_row&7)==0 && s->check(s->context,0)) return 2;
        state=jpeg_consume_input(d);
        if (state!=JPEG_ROW_COMPLETED && state!=JPEG_SCAN_COMPLETED) return RETRY_TILE;
    } while (state!=JPEG_SCAN_COMPLETED);
    s->store->preview=0;
    if (!start_scans(s)) return RETRY_TILE;
    /* Keep libjpeg's default block smoothing for partial progressions. */
    const struct Scans *set=s->store->scans;
    for (unsigned i=0; i<s->store->count; i++)
        for (int k=0; k<DCTSIZE2; k++)
            if (set->bits[i][k]!=0) return RETRY_TILE;
    if (jpeg_consume_input(d)!=JPEG_REACHED_SOS || d->input_scan_number!=2 ||
        !jpeg_start_output(d,1)) return 1;
    s->store->final_pass=1;
    return 0;
}

static int end_tile(struct Session *s) {
    /* Validate the remaining entropy without rendering the cropped tail. */
    struct Scans *set=s->store->scans;
    while (set->next<s->d.total_iMCU_rows)
        if (!advance_scans(s,set->next)) return s->error;
    return !jpeg_finish_output(&s->d) || s->err.num_warnings;
}
