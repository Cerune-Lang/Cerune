use super::{EXAMPLE, REPLIES, Reply, echo_exchange, traced_echo_exchange};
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
#[ignore = "requires a target, Clang and a static library with tcp-c-abi and process-c-abi"]
fn c_and_llvm_clients_match_the_interpreted_exchange() {
    for (emit, ext) in [("emit-c", "c"), ("emit-llvm", "ll")] {
        check_client(emit, ext);
    }
}

#[test]
#[ignore = "requires QBE 1.3, Clang and the TCP and subprocess runtime archive"]
fn qbe_client_matches_the_interpreted_exchange() {
    check_client("emit-qbe", "ssa");
}

#[test]
#[ignore = "requires the Rust WAT host in CERUNE_TEST_WAT_HOST"]
fn wat_client_matches_the_interpreted_exchange() {
    let host = env::var_os("CERUNE_TEST_WAT_HOST").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let artifact = dir.path().join("echo.wat");
    let emit = |source: &Path, flags: &[&str]| {
        checked(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .arg("emit-wat")
                .arg(source)
                .args(flags)
                .arg("-o")
                .arg(&artifact),
        );
    };
    let run = || {
        let mut cmd = Command::new(&host);
        cmd.arg(&artifact);
        cmd
    };
    #[cfg(feature = "tls")]
    super::tls::generated(|source, flags| {
        emit(source, flags);
        run
    });
    emit(Path::new(EXAMPLE), &[]);
    let module = fs::read_to_string(&artifact).unwrap();
    assert_eq!(module.matches("(export ").count(), 1);
    assert!(module.contains("(export \"main\" (func $main))"));
    for reply in REPLIES {
        echo_exchange(&mut run(), reply);
    }
    assert_eq!(checked(run().arg("--")).stdout, b"Unregistered{}\n");
    emit(Path::new(EXAMPLE), &["--with-trace"]);
    for reply in [Reply::Complete, Reply::MissingGreeting, Reply::EarlyEof] {
        traced_echo_exchange(&mut run(), reply);
    }
    emit(&super::lease::source(dir.path()), &["--with-trace"]);
    super::lease::exchange(run);

    // A UTF-8 name and a 17-byte payload both cross the eight-byte Wasm import chunks.
    let entry = dir.path().join("multiple-chunks.ceru");
    let name = "折り返し先";
    let payload = [
        0u8, 255, 13, 10, 42, 1, 2, 128, 253, 4, 5, 6, 7, 8, 9, 200, 0,
    ];
    let values = payload
        .iter()
        .map(|b| format!("{b}u8"))
        .collect::<Vec<_>>()
        .join(", ");
    fs::write(
        &entry,
        format!(
            r#"import "std:net::tcp" as tcp;
print(tcp::connect("{name}").status);
print(tcp::send("{name}", array_copy([{values}])).transferred);
print(tcp::receive_exact("{name}", 17u64).bytes);
print(tcp::disconnect("{name}").status);"#
        ),
    )
    .unwrap();
    emit(&entry, &[]);
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let config = dir.path().join("multiple-chunks.json");
    fs::write(&config, serde_json::to_vec(&serde_json::json!({
        "schema": "cerune-tcp-config-v1", "endpoints": [{"name": name,
        "address": listener.local_addr().unwrap(), "send_bytes":17,"receive_bytes":17,"timeout_ms":3000}]
    })).unwrap()).unwrap();
    let peer = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut received = [0; 17];
        socket.read_exact(&mut received).unwrap();
        assert_eq!(received, payload);
        socket.write_all(&received).unwrap();
    });
    assert_eq!(
        checked(run().arg("--tcp-config").arg(config).arg("--")).stdout,
        format!("Ok{{}}\n17\n{payload:?}\nOk{{}}\n").as_bytes()
    );
    peer.join().unwrap();

    emit(Path::new(super::server::EXAMPLE), &[]);
    super::server::exchange(&mut run());

    let entry = budget_source(dir.path());
    emit(&entry, &["--array-heap-limit", "15"]);
    compare_budget(dir.path(), &entry, "emit-wat", run);
}

