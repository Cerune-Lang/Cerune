/* Inputs for the two SASHIMI-generated functions. The public SQLite ABI is in cerune_db_v1.h. */
#include "cerune_db_v1.h"
#include <stddef.h>

typedef struct {
    cerune_db_context_v1 *context;
    const cerune_db_statement_v1 *statements;
    size_t count;
    uint64_t finish;
    const cerune_db_origin_v1 *origin;
    void *user;
    cerune_db_rows_fn_v1 receive;
    cerune_db_outcome_v1 *out;
} native_db_call;

_Static_assert(sizeof(native_db_call) == 64, "eight x86-64 argument slots");
_Static_assert(offsetof(native_db_call, origin) == 32, "origin pointer offset");
_Static_assert(sizeof(cerune_db_origin_v1) == 32, "origin copy size");
extern uint32_t cerune_native_db_open(const uint8_t *, size_t, cerune_db_context_v1 **);
extern uint32_t cerune_native_db_run(const native_db_call *);

static uint32_t native_open(cerune_db_bytes_v1 bytes, cerune_db_context_v1 **out) {
    return cerune_native_db_open(bytes.data, bytes.length, out);
}
static uint32_t native_run(cerune_db_context_v1 *context, const cerune_db_statement_v1 *statements,
    size_t count, uint32_t finish, cerune_db_origin_v1 origin, void *user,
    cerune_db_rows_fn_v1 receive, cerune_db_outcome_v1 *out) {
    const native_db_call call = {context, statements, count, finish, &origin, user, receive, out};
    return cerune_native_db_run(&call);
}
#define cerune_db_v1_open native_open
#define cerune_db_v1_run native_run
