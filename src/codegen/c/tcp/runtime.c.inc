
static cerune_tcp_context_v1 *cerune_tcp_context;
static void cerune_tcp_check(uint32_t status, const char *origin) {
    if (status == 0) return;
    fflush(stdout);
    fprintf(stderr, "cerune-tcp-abi-v1 status=%u%s", (unsigned)status, origin);
    exit(1);
}
static cerune_dynamic_array cerune_tcp_execute(uint64_t op, cerune_string name, uint64_t count,
        cerune_dynamic_array send, const cerune_host_site *site, const char *allocation_site, cerune_tcp_result_v1 *result) {
    cerune_tcp_bytes_v1 endpoint = {name.data, name.length};
    int64_t send_length = cerune_array_length(send);
    if (op == CERUNE_TCP_SEND) count = (uint64_t)send_length;
    uint64_t capacity = 0;
    cerune_tcp_check(cerune_tcp_v1_capacity(cerune_tcp_context, op, endpoint, count, &capacity), site->text);
    cerune_dynamic_array bytes = cerune_array_allocate_elements((int64_t)capacity, 8, sizeof(int64_t), allocation_site);
    unsigned char *packed = NULL;
    if (send_length) {
        packed = malloc((size_t)send_length);
        if (!packed) cerune_runtime_fail("allocation-failed", allocation_site);
        for (int64_t i=0; i<send_length; ++i) packed[i]=(unsigned char)((int64_t *)send.owner->data)[i];
    }
    unsigned char *received = bytes.owner ? bytes.owner->data : NULL;
    uint32_t status = cerune_tcp_v1_execute(cerune_tcp_context, op, endpoint, count,
        (cerune_tcp_bytes_v1){packed, (uint64_t)send_length}, (cerune_tcp_origin_v1){site->coords[0], site->coords[1], site->coords[2], site->coords[3]}, received, capacity, result);
    free(packed);
    cerune_tcp_check(status, site->text);
@TRACE@    uint64_t n = (op == CERUNE_TCP_RECEIVE || op == CERUNE_TCP_RECEIVE_EXACT || op == CERUNE_TCP_HTTPS_GET) ? result->transferred : 0;
    if (n > capacity) cerune_tcp_check(1, site->text);
    /* Expand the packed prefix backwards in the already reserved array. */
    for (uint64_t i=n; i>0; --i) ((int64_t *)bytes.owner->data)[i-1] = received[i-1];
    if (bytes.owner) {
        bytes.owner->length = (int64_t)n;
        bytes.owner->initialized = (int64_t)n;
    }
    return bytes;
}
