#ifndef CERUNE_DB_V1_H
#define CERUNE_DB_V1_H
#include <stddef.h>
#include <stdint.h>

/* A span with count zero may have a null pointer. All other spans borrow initialized
   contiguous storage until the call returns. Counts refer to elements, or bytes for bytes_v1. */
typedef struct cerune_db_context_v1 cerune_db_context_v1;
typedef struct { const uint8_t *data; size_t length; } cerune_db_bytes_v1;
/* Tags in order: NULL, signed integer, real, UTF-8 text, blob. */
typedef struct { uint32_t tag; int64_t integer; double real; cerune_db_bytes_v1 bytes; } cerune_db_cell_v1;
typedef struct { const cerune_db_cell_v1 *cells; size_t count; } cerune_db_row_v1;
typedef struct { cerune_db_bytes_v1 sql; cerune_db_row_v1 parameters; } cerune_db_statement_v1;
typedef struct { size_t node, source, start, end; } cerune_db_origin_v1;
/* Labels refer to static UTF-8 bytes. Absent numeric fields contain -1. */
typedef struct {
    uint32_t present;
    cerune_db_bytes_v1 phase, reason, denied;
    int64_t statement, sqlite_code;
} cerune_db_failure_v1;
typedef struct {
    uint32_t transaction; /* not started = 0, committed = 1, rolled back = 2, unknown = 3 */
    cerune_db_failure_v1 failure, rollback_failure;
} cerune_db_outcome_v1;

/* The callback runs once per completed SQL statement while the transaction is open.
   Copy rows before returning. Return 0 for success, 1 for a guest limit, 2 for allocation failure.
   Keep control within the callback and use the context again only after run returns. */
typedef uint32_t (*cerune_db_rows_fn_v1)(void *, size_t index, const cerune_db_row_v1 *, size_t count);
/* Use one live context on one thread at a time. Each open writes to a fresh pointer slot.
   Close each successfully opened context once. Transport status 0 means the outcome is available.
   Status 1 indicates an invalid request/configuration or callback status, and 2 a transport allocation failure.
   SQL and permission failures are returned inside the outcome. A callback failure rolls back any open transaction. */
uint32_t cerune_db_v1_open(cerune_db_bytes_v1 config_json, cerune_db_context_v1 **out);
void cerune_db_v1_close(cerune_db_context_v1 *context);
uint32_t cerune_db_v1_run(cerune_db_context_v1 *, const cerune_db_statement_v1 *, size_t count,
    uint32_t finish, cerune_db_origin_v1, void *, cerune_db_rows_fn_v1, cerune_db_outcome_v1 *);
/* Read the latest redacted report as JSON. The bytes are valid only during the callback. */
typedef void (*cerune_db_report_fn_v1)(void *, cerune_db_bytes_v1);
uint32_t cerune_db_v1_report(const cerune_db_context_v1 *, void *, cerune_db_report_fn_v1);
/* Visit JSON fields for the last completed call, one statement at a time, then its transaction.
   Each pointer is borrowed during the callback. Return zero to stop reading. */
uint32_t cerune_db_v1_trace_rows(const cerune_db_context_v1 *, void *user,
    uint32_t (*record)(void *user, const uint8_t *fields, size_t length));
#endif
