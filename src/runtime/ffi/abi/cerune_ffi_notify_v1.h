#ifndef CERUNE_FFI_NOTIFY_V1_H
#define CERUNE_FFI_NOTIFY_V1_H
#include <stdint.h>

/* Pass the supplied token unchanged. Each accepted value is copied once.
 * Stop all producer threads before unloading the adapter or the host.
 * The callback locks a mutex. Never call it from a signal handler. */
typedef int32_t (*cerune_notify_v1)(uint64_t token, int64_t value);
enum {
    CERUNE_NOTIFY_ACCEPTED = 0,
    CERUNE_NOTIFY_CLOSED = 1,
    CERUNE_NOTIFY_FULL = 2,
    CERUNE_NOTIFY_EXHAUSTED = 3
};

#endif
