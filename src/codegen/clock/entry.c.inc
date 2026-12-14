/* Forward the remaining settings to the existing file, TCP, process or DB entry. */
static int cerune_clock_configure(int *argc, cerune_clock_char **argv) {
    if (*argc < 2 || !CERUNE_CLOCK_EQ(argv[1], "--cerune-runtime-v1")) return 1;
    int kept = 2, i = 2;
    while (i < *argc && !CERUNE_CLOCK_EQ(argv[i], "--")) {
        if (i + 1 >= *argc || !argv[i+1][0] || (argv[i+1][0] == '-' && argv[i+1][1] == '-'))
            return 0;
        if (CERUNE_CLOCK_EQ(argv[i], "--clock-samples-ns")) {
            if (!cerune_clock_replay(argv[i+1])) return 0;
        } else {
            if (!CERUNE_CLOCK_OTHER_SETTINGS) return 0;
            argv[kept++] = argv[i];
            argv[kept++] = argv[i+1];
        }
        i += 2;
    }
    if (i == *argc) return 0;
    if (CERUNE_CLOCK_OTHER_SETTINGS) argv[kept++] = argv[i];
    else kept = 1;
    while (++i < *argc) argv[kept++] = argv[i];
    argv[kept] = NULL;
    *argc = kept;
    return 1;
}
#ifdef _WIN32
int wmain(int argc, wchar_t **argv) {
#else
int main(int argc, char **argv) {
#endif
    if (!cerune_clock_configure(&argc, argv)) {
        fputs("cerune: clock-v1: invalid runtime configuration\n", stderr);
        return 1;
    }
    return CERUNE_PROGRAM_ENTRY;
}