#[test]
#[ignore = "requires Clang and the TCP and subprocess static runtime for the target"]
fn native_clients_match_the_interpreted_exchange() {
    check_client("emit-asm", "s");
    check_client("emit-obj", "o");
}

#[test]
#[ignore = "requires absolute Clang path and the TCP and subprocess static runtime for the target"]
fn native_release_runs_the_packaged_echo_and_checks_the_link_inputs() {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let target = env::var("CERUNE_TEST_TCP_TARGET").unwrap();
    let clang = env::var_os("CERUNE_TEST_TCP_CLANG").unwrap();
    let archive = PathBuf::from(env::var_os("CERUNE_TEST_TCP_RUNTIME").unwrap());
    let selected = dir.join("runtime archive");
    let digest = |path: &Path| -> String {
        Sha256::digest(fs::read(path).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let hash = digest(&archive);
    let record = |path: PathBuf| serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap();
    let exe = env!("CARGO_BIN_EXE_cerune");
    let build = |src: &Path, out: &Path| {
        let mut cmd = Command::new(exe);
        cmd.args(["build", "native"])
            .arg(src)
            .args(["--target", &target, "--linker"])
            .arg(&clang)
            .arg("-o")
            .arg(out);
        cmd
    };
    let built = dir.join("built");
    let missing = build(Path::new(EXAMPLE), &built).output().unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("requires --tcp-runtime"));
    assert!(!built.exists());

    let simple = dir.join("local.ceru");
    fs::write(&simple, "print(1);").unwrap();
    for (program, flags, expected) in [
        (Path::new(EXAMPLE), vec!["--tcp-runtime"], "missing"),
        (
            Path::new(EXAMPLE),
            vec!["--tcp-runtime", "one.a", "--tcp-runtime", "two.a"],
            "duplicate",
        ),
        (
            simple.as_path(),
            vec!["--tcp-runtime", "unused.a"],
            "requires a program containing",
        ),
    ] {
        let result = build(program, &built).args(flags).output().unwrap();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(expected),
            "{result:?}"
        );
        assert!(!built.exists());
    }

    for mixed in [false, true] {
        let dir = tempfile::tempdir_in(dir).unwrap();
        let built = dir.path().join("built");
        let packaged = dir.path().join("released");
        let moved = dir.path().join("moved");
        let source = dir.path().join("echo.ceru");
        fs::write(
            &source,
            format!(
                "{}{}",
                if mixed {
                    "import \"std:process::run\" as process;\n"
                } else {
                    ""
                },
                include_str!("../../examples/network/echo.ceru")
            ),
        )
        .unwrap();
        fs::copy(&archive, &selected).unwrap();
        let mut cmd = build(&source, &built);
        cmd.arg("--tcp-runtime").arg(&selected);
        if mixed {
            cmd.arg("--process-runtime").arg(&selected).arg("--ssa");
        }
        checked(&mut cmd);
        fs::remove_file(&selected).unwrap();
        let manifest = record(built.join("manifest.json"));
        let runtime = &manifest["tcp_runtime"];
        assert_eq!(manifest["schema"], "cerune-native-build-v4");
        assert_eq!(manifest["ssa"], mixed);
        assert_eq!(runtime["target"], target);
        assert_eq!(runtime["archive"]["sha256"], hash);
        assert_eq!(runtime["configuration"]["embedded"], false);
        assert_eq!(runtime["configuration"]["schema"], "cerune-tcp-config-v1");
        let name = runtime["archive"]["path"].as_str().unwrap();
        if mixed {
            assert_eq!(manifest["process_runtime"]["archive"]["path"], name);
        }
        let plan = record(built.join("link-plan.json"));
        assert_eq!(plan["inputs"], json!(["program.o", name]));
        assert!(
            plan["args"]
                .as_array()
                .unwrap()
                .ends_with(runtime["system_link_args"].as_array().unwrap())
        );
        assert_eq!(&plan["tcp_runtime"], runtime);
        assert_eq!(&record(built.join("runtime.json"))["tcp_runtime"], runtime);
        let release = |out: &Path| {
            let mut cmd = Command::new(exe);
            cmd.args(["release", "native"])
                .arg(&built)
                .arg("-o")
                .arg(out)
                .env("PATH", "");
            cmd
        };
        checked(&mut release(&packaged));
        fs::rename(&packaged, &moved).unwrap();
        let released = record(moved.join("release.json"));
        assert_eq!(&released["tcp_runtime"], runtime);
        assert_eq!(
            &record(moved.join("runtime-requirements.json"))["tcp_runtime"],
            runtime
        );
        assert_eq!(digest(&moved.join("build").join(name)), hash);
        let executable = moved.join(released["entry"].as_str().unwrap());
        for reply in REPLIES {
            echo_exchange(Command::new(&executable).arg("--cerune-runtime-v1"), reply);
        }
        // Keep the ar header and object types intact, but change a member's bytes.
        let mut bytes = fs::read(built.join(name)).unwrap();
        let index = bytes.len() / 2;
        bytes[index] ^= 1;
        fs::write(built.join(name), bytes).unwrap();
        let bad = release(&packaged).output().unwrap();
        assert!(!bad.status.success());
        assert!(!packaged.exists());
    }
    #[cfg(feature = "tls")]
    for with_ticket in [false, true] {
        let package = tempfile::tempdir_in(dir).unwrap();
        let dir = package.path();
        let built = dir.join("built");
        let packaged = dir.join("secure-package");
        let (source, constructor) = if with_ticket {
            let source = dir.join("tls-lease.ceru");
            fs::write(&source, super::tls::TICKET).unwrap();
            (source, "cerune_tcp_v1_create_tls_lease")
        } else {
            (
                Path::new(EXAMPLE).with_file_name("https.ceru"),
                "cerune_tcp_v1_create_tls",
            )
        };
        checked(
            build(&source, &built)
                .arg("--tcp-runtime")
                .arg(&archive)
                .arg("--ssa"),
        );
        let runtime = record(built.join("runtime.json"));
        let network = &runtime["tcp_runtime"];
        assert_eq!(network["configuration"]["schema"], "cerune-tcp-config-v3");
        assert_eq!(network["configuration"]["embedded"], false);
        assert_eq!(network["required_abi"]["constructor"], constructor);
        assert_eq!(
            network,
            &record(built.join("link-plan.json"))["tcp_runtime"]
        );
        assert_eq!(network, &record(built.join("manifest.json"))["tcp_runtime"]);
        checked(
            Command::new(exe)
                .args(["release", "native"])
                .arg(&built)
                .arg("-o")
                .arg(&packaged)
                .env("PATH", ""),
        );
        let moved = dir.join("secure-moved");
        fs::rename(packaged, &moved).unwrap();
        let released = record(moved.join("release.json"));
        assert_eq!(&released["tcp_runtime"], network);
        assert_eq!(
            &record(moved.join("runtime-requirements.json"))["tcp_runtime"],
            network
        );
        let client = moved.join(released["entry"].as_str().unwrap());
        let mut command = Command::new(client);
        command.arg("--cerune-runtime-v1");
        if with_ticket {
            super::tls::packaged_ticket(&mut command);
        } else {
            super::tls::packaged_get(&mut command);
        }
    }
}

