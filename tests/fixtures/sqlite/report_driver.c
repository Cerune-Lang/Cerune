/* The C and QBE callers receive the same config and return one JSON report per line. */
#include <stdint.h>
#include <stdio.h>

extern int observe(const uint8_t *, size_t);

void write_report(const uint8_t *data, size_t length) {
    fwrite(data, 1, length, stdout);
    fputc('\n', stdout);
}

int main(void) {
    uint8_t json[65537];
    size_t length = fread(json, 1, sizeof(json), stdin);
    if (ferror(stdin) || length == sizeof(json)) return 1;
    return observe(json, length);
}
