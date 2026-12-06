use super::{EXAMPLE, Reply, echo_exchange};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn checked(cmd: &mut Command) -> Output {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
#[ignore = "requires an explicit target, Clang and a tcp-c-abi static library"]
fn c_client_links_and_matches_the_interpreted_exchange() {
    let target = env::var("CERUNE_TEST_TCP_TARGET").unwrap();
    let windows = match target.as_str() {
        "x86_64-unknown-linux-gnu" => false,
        "x86_64-pc-windows-msvc" => true,
        _ => panic!("unsupported test target {target}"),
    };
    let clang = env::var_os("CERUNE_TEST_TCP_CLANG").unwrap();
    let archive = PathBuf::from(env::var_os("CERUNE_TEST_TCP_RUNTIME").unwrap())
        .canonicalize()
        .unwrap();
    let libs = if windows {
        &[
            "-lkernel32",
            "-lntdll",
            "-luserenv",
            "-lws2_32",
            "-ldbghelp",
            "-ladvapi32",
            "-lbcrypt",
        ][..]
    } else {
        &[
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ]
    };
    let dir = tempfile::tempdir().unwrap();
    let executable = dir.path().join(if windows { "echo.exe" } else { "echo" });
    let c = dir.path().join("echo.c");
    let link = |source: &Path, exe: &Path| {
        checked(
            Command::new(&clang)
                .args([
                    "-target",
                    &target,
                    "-std=c11",
                    "-Werror",
                    "-D_CRT_SECURE_NO_WARNINGS",
                ])
                .arg(source)
                .arg(&archive)
                .args(libs)
                .arg("-o")
                .arg(exe),
        );
    };
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(["emit-c", EXAMPLE, "--target", &target, "-o"])
            .arg(&c),
    );
    // Read the last operation before the generated entry closes its context.
    let text = fs::read_to_string(&c).unwrap();
    let compilation = cerune_lang::modules::load(Path::new(EXAMPLE)).unwrap();
    let bytecode = cerune_lang::bytecode::lower(&compilation.to_ir().unwrap()).unwrap();
    let disconnect = "tcp::disconnect(\"echo\")";
    let (node, span) = bytecode
        .instructions
        .iter().chain(bytecode.functions.iter().flat_map(|f|&f.instructions))
        .find_map(|i| match i.origin {
            cerune_lang::bytecode::InstructionOrigin::Source { node_id, span }
                if matches!(i.kind, cerune_lang::bytecode::InstructionKind::Call { function_id,.. } if bytecode.functions[function_id].lowering.is_none())
                    && compilation.sources.slice(span) == Some(disconnect) =>
            {
                Some((node_id.0, span))
            }
            _ => None,
        })
        .expect("disconnect call in the example's bytecode");

    let close = "    cerune_tcp_v1_destroy(cerune_tcp_context);";
    assert_eq!(text.matches(close).count(), 1);
    let probe = format!(
        "    cerune_tcp_report_v1 r;\n    if (cerune_tcp_v1_last_report(cerune_tcp_context,&r) || cerune_array_live_bytes) return 96;\n    if (argc>1 && (r.operation!=CERUNE_TCP_DISCONNECT || r.endpoint!=0 || r.result.status!=0 || r.origin.node!={node} || r.origin.source!={source_id} || r.origin.start!={start} || r.origin.end!={end})) {{ fprintf(stderr, \"TCP report op=%llu node=%llu (expected {node}) source=%llu start=%llu end=%llu\\n\",(unsigned long long)r.operation,(unsigned long long)r.origin.node,(unsigned long long)r.origin.source,(unsigned long long)r.origin.start,(unsigned long long)r.origin.end); return 97; }}\n{close}",
        start = span.start(),
        end = span.end(),
        source_id = span.source_id().index()
    );
    fs::write(&c, text.replace(close, &probe)).unwrap();
    link(&c, &executable);
    for reply in [Reply::Complete, Reply::EarlyEof, Reply::Timeout] {
        echo_exchange(Command::new(&executable).arg("--cerune-runtime-v1"), reply);
    }
    assert_eq!(
        checked(&mut Command::new(&executable)).stdout,
        b"Unregistered{}\n"
    );
    for args in [
        &["--cerune-runtime-v1", "--tcp-config", "--"][..],
        &[
            "--cerune-runtime-v1",
            "--tcp-config",
            "one",
            "--tcp-config",
            "two",
            "--",
        ],
    ] {
        let out = Command::new(&executable).args(args).output().unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("cerune-tcp-startup-v1")
        );
    }
    // A two-byte receive needs 16 logical array bytes. With only 15,
    // all routes must stop before consuming input from the peer.
    let entry = dir.path().join("budget.ceru");
    fs::write(
        &entry,
        r#"import "std:net::tcp" as tcp;
print("before");
opened: = tcp::connect("echo");
print(opened.status);
result: = tcp::receive_exact("echo", 2u64);
print(result.status);
"#,
    )
    .unwrap();
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg("emit-c")
            .arg(&entry)
            .args(["--target", &target, "--array-heap-limit", "15", "-o"])
            .arg(&c),
    );
    link(&c, &executable);
    let mut expected = None;
    for route in ["run", "run-mir", "ssa", "run-vm", "c"] {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let config = dir.path().join("budget.json");
        fs::write(
            &config,
            serde_json::to_vec(&serde_json::json!({
                "schema":"cerune-tcp-config-v1","endpoints":[{"name":"echo",
                "address":listener.local_addr().unwrap(),"timeout_ms":250,"receive_bytes":2}]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cmd = if route == "c" {
            let mut c = Command::new(&executable);
            c.arg("--cerune-runtime-v1");
            c
        } else {
            let mut c = Command::new(env!("CARGO_BIN_EXE_cerune"));
            c.arg(if route == "ssa" { "run-mir" } else { route })
                .arg(&entry);
            if route == "ssa" {
                c.arg("--ssa");
            }
            c.args([
                "--diagnostic-format",
                "runtime-v1",
                "--array-heap-limit",
                "15",
            ]);
            c
        };
        let result = cmd
            .arg("--tcp-config")
            .arg(&config)
            .arg("--")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(!result.status.success(), "{route}: {result:?}");
        assert_eq!(result.stdout, b"before\nOk{}\n", "{route}");
        let errors = String::from_utf8_lossy(&result.stderr);
        let stop = errors
            .lines()
            .find_map(|line| line.find("runtime-v1 code=").map(|i| &line[i..]))
            .unwrap();
        assert!(
            stop.contains("allocation-limit-exceeded")
                && stop.contains("node=")
                && stop.contains("bytes="),
            "{route}: {stop}"
        );
        if let Some(ref previous) = expected {
            assert_eq!(stop, previous, "{route}")
        } else {
            expected = Some(stop.to_string())
        }
    }
}
