/* Each input cursor has its own libjpeg state. Single-component scans
 * write separate planes, but successive scans of one component must
 * retain file order. Join both groups before any interleaved scan. */
struct ScanWork {
    PTP_POOL pool;
    PTP_WORK task;
    struct Scan *begin, *end;
    int last, ok;
};

static int consume_scan(struct Scan *r,int last) {
    if (jpeg_consume_input(&r->d)!=(last ? JPEG_SCAN_COMPLETED : JPEG_ROW_COMPLETED))
        return 0;
    if (!last) return 1;
    const uint8_t *cursor=r->d.src->next_input_byte;
    return cursor==r->end+(r->d.unread_marker ? 2 : 0);
}

/* A codec error must never jump across threads or past the join. */
static int guarded_scan(struct Scan *r,int last) {
    jmp_buf trap;
    if (setjmp(trap)) {
        r->trap=NULL;
        return 0;
    }
    r->trap=&trap;
    int ok=consume_scan(r,last);
    r->trap=NULL;
    return ok;
}

enum { SCAN_PRIMARY, SCAN_SECONDARY, SCAN_SHARED };

static int run_group(const struct ScanWork *work,int group) {
    for (struct Scan *r=work->begin; r<work->end; ++r)
        if (r->group==group && !guarded_scan(r,work->last)) return 0;
    return 1;
}

static void CALLBACK secondary(PTP_CALLBACK_INSTANCE instance,void *context,PTP_WORK task) {
    struct ScanWork *work=context;
    (void)instance;
    (void)task;
    work->ok=run_group(work,SCAN_SECONDARY);
}

static void prepare_work(struct ScanWork *work,struct Scan *scans,unsigned count) {
    /* Only count entropy bytes. Embedded thumbnails and comments don't
     * make splitting a small decode between two cores worthwhile. */
    size_t bytes[2]={0};
    for (unsigned i=0; i<count; ++i) {
        struct Scan *r=scans+i;
        if (r->d.comps_in_scan==1) {
            r->group=r->d.cur_comp_info[0]->component_index==0 ? SCAN_PRIMARY : SCAN_SECONDARY;
            bytes[r->group]+=(size_t)(r->end-r->begin);
        } else {
            r->group=SCAN_SHARED;
        }
    }
    if (!bytes[0] || !bytes[1] || bytes[0]+bytes[1]<(3u<<20)) return;
    /* One temporary helper, only for this image. A missing pool or work
     * item leaves the serial path available with the same cursors. */
    work->pool=CreateThreadpool(NULL);
    if (!work->pool) return;
    SetThreadpoolThreadMaximum(work->pool,1);
    TP_CALLBACK_ENVIRON env;
    InitializeThreadpoolEnvironment(&env);
    SetThreadpoolCallbackPool(&env,work->pool);
    work->task=CreateThreadpoolWork(secondary,work,&env);
    DestroyThreadpoolEnvironment(&env);
}

static int parallel_scans(struct ScanWork *work,struct Scan *r,unsigned count,int last) {
    struct Scan *end=r+count;
    work->last=last;
    while (r<end) {
        work->begin=r;
        while (r<end && r->group!=SCAN_SHARED) ++r;
        work->end=r;
        if (work->begin<r) {
            SubmitThreadpoolWork(work->task);
            int ok=run_group(work,SCAN_PRIMARY);
            WaitForThreadpoolWorkCallbacks(work->task,FALSE);
            if (!ok || !work->ok) return 0;
        }
        if (r<end && !consume_scan(r++,last)) return 0;
    }
    return 1;
}
