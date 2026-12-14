/* The clock belongs to one invocation of the generated program. */
#include <stdlib.h>
#include <string.h>
#include <inttypes.h>
#ifdef _WIN32
#include <windows.h>
typedef wchar_t cerune_clock_char;
#define CERUNE_CLOCK_EQ(a,b) (wcscmp((a), L##b) == 0)
#else
#include <time.h>
typedef char cerune_clock_char;
#define CERUNE_CLOCK_EQ(a,b) (strcmp((a), (b)) == 0)
#endif

static const cerune_clock_char *cerune_clock_next;
static uint64_t cerune_clock_previous;

/* Validate all readings before user code runs. argv stays live until main returns. */
static int cerune_clock_number(const cerune_clock_char **cursor, uint64_t *out) {
    const cerune_clock_char *p = *cursor;
    if (*p < '0' || *p > '9') return 0;
    uint64_t n = 0;
    do {
        unsigned digit = (unsigned)(*p++ - '0');
        if (n > (UINT64_MAX - digit) / 10) return 0;
        n = n * 10 + digit;
    } while (*p >= '0' && *p <= '9');
    if (*p && (*p != ',' || !p[1])) return 0;
    *cursor = *p ? p + 1 : p;
    *out = n;
    return 1;
}
static int cerune_clock_replay(const cerune_clock_char *values) {
    if (cerune_clock_next || !*values) return 0;
    const cerune_clock_char *p = values;
    uint64_t last = 0, n;
    for (unsigned i = 0; *p; ++i) {
        if (i == 10000 || !cerune_clock_number(&p, &n) || (!i && n) || n < last) return 0;
        last = n;
    }
    cerune_clock_next = values;
    return 1;
}

#define CERUNE_NS UINT64_C(1000000000)
static const char *cerune_clock_elapsed(uint64_t *out) {
    if (cerune_clock_next)
        return cerune_clock_number(&cerune_clock_next, out) ? NULL : "clock-samples-exhausted";
    static int started;
    uint64_t seconds, fraction;
#ifdef _WIN32
    static LARGE_INTEGER start, frequency;
    LARGE_INTEGER now;
    if (!started && (!QueryPerformanceFrequency(&frequency) || frequency.QuadPart <= 0))
        return "clock-unavailable";
    if (!QueryPerformanceCounter(&now)) return "clock-unavailable";
    if (!started) start = now;
    if (now.QuadPart < start.QuadPart) return "clock-reversed";
    uint64_t ticks = (uint64_t)now.QuadPart - (uint64_t)start.QuadPart;
    uint64_t hz = (uint64_t)frequency.QuadPart;
    if (ticks % hz > UINT64_MAX / CERUNE_NS) return "clock-out-of-range";
    seconds = ticks / hz;
    fraction = (ticks % hz) * CERUNE_NS / hz;
#else
    static struct timespec start;
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now)) return "clock-unavailable";
    if (!started) start = now;
    if (now.tv_sec < start.tv_sec ||
        (now.tv_sec == start.tv_sec && now.tv_nsec < start.tv_nsec)) return "clock-reversed";
    seconds = (uint64_t)now.tv_sec - (uint64_t)start.tv_sec;
    long nanos = now.tv_nsec - start.tv_nsec;
    if (nanos < 0) { --seconds; nanos += 1000000000L; }
    fraction = (uint64_t)nanos;
#endif
    started = 1;
    if (seconds > (UINT64_MAX - fraction) / CERUNE_NS) return "clock-out-of-range";
    *out = seconds * CERUNE_NS + fraction;
    return NULL;
}

/* site = NodeId, SourceId, first byte, byte after the expression. */
uint64_t cerune_clock_v1_read(const uint64_t *caller, const uint64_t *fallback) {
    const uint64_t *site = caller ? caller : fallback;
    uint64_t ns;
    const char *code = cerune_clock_elapsed(&ns);
    if (!code && ns < cerune_clock_previous) code = "clock-reversed";
    if (code) {
        char origin[144];
        if (site[1])
            snprintf(origin, sizeof origin, " node=%" PRIu64 " file=%" PRIu64 " bytes=%" PRIu64 "..%" PRIu64 "\n",
                     site[0], site[1], site[2], site[3]);
        else
            snprintf(origin, sizeof origin, " node=%" PRIu64 " bytes=%" PRIu64 "..%" PRIu64 "\n",
                     site[0], site[2], site[3]);
        fflush(stdout);
        fprintf(stderr, "cerune: runtime-v1 code=%s%s", code, origin);
        fflush(stderr);
#ifdef CERUNE_CLOCK_TRACE
        cerune_trace_stop(code, origin);
#endif
        _Exit(1);
    }
    cerune_clock_previous = ns;
#ifdef CERUNE_CLOCK_TRACE
    if (cerune_trace_path && !cerune_trace_incomplete) {
        char row[256];
        int n = snprintf(row, sizeof row, "{\"event\":\"clock\",\"ns\":%" PRIu64
            ",\"node\":%" PRIu64 ",\"file\":%" PRIu64 ",\"start\":%" PRIu64 ",\"end\":%" PRIu64 "}",
            ns, site[0], site[1], site[2], site[3]);
        if (n > 0 && (size_t)n < sizeof row)
            cerune_trace_runtime_row(NULL, (const uint8_t *)row, (size_t)n);
        else cerune_trace_allocation_failed();
    }
#endif
    return ns;
}
