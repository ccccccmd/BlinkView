/* libjpeg-turbo checks for 512 remaining bytes per block before taking
 * the sequential Huffman fast path. For a 4:2:0 MCU that is 3072 bytes.
 * Buffer in the source manager itself so the decoder sees the whole read. */
struct FileSource {
    struct jpeg_source_mgr src;
    FILE *file;
    JOCTET buffer[64*1024];
};

static boolean refill(j_decompress_ptr d) {
    struct FileSource *input=(struct FileSource *)d->src;
    size_t n=fread(input->buffer,1,sizeof(input->buffer),input->file);
    if (!n) failed((j_common_ptr)d);
    input->src.next_input_byte=input->buffer;
    input->src.bytes_in_buffer=n;
    return TRUE;
}

static void skip_input(j_decompress_ptr d, long bytes) {
    if (bytes<=0) return;
    size_t n=(size_t)bytes;
    while (n>d->src->bytes_in_buffer) {
        n-=d->src->bytes_in_buffer;
        d->src->fill_input_buffer(d);
    }
    d->src->next_input_byte+=n;
    d->src->bytes_in_buffer-=n;
}

static void noop_source(j_decompress_ptr d) { (void)d; }

static void file_source(j_decompress_ptr d, FILE *file) {
    struct FileSource *input=workspace((j_common_ptr)d,sizeof(*input));
    input->file=file;
    input->src=(struct jpeg_source_mgr){
        NULL,0,noop_source,refill,skip_input,jpeg_resync_to_restart,noop_source
    };
    d->src=&input->src;
}

#if defined(__x86_64__)
/* Between iMCU rows libjpeg has returned ownership of the bytes to
 * the source manager. Keep enough lookahead for sequential Huffman. */
static void top_up(j_decompress_ptr d) {
    if (d->src->fill_input_buffer!=refill || d->progressive_mode ||
        d->src->bytes_in_buffer>16*1024) return;
    struct FileSource *in=(struct FileSource *)d->src;
    size_t left=in->src.bytes_in_buffer;
    if (feof(in->file) || ferror(in->file)) return;
    if (left) memmove(in->buffer,in->src.next_input_byte,left);
    in->src.next_input_byte=in->buffer;
    in->src.bytes_in_buffer+=fread(in->buffer+left,1,sizeof(in->buffer)-left,in->file);
}
#endif
