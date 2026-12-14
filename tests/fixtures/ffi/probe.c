#include <stdint.h>
#ifdef _WIN32
#define API __declspec(dllexport)
#else
#define API __attribute__((visibility("default")))
#endif

static uint64_t calls;
API uint64_t count_calls(void) { return calls; }
API void mark(void) { calls++; }
API double mixed(int8_t a, uint16_t b, int32_t c, uint64_t d, float e, double f) {
    calls++;
    return a + (double)b + c + (double)d + e + f;
}

#define ECHO(tag, type) API type echo_##tag(type value) { calls++; return value; }
ECHO(i8, int8_t)
ECHO(u8, uint8_t)
ECHO(i16, int16_t)
ECHO(u16, uint16_t)
ECHO(i32, int32_t)
ECHO(u32, uint32_t)
ECHO(i64, int64_t)
ECHO(u64, uint64_t)
ECHO(f32, float)
ECHO(f64, double)

#include <stdlib.h>
#include <string.h>
#include "../../../src/runtime/ffi/abi/cerune_ffi_bytes_v1.h"

static uint64_t releases;
API uint64_t count_releases(void) { return releases; }
API int32_t release_output(uint8_t *bytes) {
    releases++;
    free(bytes);
    return 0;
}
API int32_t release_error(uint8_t *bytes) {
    release_output(bytes);
    return -9;
}

API int32_t copy_buffer(const char *context, const uint8_t *input, uint64_t length,
                        uint8_t *output, uint64_t capacity, uint64_t *processed, uint64_t *written) {
    calls++;
    uint64_t n = length < capacity ? length : capacity;
    if (!strcmp(context, "partial") && n > 2) n = 2;
    if (n) memcpy(output, input, (size_t)n);
    *processed = !strcmp(context, "overread") ? length + 1 : n;
    *written = !strcmp(context, "overrun") ? capacity + 1 : n;
    return n == length ? 0 : -7;
}

API int32_t copy_owned(const char *context, const uint8_t *input, uint64_t length,
                       uint8_t **output, uint64_t capacity, uint64_t *processed, uint64_t *written) {
    if (!strcmp(context, "missing")) {
        calls++;
        *output = NULL;
        *processed = *written = 1;
        return 0;
    }
    *output = malloc(capacity ? (size_t)capacity : 1);
    if (!*output) {
        calls++;
        *processed = *written = 0;
        return -2;
    }
    return copy_buffer(context, input, length, *output, capacity, processed, written);
}

#include "../../../src/runtime/ffi/abi/cerune_ffi_notify_v1.h"

static cerune_notify_v1 notify;
static uint64_t subscription;

API void subscribe(cerune_notify_v1 callback, uint64_t token) {
    notify = callback;
    subscription = token;
}
API int32_t press(int64_t value) {
    calls++;
    return notify ? notify(subscription, value) : CERUNE_NOTIFY_CLOSED;
}
API int32_t press_twice_and_close(void) {
    if (press(1) != CERUNE_NOTIFY_ACCEPTED) return -1;
    if (press(1) != CERUNE_NOTIFY_ACCEPTED) return -2;
    return press(0);
}
API void unsubscribe(void) {
    notify = NULL;
    subscription = 0;
}
