//! Parse the leading runtime marker and leave the remaining arguments for the program.
use std::fmt::Write;
pub(super) fn emit(
    files: bool,
    process: bool,
    tcp: bool,
    database: bool,
    tcp_lease: bool,
) -> String {
    let mut declarations = String::new();
    let mut settings = String::new();
    for (enabled, flag, var) in [
        (files, "file-root", "root"),
        (process, "process-config", "config"),
        (tcp, "tcp-config", "tcp_config"),
        (database, "db-config", "db_config"),
    ] {
        if enabled {
            writeln!(declarations, "CERUNE_PATH {var} = NULL;").unwrap();
            writeln!(
                settings,
                "if (!CERUNE_ARG_CMP(argv[start],CERUNE_ARG_TEXT(\"--{flag}\"))) slot=&{var};"
            )
            .unwrap();
        }
    }
    let parse = PARSE
        .replace("@DECLARATIONS@", &declarations)
        .replace("@SETTINGS@", &settings)
        .replace(
            "@DOMAIN@",
            if process {
                "process"
            } else if database {
                "db"
            } else {
                "tcp"
            },
        );
    let mut run = String::new();
    let mut support = CONFIG.to_owned();
    if process {
        support.push_str(PROCESS);
        run.push_str("    cerune_process_connect(config);\n");
    }
    if tcp {
        let create = if tcp_lease {
            "cerune_tcp_v1_create_lease"
        } else {
            "cerune_tcp_v1_create"
        };
        support.push_str(&TCP.replace("@TCP_CREATE@", create));
        run.push_str("    cerune_tcp_connect(tcp_config);\n");
    }
    if files {
        run.push_str("    if (root) cerune_file_connect(root);\n")
    }
    if database {
        support.push_str(include_str!("database/connect.c.inc"));
        run.push_str("    if (db_config) cerune_db_connect(db_config);\n");
    }
    run.push_str("    int result = cerune_program();\n");
    if files {
        run.push_str("    cerune_file_disconnect();\n")
    }
    if database {
        run.push_str("    cerune_db_v1_close(cerune_database);\n");
    }
    if tcp {
        run.push_str("    cerune_tcp_v1_destroy(cerune_tcp_context);\n")
    }
    if process {
        run.push_str("    cerune_process_check(cerune_process_v1_destroy(&cerune_process_context_value),0,\" startup\");\n")
    }
    support.push_str(
        &super::arguments::ENTRY
            .replace(
                "    size_t count = argc > 0 ? (size_t)(argc - 1) : 0;",
                &parse,
            )
            .replace("argv[i + 1]", "argv[i + start]")
            .replace("    int result = cerune_program();", &run),
    );
    support
}
const CONFIG: &str = r#"
static void cerune_startup_failed(const char *domain, const char *code) {
    fprintf(stderr,"cerune-%s-startup-v1 code=%s\n",domain,code);
    exit(1);
}
#ifdef _WIN32
typedef wchar_t *CERUNE_PATH;
#else
typedef char *CERUNE_PATH;
#endif
static unsigned char *cerune_load_config(CERUNE_PATH path, size_t limit, size_t *length, const char *domain) {
    if (!path) return NULL;
#ifdef _WIN32
    FILE *file=_wfopen(path,L"rb");
#else
    FILE *file=fopen(path,"rb");
#endif
    if (!file) cerune_startup_failed(domain,"open-config");
    unsigned char *bytes=malloc(limit+1);
    if (!bytes) { fclose(file); cerune_startup_failed(domain,"allocation-failed"); }
    *length=fread(bytes,1,limit+1,file);
    int failed=ferror(file);
    if (fclose(file)) failed=1;
    if (failed) { free(bytes); cerune_startup_failed(domain,"read-config"); }
    if (*length>limit) { free(bytes); cerune_startup_failed(domain,"config-too-large"); }
    if (!*length) { free(bytes); cerune_startup_failed(domain,"invalid-config"); }
    return bytes;
}
"#;
const PROCESS: &str = r#"
static void cerune_process_connect(CERUNE_PATH path) {
    size_t length=0;
    unsigned char *bytes=cerune_load_config(path,1048576,&length,"process");
    uint32_t status=cerune_process_v1_create(1,CERUNE_PROCESS_TARGET,
        (cerune_process_bytes){bytes,length},&cerune_process_context_value);
    free(bytes);
    cerune_process_check(status,0," startup");
}
"#;
const TCP: &str = r#"
static void cerune_tcp_connect(CERUNE_PATH path) {
    size_t length=0;
    unsigned char *bytes=cerune_load_config(path,65536,&length,"tcp");
    uint32_t status=@TCP_CREATE@(CERUNE_TCP_TARGET,
        (cerune_tcp_bytes_v1){bytes,length},&cerune_tcp_context);
    free(bytes);
    if (status==2) cerune_startup_failed("tcp","invalid-config");
    cerune_tcp_check(status," startup\n");
}
"#;
const PARSE: &str = r#"
#ifdef _WIN32
#define CERUNE_ARG_TEXT(s) L##s
#define CERUNE_ARG_CMP wcscmp
#else
#define CERUNE_ARG_TEXT(s) s
#define CERUNE_ARG_CMP strcmp
#endif
    @DECLARATIONS@
    int start=1;
    if (argc>1 && !CERUNE_ARG_CMP(argv[1],CERUNE_ARG_TEXT("--cerune-runtime-v1"))) {
        start=2;
        while (start<argc && CERUNE_ARG_CMP(argv[start],CERUNE_ARG_TEXT("--"))) {
            CERUNE_PATH *slot=NULL;
            @SETTINGS@
            if (!slot) cerune_startup_failed("@DOMAIN@", "unknown-setting");
            if (*slot) cerune_startup_failed("@DOMAIN@", "duplicate-setting");
            if (++start>=argc || !argv[start][0] || (argv[start][0]=='-' && argv[start][1]=='-'))
                cerune_startup_failed("@DOMAIN@", "missing-value");
            *slot=argv[start++];
        }
        if (start>=argc) cerune_startup_failed("@DOMAIN@", "missing-delimiter");
        ++start;
    }
    size_t count=argc>start ? (size_t)(argc-start) : 0;
#undef CERUNE_ARG_TEXT
#undef CERUNE_ARG_CMP
"#;
