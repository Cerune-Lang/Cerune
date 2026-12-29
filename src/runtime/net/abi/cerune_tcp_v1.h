#ifndef CERUNE_TCP_V1_H
#define CERUNE_TCP_V1_H
#include <stddef.h>
#include <stdint.h>

enum cerune_tcp_operation_v1 {
    CERUNE_TCP_CONNECT = 1, CERUNE_TCP_SEND, CERUNE_TCP_RECEIVE,
    CERUNE_TCP_RECEIVE_EXACT, CERUNE_TCP_DISCONNECT,
    CERUNE_TCP_LISTEN, CERUNE_TCP_ACCEPT, CERUNE_TCP_CLOSE_LISTENER,
    CERUNE_TCP_CONNECT_TLS, CERUNE_TCP_HTTPS_GET,
    CERUNE_TCP_CLAIM, CERUNE_TCP_TRANSFER, CERUNE_TCP_CLOSE
};
typedef struct cerune_tcp_context_v1 cerune_tcp_context_v1;
typedef struct { const uint8_t *data; uint64_t len; } cerune_tcp_bytes_v1;
typedef struct { uint64_t node, source, start, end; } cerune_tcp_origin_v1;
typedef struct {
    uint64_t status, requested, transferred, eof;
} cerune_tcp_result_v1;

typedef struct {
    uint64_t operation, endpoint;
    cerune_tcp_origin_v1 origin;
    cerune_tcp_result_v1 result;
} cerune_tcp_report_v1;

/* Status codes 0..10 are Ok, Unregistered, AlreadyConnected, NotConnected,
   PermissionDenied, ByteLimit, AllocationFailed, ConnectionRefused, TimedOut,
   Transport and NoProgress. An unregistered endpoint has index UINT64_MAX. */
/* ABI calls are serial per context. Buffers belong to the caller, are valid
   for the duration of a call, and do not overlap each other or the context.
   Create returns a fresh context through out. Destroy it once after the last call.
   A null buffer is valid only with length zero. No buffer is retained.
   0 = success, 1 = invalid ABI argument, 2 = invalid config, 3 = wrong target.
   Language outcomes, including timeout and early EOF, return ABI success. */
uint32_t cerune_tcp_v1_create(uint64_t target, cerune_tcp_bytes_v1 config, cerune_tcp_context_v1 **out);
/* These entry points require an archive supporting operations 11..13. */
uint32_t cerune_tcp_v1_create_lease(uint64_t target, cerune_tcp_bytes_v1 config, cerune_tcp_context_v1 **out);
/* Only available in a TLS-enabled archive. Same ownership and status codes. */
uint32_t cerune_tcp_v1_create_tls(uint64_t target, cerune_tcp_bytes_v1 config, cerune_tcp_context_v1 **out);
uint32_t cerune_tcp_v1_create_tls_lease(uint64_t target, cerune_tcp_bytes_v1 config, cerune_tcp_context_v1 **out);
void cerune_tcp_v1_destroy(cerune_tcp_context_v1 *ctx);
/* Operations 1..10 are connect, send, receive, receive_exact, disconnect, listen, accept, close_listener,
   connect_tls and https_get. For https_get the input count limits the body,
   requested returns the HTTP status (0 if unknown), and eof indicates a complete message.
   Operations 11..13 are claim, transfer and close.
   Transfer and close take the previous ticket in count. Claim takes zero.
   Claim and transfer return a new ticket in requested on success, zero on failure.
   Capacity is counted in packed bytes. Querying it performs no socket I/O. */
uint32_t cerune_tcp_v1_capacity(const cerune_tcp_context_v1 *ctx, uint64_t operation,
    cerune_tcp_bytes_v1 name, uint64_t count, uint64_t *capacity);
uint32_t cerune_tcp_v1_execute(cerune_tcp_context_v1 *ctx, uint64_t operation,
    cerune_tcp_bytes_v1 name, uint64_t count, cerune_tcp_bytes_v1 send,
    cerune_tcp_origin_v1 site, uint8_t *receive, uint64_t capacity, cerune_tcp_result_v1 *out);
/* Returns 4 before the first operation. Reading a report performs no socket I/O. */
uint32_t cerune_tcp_v1_last_report(const cerune_tcp_context_v1 *ctx, cerune_tcp_report_v1 *out);
/* Visit the last report's trace-v1 fields once. The bytes are valid during the callback. */
uint32_t cerune_tcp_v1_trace_row(const cerune_tcp_context_v1 *, void *user,
    uint32_t (*record)(void *user, const uint8_t *fields, size_t length));
#endif
