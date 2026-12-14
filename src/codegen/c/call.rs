use super::ir::Origin;
use std::{fmt::Write, num::NonZeroU32};

pub(super) fn enter(function: usize, origin: Option<Origin>, out: &mut String) {
    write!(out, "cerune_call_enter({function}ULL, ").unwrap();
    if let Some(origin) = origin {
        super::failure::literal(origin, out);
    } else {
        out.push_str("\" origin=host\\n\"");
    }
    out.push(')');
}
pub(super) fn support(limit: NonZeroU32, trace: bool) -> String {
    let record = if trace {
        "        cerune_trace_record_stop(\"depth-limit\", origin, \"call\");\n"
    } else {
        ""
    };
    let body = SUPPORT.replace("$TRACE_DEPTH\n", record);
    format!(
        "/* Explicit source-call depth limit: {limit}; not a physical stack guarantee. */\n#define CERUNE_CALL_LIMIT {limit}U\n{body}"
    )
}
const SUPPORT: &str = r#"
typedef struct { uint64_t function; const char *origin; } cerune_call_frame;
static cerune_call_frame *cerune_call_frames = NULL;
static size_t cerune_call_depth = 0, cerune_call_capacity = 0;
static void cerune_call_enter(uint64_t function, const char *origin) {
    if (cerune_call_depth >= CERUNE_CALL_LIMIT) {
        fflush(stdout);
$TRACE_DEPTH
        fprintf(stderr, "call-v1 reason=depth-limit limit=%u function=%llu%s",
            (unsigned)CERUNE_CALL_LIMIT, (unsigned long long)function, origin);
        for (size_t i = 0; i < cerune_call_depth; ++i) {
            fprintf(stderr, "call-v1 frame=%llu function=%llu%s", (unsigned long long)i,
                (unsigned long long)cerune_call_frames[i].function, cerune_call_frames[i].origin);
        }
        fflush(stderr);
        _Exit(1);
    }
    if (cerune_call_depth == cerune_call_capacity) {
        uint64_t next = cerune_call_capacity ? (uint64_t)cerune_call_capacity * 2 : 8;
        if (next > CERUNE_CALL_LIMIT) next = CERUNE_CALL_LIMIT;
        if (next > SIZE_MAX / sizeof(cerune_call_frame)) cerune_runtime_fail("allocation-failed", origin);
        cerune_call_frame *frames = (cerune_call_frame *)realloc(cerune_call_frames, (size_t)next * sizeof(cerune_call_frame));
        if (!frames) cerune_runtime_fail("allocation-failed", origin);
        cerune_call_frames = frames;
        cerune_call_capacity = (size_t)next;
    }
    cerune_call_frames[cerune_call_depth++] = (cerune_call_frame){function, origin};
}
static void cerune_call_leave(void) { --cerune_call_depth; }
static void cerune_call_finish(void) {
    free(cerune_call_frames);
    cerune_call_frames = NULL;
    cerune_call_capacity = 0;
}

"#;
