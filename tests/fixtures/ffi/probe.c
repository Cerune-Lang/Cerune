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
