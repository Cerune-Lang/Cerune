#ifndef CERUNE_FFI_BYTES_V1_H
#define CERUNE_FFI_BYTES_V1_H
#include <stdint.h>

/* The trusted host supplies context as a NUL-terminated UTF-8 string.
 * All borrowed pointers expire at return. Initialize both counts even
 * on partial failure. A nonzero return code is an adapter error. */
typedef int32_t (*cerune_buffer_v1)(
    const char *context, const uint8_t *input, uint64_t length,
    uint8_t *output, uint64_t capacity, uint64_t *processed, uint64_t *written);

/* A non-null *output transfers ownership even after failure or for zero
 * bytes. The buffer remains readable until the matching release call. */
typedef int32_t (*cerune_owned_v1)(
    const char *context, const uint8_t *input, uint64_t length,
    uint8_t **output, uint64_t capacity, uint64_t *processed, uint64_t *written);

/* Called exactly once per transferred pointer. Consume ownership even
 * on error. The host records the status and never retries the release. */
typedef int32_t (*cerune_release_v1)(uint8_t *output);

#endif