fn check_client(emit: &str, extension: &str) {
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
            "-Wl,/nodefaultlib:libcmt",
            "-lmsvcrt",
            "-Wl,/noimplib,/noexp",
            "-llegacy_stdio_definitions",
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
    // A just-run executable may still be open on Windows. Give each link its own path.
    let mut generation = 0;
    let artifact = dir.path().join(format!("echo.{extension}"));
    let probe_file = dir.path().join("probe.c");
    let mut link = |source: &Path, trace_runtime: Option<&Path>| {
        generation += 1;
        let exe = dir
            .path()
            .join(format!("echo-{generation}{}", env::consts::EXE_SUFFIX));
        let assembly = dir.path().join("echo.s");
        let source = if extension == "ssa" {
            let qbe = env::var_os("CERUNE_TEST_QBE").expect("CERUNE_TEST_QBE must select QBE 1.3");
            checked(
                Command::new(qbe)
                    .args(["-t", if windows { "amd64_win" } else { "amd64_sysv" }, "-o"])
                    .arg(&assembly)
                    .arg(source),
            );
            assembly.as_path()
        } else {
            source
        };
        let mut compiler = Command::new(&clang);
        if extension == "ll" && windows {
            // Clang appends the installed MSVC version to the specified triple.
            let module = fs::read_to_string(source).unwrap();
            assert!(
                module
                    .lines()
                    .any(|line| line == format!("target triple = \"{target}\""))
            );
            compiler.arg("-Wno-override-module");
        }
        if let Some(runtime) = trace_runtime {
            compiler.arg(runtime);
        }
        let result = compiler
            .args([
                "-target",
                &target,
                "-std=c11",
                "-Werror",
                "-D_CRT_SECURE_NO_WARNINGS",
            ])
            .arg(source)
            .arg(&probe_file)
            .arg("-I")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/net/abi"))
            .arg(&archive)
            .args(libs)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{compiler:?} failed ({})\nstdout: {}\nstderr: {}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr),
        );
        exe
    };
    #[cfg(feature = "tls")]
    {
        fs::write(&probe_file, "").unwrap();
        let runtime = dir.path().join("secure-trace.c");
        if extension != "c" {
            checked(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .args(["emit-trace-runtime", "-o"])
                    .arg(&runtime),
            );
        }
        super::tls::generated(|source, flags| {
            checked(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .arg(emit)
                    .arg(source)
                    .args(["--target", &target])
                    .args(flags)
                    .arg("-o")
                    .arg(&artifact),
            );
            let executable = link(
                &artifact,
                (extension != "c" && !flags.is_empty()).then_some(runtime.as_path()),
            );
            move || {
                let mut client = Command::new(&executable);
                client.arg("--cerune-runtime-v1");
                client
            }
        });
    }
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args([emit, EXAMPLE, "--target", &target, "-o"])
            .arg(&artifact),
    );
    // Read the last operation before the generated entry closes its context.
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

    let probe = format!(
        r#"#include "cerune_tcp_v1.h"
#include <stdlib.h>
void check_tcp(cerune_tcp_context_v1 *ctx, uint64_t live, int argc) {{
    cerune_tcp_report_v1 r;
    if (cerune_tcp_v1_last_report(ctx, &r) || live) exit(96);
    if (argc > 1 && (r.operation != CERUNE_TCP_DISCONNECT || r.endpoint != 0 ||
        r.result.status != 0 || r.origin.node != {node} || r.origin.source != {source} ||
        r.origin.start != {start} || r.origin.end != {end})) exit(97);
}}
void inspect_tcp(cerune_tcp_context_v1 *ctx, uint64_t live, const void *config) {{
    check_tcp(ctx,live,config ? 2 : 1);
    cerune_tcp_v1_destroy(ctx);
}}
"#,
        source = span.source_id().index(),
        start = span.start(),
        end = span.end()
    );
    fs::write(&probe_file, probe).unwrap();
    if extension == "s" {
        let text = fs::read_to_string(&artifact).unwrap();
        let (live, config) = if windows {
            ("%rdx", "%r8")
        } else {
            ("%rsi", "%rdx")
        };
        let close = "callq cerune_tcp_v1_destroy";
        assert_eq!(text.matches(close).count(), 1);
        fs::write(&artifact, text.replace(close, &format!(
            "movq .Lcerune_array_live(%rip), {live}\n  movq cerune_tcp_selected_config(%rip), {config}\n  callq inspect_tcp"
        ))).unwrap();
    } else if extension != "o" {
        let text = fs::read_to_string(&artifact).unwrap();
        let (close, observe) = if extension == "c" {
            (
                "    cerune_tcp_v1_destroy(cerune_tcp_context);",
                "    extern void check_tcp(cerune_tcp_context_v1 *, uint64_t, int);\n    check_tcp(cerune_tcp_context,cerune_array_live_bytes,argc);",
            )
        } else if extension == "ssa" {
            (
                "  call $cerune_tcp_v1_destroy(l %tcp_ctx)",
                "  %live =l loadl $cerune_array_live\n  call $check_tcp(l %tcp_ctx, l %live, w %argc)",
            )
        } else {
            (
                "  call void @cerune_tcp_v1_destroy(ptr %tcp.ctx)",
                "  %live = load i64, ptr @cerune.array.live\n  call void @check_tcp(ptr %tcp.ctx, i64 %live, i32 %argc)",
            )
        };
        assert_eq!(text.matches(close).count(), 1);
        let mut observed = text.replace(close, &format!("{observe}\n{close}"));
        if extension == "ll" {
            observed.push_str("\ndeclare void @check_tcp(ptr, i64, i32)\n");
        }
        fs::write(&artifact, observed).unwrap();
    }
    let executable = link(&artifact, None);
    for reply in REPLIES {
        echo_exchange(Command::new(&executable).arg("--cerune-runtime-v1"), reply);
    }
    assert_eq!(
        checked(&mut Command::new(&executable)).stdout,
        b"Unregistered{}\n"
    );
    for (reason, args) in [
        (
            "missing-value",
            &["--cerune-runtime-v1", "--tcp-config", "--"][..],
        ),
        (
            "duplicate-setting",
            &[
                "--cerune-runtime-v1",
                "--tcp-config",
                "one",
                "--tcp-config",
                "two",
                "--",
            ],
        ),
    ] {
        let out = Command::new(&executable).args(args).output().unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(
            diagnostic.contains("cerune-tcp-startup-v1") && diagnostic.contains(reason),
            "{diagnostic}"
        );
    }
    for (file, contents, code) in [
        ("absent.json", None, "open-config"),
        ("empty.json", Some(Vec::new()), "invalid-config"),
        (
            "壊れた設定.json",
            Some(b"invalid".to_vec()),
            "invalid-config",
        ),
        ("large.json", Some(vec![b' '; 65_537]), "config-too-large"),
    ] {
        let config = dir.path().join(file);
        if let Some(contents) = contents {
            fs::write(&config, contents).unwrap();
        }
        let out = Command::new(&executable)
            .args(["--cerune-runtime-v1", "--tcp-config"])
            .arg(config)
            .arg("--")
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("cerune-tcp-startup-v1") && error.contains(code),
            "{emit}: {error}"
        );
    }
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args([emit, EXAMPLE, "--target", &target, "--with-trace", "-o"])
            .arg(&artifact),
    );
    let runtime = dir.path().join("trace-runtime.c");
    if extension != "c" {
        checked(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args(["emit-trace-runtime", "-o"])
                .arg(&runtime),
        );
    }
    let executable = link(&artifact, (extension != "c").then_some(runtime.as_path()));
    for reply in [Reply::Complete, Reply::MissingGreeting, Reply::EarlyEof] {
        traced_echo_exchange(Command::new(&executable).arg("--cerune-runtime-v1"), reply);
    }

    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg(emit)
            .arg(super::lease::source(dir.path()))
            .args(["--target", &target, "--with-trace", "-o"])
            .arg(&artifact),
    );
    let executable = link(&artifact, (extension != "c").then_some(runtime.as_path()));
    super::lease::exchange(|| {
        let mut cmd = Command::new(&executable);
        cmd.arg("--cerune-runtime-v1");
        cmd
    });

    // One entry parses file and TCP settings, initializes the subprocess context,
    // and hands the arguments after the delimiter to the Cerune program.
    let mixed = dir.path().join("mixed.ceru");
    fs::write(
        &mixed,
        r#"import "std:fs" as fs;
import "std:env" as env;
import "std:process::run" as process;
import "std:net::tcp" as tcp;
fn inspect(a:i64,b:i64,c:i64,d:i64,e:i64,f:i64,g:i64,h:i64) -> i64 {
    print(tcp::disconnect("unused").status);
    return a+b+c+d+e+f+g+h;
}
print(fs::read_text("note", 8));
print(env::arg_count());
print(inspect(1,2,3,4,5,6,7,8));
"#,
    )
    .unwrap();
    fs::write(dir.path().join("note"), "mixed").unwrap();
    let config = dir.path().join("empty.json");
    fs::write(
        &config,
        r#"{"schema":"cerune-tcp-config-v1","endpoints":[]}"#,
    )
    .unwrap();
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg(emit)
            .arg(&mixed)
            .args(["--target", &target, "-o"])
            .arg(&artifact),
    );
    let executable = link(&artifact, None);
    assert_eq!(
        checked(
            Command::new(&executable)
                .args(["--cerune-runtime-v1", "--tcp-config"])
                .arg(&config)
                .arg("--file-root")
                .arg(dir.path())
                .args(["--", "--tcp-config"])
        )
        .stdout,
        b"mixed\n1\nUnregistered{}\n36\n"
    );

    if extension == "o" {
        checked(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args([emit, EXAMPLE, "--ssa", "--target", &target, "-o"])
                .arg(&artifact),
        );
        let executable = link(&artifact, None);
        for reply in REPLIES {
            echo_exchange(Command::new(&executable).arg("--cerune-runtime-v1"), reply);
        }
    }

    for flags in if extension == "o" {
        vec![vec![], vec!["--ssa"]]
    } else {
        vec![vec![]]
    } {
        checked(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args([emit, super::server::EXAMPLE])
                .args(flags)
                .args(["--target", &target, "-o"])
                .arg(&artifact),
        );
        let executable = link(&artifact, None);
        super::server::exchange(Command::new(&executable).arg("--cerune-runtime-v1"));
    }

    // A two-byte receive needs 16 logical array bytes. With only 15,
    // all routes must stop before consuming input from the peer.
    let entry = budget_source(dir.path());
    checked(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg(emit)
            .arg(&entry)
            .args(["--target", &target, "--array-heap-limit", "15", "-o"])
            .arg(&artifact),
    );
    let executable = link(&artifact, None);
    compare_budget(dir.path(), &entry, emit, || {
        let mut cmd = Command::new(&executable);
        cmd.arg("--cerune-runtime-v1");
        cmd
    });
}

fn budget_source(dir: &Path) -> PathBuf {
    let entry = dir.join("budget.ceru");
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
    entry
}

fn compare_budget(dir: &Path, entry: &Path, emit: &str, generated: impl Fn() -> Command) {
    let mut expected = None;
    for route in ["run", "run-mir", "ssa", "run-vm", emit] {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let config = dir.join("budget.json");
        fs::write(
            &config,
            serde_json::to_vec(&serde_json::json!({
                "schema":"cerune-tcp-config-v1","endpoints":[{"name":"echo",
                "address":listener.local_addr().unwrap(),"timeout_ms":250,"receive_bytes":2}]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cmd = if route == emit {
            generated()
        } else {
            let mut c = Command::new(env!("CARGO_BIN_EXE_cerune"));
            c.arg(if route == "ssa" { "run-mir" } else { route })
                .arg(entry);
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
            .current_dir(dir)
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
