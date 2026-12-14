#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <wchar.h>
typedef wchar_t cerune_trace_char;
#define CERUNE_TRACE_TEXT(s) L##s
#define cerune_trace_cmp wcscmp
#else
typedef char cerune_trace_char;
#define CERUNE_TRACE_TEXT(s) s
#define cerune_trace_cmp strcmp
#endif

#define CERUNE_TRACE_END(status) "{\"schema\":\"trace-v1\",\"event\":\"end\",\"status\":\"" status "\"}\n"
#define CERUNE_TRACE_ROW "{\"schema\":\"trace-v1\",\"seq\":"
static const cerune_trace_char *cerune_trace_path;
static size_t cerune_trace_events = 4096, cerune_trace_bytes = 1048576;
static const char **cerune_trace_rows;
static size_t cerune_trace_count, cerune_trace_capacity;
static const char *cerune_trace_end = CERUNE_TRACE_END("complete");
static int cerune_trace_incomplete;

static int cerune_trace_database_enabled;
static int cerune_trace_tcp_enabled;
typedef struct cerune_trace_owned_row {
    struct cerune_trace_owned_row *next;
    char text[];
} cerune_trace_owned_row;
static cerune_trace_owned_row *cerune_trace_owned;

static void cerune_trace_allocation_failed(void) {
    cerune_trace_end = CERUNE_TRACE_END("allocation-failed");
    cerune_trace_incomplete = 1;
}

static int cerune_trace_reserve(void) {
    if (!cerune_trace_path || cerune_trace_incomplete) return 0;
    if (cerune_trace_count == cerune_trace_events) {
        cerune_trace_end = CERUNE_TRACE_END("event-limit");
        cerune_trace_incomplete = 1;
        return 0;
    }
    if (cerune_trace_count == cerune_trace_capacity) {
        size_t next = cerune_trace_capacity > SIZE_MAX / 2 ? SIZE_MAX :
            (cerune_trace_capacity ? 2 * cerune_trace_capacity : 16);
        if (next > cerune_trace_events) next = cerune_trace_events;
        int saved_errno = errno;
        const char **rows = next <= SIZE_MAX / sizeof(*rows) ?
            realloc(cerune_trace_rows, next * sizeof(*rows)) : NULL;
        errno = saved_errno;
        if (!rows) {
            cerune_trace_allocation_failed();
            return 0;
        }
        cerune_trace_rows = rows;
        cerune_trace_capacity = next;
    }
    return 1;
}

static void cerune_trace_record(const char *row) {
    if (cerune_trace_reserve()) cerune_trace_rows[cerune_trace_count++] = row;
}

static uint32_t cerune_trace_runtime_row(void *unused, const uint8_t *fields, size_t length) {
    (void)unused;
    if (!cerune_trace_reserve()) return 0;
    int saved_errno = errno;
    cerune_trace_owned_row *row = length <= SIZE_MAX - sizeof(*row) - 2 ?
        malloc(sizeof(*row) + length + 2) : NULL;
    errno = saved_errno;
    if (!row) {
        cerune_trace_allocation_failed();
        return 0;
    }
    /* The shared writer prepends the opening brace, schema and sequence number. */
    memcpy(row->text, fields, length);
    row->text[0] = ',';
    row->text[length] = '\n';
    row->text[length + 1] = '\0';
    row->next = cerune_trace_owned;
    cerune_trace_owned = row;
    cerune_trace_rows[cerune_trace_count++] = row->text;
    return 1;
}

struct cerune_db_context_v1;
typedef uint32_t (*cerune_trace_db_visit)(const struct cerune_db_context_v1 *, void *,
    uint32_t (*)(void *, const uint8_t *, size_t));

static void cerune_trace_database(const struct cerune_db_context_v1 *ctx, cerune_trace_db_visit visit) {
    if (!cerune_trace_database_enabled || !cerune_trace_path || cerune_trace_incomplete) return;
    int saved_errno = errno;
    if (visit(ctx, NULL, cerune_trace_runtime_row)) cerune_trace_allocation_failed();
    errno = saved_errno;
}

struct cerune_tcp_context_v1;
typedef uint32_t (*cerune_trace_tcp_visit)(const struct cerune_tcp_context_v1 *, void *,
    uint32_t (*)(void *, const uint8_t *, size_t));

static void cerune_trace_tcp(const struct cerune_tcp_context_v1 *ctx, cerune_trace_tcp_visit visit) {
    if (!cerune_trace_tcp_enabled || !cerune_trace_path || cerune_trace_incomplete) return;
    int saved_errno = errno;
    if (visit(ctx, NULL, cerune_trace_runtime_row)) cerune_trace_allocation_failed();
    errno = saved_errno;
}

static void cerune_trace_save(void) {
    if (!cerune_trace_path) return;
#ifdef _WIN32
    FILE *f = _wfopen(cerune_trace_path, L"wbx");
#else
    FILE *f = fopen(cerune_trace_path, "wbx");
#endif
    cerune_trace_path = NULL;
    int failed = !f;
    if (f) {
        size_t remaining = cerune_trace_bytes;
        const char *end = cerune_trace_end;
        for (size_t i = 0; i < cerune_trace_count; ++i) {
            char prefix[64];
            int n = snprintf(prefix, sizeof(prefix), CERUNE_TRACE_ROW "%zu", i + 1);
            if (n < 0 || (size_t)n >= sizeof(prefix)) { failed = 1; break; }
            size_t suffix = strlen(cerune_trace_rows[i]);
            size_t reserve = strlen(i + 1 == cerune_trace_count ? end : CERUNE_TRACE_END("byte-limit"));
            if (remaining < reserve || (size_t)n > remaining - reserve ||
                suffix > remaining - reserve - (size_t)n) {
                end = CERUNE_TRACE_END("byte-limit");
                break;
            }
            if (fputs(prefix, f) == EOF || fputs(cerune_trace_rows[i], f) == EOF) { failed = 1; break; }
            remaining -= (size_t)n + suffix;
        }
        if (!failed && fputs(end, f) == EOF) failed = 1;
        if (fclose(f) != 0) failed = 1;
    }
    while (cerune_trace_owned) {
        cerune_trace_owned_row *next = cerune_trace_owned->next;
        free(cerune_trace_owned);
        cerune_trace_owned = next;
    }
    free(cerune_trace_rows);
    if (failed) fputs("cerune: trace-v1: could not save trace file\n", stderr);
}

static int cerune_trace_branch(int taken, const char *yes, const char *no) {
    cerune_trace_record(taken ? yes : no);
    return taken;
}

/* runtime-v1 passes static code and origin strings, including file= for imported sources. */
static void cerune_trace_record_stop(const char *code, const char *origin, const char *operation) {
    if (cerune_trace_path) {
        size_t node, file = 0, start, end;
        if (sscanf(origin, " node=%zu file=%zu bytes=%zu..%zu", &node, &file, &start, &end) == 4 ||
            sscanf(origin, " node=%zu bytes=%zu..%zu", &node, &start, &end) == 3) {
            static char row[256];
            int n = snprintf(row, sizeof(row), ",\"event\":\"stop\",%s%s%s\"code\":\"%s\",\"node\":%zu,\"file\":%zu,\"start\":%zu,\"end\":%zu}\n",
                operation ? "\"operation\":\"" : "", operation ? operation : "", operation ? "\"," : "",
                code, node, file, start, end);
            if (n > 0 && (size_t)n < sizeof(row)) cerune_trace_record(row);
        }
        cerune_trace_save();
    }
}

static void cerune_trace_stop(const char *code, const char *origin) {
    cerune_trace_record_stop(code, origin, NULL);
}
