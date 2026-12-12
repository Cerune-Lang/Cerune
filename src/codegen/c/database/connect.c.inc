static void cerune_db_connect(CERUNE_PATH path) {
#ifdef _WIN32
    FILE *f = _wfopen(path, L"rb");
#else
    FILE *f = fopen(path, "rb");
#endif
    if (!f) { fputs("db-config-v1: cannot read configuration\n",stderr); exit(1); }
    unsigned char *bytes = malloc(65537);
    if (!bytes) { fclose(f); fputs("db-config-v1: allocation failed\n",stderr); exit(1); }
    size_t n = fread(bytes,1,65537,f);
    int failed = ferror(f);
    if (fclose(f)) failed=1;
    if (!failed && n<=65536) failed = cerune_db_v1_open((cerune_db_bytes_v1){bytes,n}, &cerune_database);
    free(bytes);
    if (failed || n>65536) { fputs("db-config-v1: invalid configuration or inaccessible database\n",stderr); exit(1); }
}
