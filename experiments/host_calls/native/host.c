#include "demo.h"
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    double sum = 0;
    if (cerune_checked_add(1.25, 2.5, &sum) || sum != 3.75) return 1;
    printf("add = %.2f\n", sum);

    /* A failed call keeps the previous output and returns a diagnostic. */
    int32_t difference = 10;
    const char *failure = cerune_checked_contrast(INT32_MIN, 1, &difference);
    if (!failure || !strstr(failure, "code=integer-overflow") || difference != 10) return 2;
    fputs(failure, stdout);
    printf("unchanged = %" PRId32 "\n", difference);

    if (cerune_checked_contrast(85, 100, &difference) || difference != -15) return 3;
    printf("contrast = %" PRId32 "\n", difference);
    return 0;
}
