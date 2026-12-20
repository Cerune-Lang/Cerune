use super::{execute, hir};
use crate::process;
use cerune_lang::{
    codegen::{c, llvm, qbe},
    runtime::files::{Directory, Files},
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::Duration,
};
pub(super) fn run(dir: &Path, exe: &Path, args: &[&std::ffi::OsStr]) -> Output {
    process::bounded_output(
        Command::new(exe).args(args).current_dir(dir),
        dir,
        "files-generated-run",
        Duration::from_secs(20),
    )
    .unwrap()
}
fn connected(dir: &Path, exe: &Path, root: &Path) -> Output {
    run(
        dir,
        exe,
        &[
            "--cerune-runtime-v1".as_ref(),
            "--file-root".as_ref(),
            root.as_os_str(),
            "--".as_ref(),
        ],
    )
}
fn compare(program: &cerune_lang::ir::Program, actual: &Output, root: &Path) {
    for route in 0..4 {
        let mut files = Files::new(Directory::open(root).unwrap());
        match execute(route, program, &mut files) {
            Ok(output) => {
                assert!(
                    actual.status.success(),
                    "{}",
                    String::from_utf8_lossy(&actual.stderr)
                );
                assert_eq!(actual.stdout, output.as_bytes());
            }
            Err((failure, output)) => {
                assert_eq!(actual.status.code(), Some(1));
                assert_eq!(actual.stdout, output.as_bytes());
                assert_eq!(
                    String::from_utf8_lossy(&actual.stderr).replace("\r\n", "\n"),
                    format!("cerune: {}\n", failure.record())
                );
            }
        }
    }
}
fn roundtrip_preserves_bytes_and_existing_files(route: Route) {
    let program = hir(include_str!("../../examples/files/roundtrip.ceru"));
    let c = route.emit(&program, Default::default());
    for opt in ["-O0", "-O2"] {
        let Some((dir, exe)) = route.build(&c, opt, &[]) else {
            return;
        };
        let root = dir.join("data 日本語");
        fs::create_dir(&root).unwrap();
        let actual = connected(&dir, &exe, &root);
        assert!(
            actual.status.success(),
            "{}",
            String::from_utf8_lossy(&actual.stderr)
        );
        assert_eq!(actual.stdout, b"true\n16\n");
        assert_eq!(
            fs::read(root.join("sample.txt")).unwrap(),
            "日本語\0\r\né\n".as_bytes()
        );
        compare(&program, &connected(&dir, &exe, &root), &root);
        assert_eq!(
            fs::read(root.join("sample.txt")).unwrap(),
            "日本語\0\r\né\n".as_bytes()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
fn read_failures_limits_and_source_locations_match_executors(route: Route) {
    for (bytes, limit) in [
        (b"abc".as_slice(), 3),
        (b"".as_slice(), 0),
        (b"a".as_slice(), 0),
        (b"abcd".as_slice(), 3),
        (b"\xff".as_slice(), 1),
    ] {
        let program = hir(&format!(
            r#"import "std:fs" as fs; print(7); text:string=fs::read_text("x",{limit}); print(byte_len(text)); print(8);"#
        ));
        let c = route.emit(&program, Default::default());
        for opt in ["-O0", "-O2"] {
            let Some((dir, exe)) = route.build(&c, opt, &[]) else {
                return;
            };
            let root = dir.join("data");
            fs::create_dir(&root).unwrap();
            fs::write(root.join("x"), bytes).unwrap();
            compare(&program, &connected(&dir, &exe, &root), &root);
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
fn runtime_marker_preserves_arguments_and_validates_settings(route: Route) {
    let program = hir(r#"import "std:fs" as fs; import "std:env" as env;
        fn unused()->void { fs::write_new("unused","x",1); }
        print(env::arg_count()); mut i:i64=0; while i<env::arg_count() { match env::arg(i) { env::Argument::Value { text: text } => { print(text); }, env::Argument::Missing {} => { print("missing"); } } i=i+1; }"#);
    let c = route.emit(&program, Default::default());
    for opt in ["-O0", "-O2"] {
        let Some((dir, exe)) = route.build(&c, opt, &[]) else {
            return;
        };
        for (args, expected) in [
            (vec!["--file-root", "missing"], "2\n--file-root\nmissing\n"),
            (
                vec!["x", "--cerune-runtime-v1", "--"],
                "3\nx\n--cerune-runtime-v1\n--\n",
            ),
            (
                vec![
                    "--cerune-runtime-v1",
                    "--",
                    "--cerune-runtime-v1",
                    "",
                    "--file-root",
                ],
                "3\n--cerune-runtime-v1\n\n--file-root\n",
            ),
            (vec!["--cerune-runtime-v1", "--"], "0\n"),
        ] {
            let args: Vec<_> = args.iter().map(std::ffi::OsStr::new).collect();
            let actual = run(&dir, &exe, &args);
            assert!(actual.status.success(), "{actual:?}");
            assert_eq!(actual.stdout, expected.as_bytes());
        }
        for (args, code) in [
            (vec!["--cerune-runtime-v1"], "missing-delimiter"),
            (vec!["--cerune-runtime-v1", "--file-root"], "invalid-root"),
            (
                vec!["--cerune-runtime-v1", "--file-root", "", "--"],
                "invalid-root",
            ),
            (
                vec!["--cerune-runtime-v1", "--file-root", "--"],
                "invalid-root",
            ),
            (
                vec!["--cerune-runtime-v1", "--unknown", "--"],
                "unknown-setting",
            ),
            (
                vec![
                    "--cerune-runtime-v1",
                    "--file-root",
                    "missing",
                    "--file-root",
                    "x",
                    "--",
                ],
                "duplicate-setting",
            ),
            (
                vec!["--cerune-runtime-v1", "--file-root", "missing"],
                "missing-delimiter",
            ),
        ] {
            let args: Vec<_> = args.iter().map(std::ffi::OsStr::new).collect();
            let actual = run(&dir, &exe, &args);
            assert_eq!(actual.status.code(), Some(1));
            assert!(actual.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&actual.stderr)
                    .contains(&format!("phase=configure code={code} origin=host")),
                "{actual:?}"
            );
        }
        let root = dir.join("data");
        fs::create_dir(&root).unwrap();
        let actual = run(
            &dir,
            &exe,
            &[
                "--cerune-runtime-v1".as_ref(),
                "--file-root".as_ref(),
                root.as_os_str(),
                "--".as_ref(),
                "日本語".as_ref(),
            ],
        );
        assert!(actual.status.success());
        assert_eq!(actual.stdout, "1\n日本語\n".as_bytes());
        assert!(!root.join("unused").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
fn names_budget_and_unconfigured_precede_open(route: Route) {
    for (name, limit, heap) in [
        ("../outside", 1, 64),
        ("CON.txt", 1, 64),
        ("COM¹", 1, 64),
        ("x", -1, 64),
        ("x", 65, 64),
        ("missing", 1, 64),
    ] {
        let mut program = hir(&format!(
            r#"import "std:fs" as fs; print(7); print(fs::read_text("{name}",{limit})); print(8);"#
        ));
        program.string_heap_limit = heap;
        let c = route.emit(&program, Default::default());
        let Some((dir, exe)) = route.build(&c, "-O2", &[]) else {
            return;
        };
        let root = dir.join("data");
        fs::create_dir(&root).unwrap();
        compare(&program, &connected(&dir, &exe, &root), &root);
        let actual = run(&dir, &exe, &[]);
        let mut files = Files::<Directory>::unconfigured();
        let (failure, output) = execute(0, &program, &mut files).unwrap_err();
        assert_eq!(actual.stdout, output.as_bytes());
        assert_eq!(
            String::from_utf8_lossy(&actual.stderr).replace("\r\n", "\n"),
            format!("cerune: {}\n", failure.record())
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

fn ownership_recursion_short_circuit_and_order_match_executors(route: Route) {
    use super::Memory;
    let program = hir(r#"import "std:fs" as fs;
        fn name()->string {print(1);return "x";}
        fn limit()->i64 {print(2);return 3;}
        fn read(n:i64)->string {
            text:string=fs::read_text(name(),limit());
            if n==0 {return text;}
            return read(n-1);
        }
        print(false && fs::read_text("missing",1)=="x");
        mut text:string=read(2); original:string=text;
        text=concat(text,"d"); values:[string;2]=[original,text];
        print(values); fs::write_new("copy",original,3);"#);
    let c = route.emit(&program, Default::default());
    for opt in ["-O0", "-O2"] {
        let Some((dir, exe)) = route.build(&c, opt, &[]) else {
            return;
        };
        let root = dir.join("data");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("x"), b"abc").unwrap();
        let actual = connected(&dir, &exe, &root);
        assert!(actual.status.success(), "{actual:?}");
        for route in 0..4 {
            let memory = Memory::default();
            memory
                .0
                .borrow_mut()
                .files
                .insert("x".into(), b"abc".to_vec());
            let mut files = Files::new(memory.clone());
            assert_eq!(
                actual.stdout,
                execute(route, &program, &mut files).unwrap().as_bytes()
            );
            assert_eq!(
                fs::read(root.join("copy")).unwrap(),
                memory.0.borrow().files["copy"]
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
fn rejects_links_special_files_and_invalid_roots(route: Route) {
    let program = hir(r#"import "std:fs" as fs; print(7); print(fs::read_text("x",3)); print(8);"#);
    let c = route.emit(&program, Default::default());
    let Some((dir, exe)) = route.build(&c, "-O2", &[]) else {
        return;
    };
    let root = std::env::temp_dir().join(format!(
        "cerune-files-generated-{}",
        dir.file_name().unwrap().to_string_lossy()
    ));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("x")).unwrap();
    compare(&program, &connected(&dir, &exe, &root), &root);
    fs::remove_dir(root.join("x")).unwrap();
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        std::os::unix::fs::symlink(root.join("missing"), root.join("x")).unwrap();
        compare(&program, &connected(&dir, &exe, &root), &root);
        fs::remove_file(root.join("x")).unwrap();
        let name = std::ffi::CString::new(root.join("x").as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        compare(&program, &connected(&dir, &exe, &root), &root);
        fs::remove_file(root.join("x")).unwrap();
        std::os::unix::fs::symlink(&root, dir.join("link")).unwrap();
    }
    #[cfg(windows)]
    {
        let out = Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(root.join("x"))
            .arg(&dir)
            .output()
            .unwrap();
        assert!(out.status.success());
        compare(&program, &connected(&dir, &exe, &root), &root);
        fs::remove_dir(root.join("x")).unwrap();
        let out = Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(dir.join("link"))
            .arg(&root)
            .output()
            .unwrap();
        assert!(out.status.success());
    }
    for (bad_root, code) in [
        (dir.join("missing"), "not-found"),
        (dir.join("link"), "unsupported-target"),
    ] {
        let actual = connected(&dir, &exe, &bad_root);
        assert_eq!(actual.status.code(), Some(1));
        assert!(actual.stdout.is_empty());
        let err = String::from_utf8_lossy(&actual.stderr);
        assert!(
            err.contains(&format!("phase=open-root code={code} origin=host")),
            "{err}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(root).unwrap();
}

fn configuration_is_excluded_from_argument_snapshot_limits(route: Route) {
    let program = hir(r#"import "std:fs" as fs; import "std:env" as env;
        fn unused()->void { fs::write_new("x","",0); } print(env::arg_count());"#);
    let c = route.emit(
        &program,
        cerune_lang::runtime::arguments::Limits {
            max_count: 1,
            max_bytes: 1,
        },
    );
    let Some((dir, exe)) = route.build(
        &c,
        "-O2",
        &[
            "-DCERUNE_ARGUMENT_COUNT_LIMIT=1",
            "-DCERUNE_ARGUMENT_BYTE_LIMIT=1",
        ],
    ) else {
        return;
    };
    let actual = run(
        &dir,
        &exe,
        &[
            "--cerune-runtime-v1".as_ref(),
            "--file-root".as_ref(),
            dir.as_os_str(),
            "--".as_ref(),
            "x".as_ref(),
        ],
    );
    assert!(actual.status.success(), "{actual:?}");
    assert_eq!(actual.stdout, b"1\n");
    let actual = run(
        &dir,
        &exe,
        &[
            "--cerune-runtime-v1".as_ref(),
            "--file-root".as_ref(),
            dir.as_os_str(),
            "--".as_ref(),
            "xx".as_ref(),
        ],
    );
    assert_eq!(actual.status.code(), Some(1));
    assert!(actual.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&actual.stderr)
            .contains("arguments-v1 phase=capture code=byte-limit-exceeded")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Copy)]
enum Route {
    C,
    Llvm,
    Qbe,
    Native(bool),
}
impl Route {
    fn emit(
        self,
        p: &cerune_lang::ir::Program,
        limits: cerune_lang::runtime::arguments::Limits,
    ) -> Vec<u8> {
        match self {
            Self::Native(object) => {
                use cerune_lang::{codegen::x86_64 as n, mir};
                let m = mir::lower(p).unwrap();
                let m = if object {
                    mir::ssa::lower(&mir::ssa::construct(&m).unwrap())
                        .unwrap()
                        .program
                } else {
                    m
                };
                let lir = n::lower_mir_with_runtime_limits(
                    &m,
                    n::Target::parse(llvm_target().triple()).unwrap(),
                    limits,
                    std::num::NonZeroU32::new(128).unwrap(),
                )
                .unwrap();
                return if object {
                    n::emit_object_from_lir(&lir, true).unwrap()
                } else {
                    n::emit_asm_from_lir(&lir, true).unwrap().into_bytes()
                };
            }
            Self::C => {
                c::emit_c_with_call_limit(p, std::num::NonZeroU32::new(128).unwrap()).unwrap()
            }
            Self::Qbe => qbe::emit_qbe_with_runtime_limits(
                p,
                Some(qbe::Target::parse(llvm_target().triple()).unwrap()),
                limits,
                std::num::NonZeroU32::new(128).unwrap(),
            )
            .unwrap(),
            Self::Llvm => llvm::emit_llvm_with_runtime_limits(
                p,
                llvm::Options {
                    target: Some(llvm_target()),
                    annotate_origins: true,
                },
                limits,
                std::num::NonZeroU32::new(128).unwrap(),
            )
            .unwrap(),
        }
        .into_bytes()
    }
    fn build(
        self,
        text: &[u8],
        opt: &str,
        flags: &[&str],
    ) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        if let Self::Native(object) = self {
            return native_build(text, object);
        }
        let text = std::str::from_utf8(text).unwrap();
        match self {
            Self::Native(_) => unreachable!(),
            Self::C => crate::program_arguments::c::build(text, opt, flags),
            Self::Llvm => crate::program_arguments::llvm::build(text, opt, None),
            Self::Qbe => crate::program_arguments::qbe::build(text, None),
        }
    }
}
fn llvm_target() -> llvm::Target {
    if cfg!(windows) {
        llvm::Target::X86_64PcWindowsMsvc
    } else {
        llvm::Target::X86_64UnknownLinuxGnu
    }
}
fn count_report(route: Route) {
    let program = hir(super::count_report::SOURCE);
    let text = route.emit(&program, Default::default());
    let Some((dir, exe)) = route.build(&text, "-O2", &[]) else {
        return;
    };
    super::count_report::on_disk(&dir, |root| connected(&dir, &exe, root));
    fs::remove_dir_all(dir).unwrap();
}
fn little_endian_fields(route: Route) {
    let p = hir(super::field_example::SOURCE);
    let emitted = route.emit(&p, Default::default());
    let Some((dir, exe)) = route.build(&emitted, "-O2", &[]) else {
        return;
    };
    let root = dir.join("root");
    fs::create_dir(&root).unwrap();
    super::field_example::check(&root, || connected(&dir, &exe, &root));
    fs::remove_dir_all(dir).unwrap();
}

fn push_into_file_reservation(route: Route) {
    let p = hir(include_str!("../../examples/files/fill_reserved.ceru"));
    let emitted = route.emit(&p, Default::default());
    let Some((dir, exe)) = route.build(&emitted, "-O2", &[]) else {
        return;
    };
    for (input, expected) in [
        (&[][..], "item\ntrue\nitem\ntrue\n2\n2\n[7, 7]\n[]\n"),
        (
            &[0xff][..],
            "item\ntrue\nitem\nfalse\n2\n2\n[255, 7]\n[255]\n",
        ),
        (
            &[0, 1][..],
            "item\nfalse\nitem\nfalse\n2\n2\n[0, 1]\n[0, 1]\n",
        ),
    ] {
        fs::write(dir.join("input.bin"), input).unwrap();
        let out = connected(&dir, &exe, &dir);
        compare(&p, &out, &dir);
        assert_eq!(out.stdout, expected.as_bytes());
    }
    fs::remove_dir_all(dir).unwrap();
}

fn short_read_capacity(route: Route) {
    let mut p = hir(super::GROW_AFTER_SHORT_READ);
    p.array_heap_limit = 56;
    let emitted = route.emit(&p, Default::default());
    let Some((dir, exe)) = route.build(&emitted, "-O2", &[]) else {
        return;
    };
    for (bytes, expected) in [
        (&[][..], "0\n4\n0\n[]\n[]\n0\n6\ntrue\n[7]\n[]\n"),
        (
            &[255][..],
            "1\n4\n1\n[0]\n[255]\n1\n6\ntrue\n[0, 7]\n[255]\n",
        ),
    ] {
        fs::write(dir.join("input.bin"), bytes).unwrap();
        let out = connected(&dir, &exe, &dir);
        compare(&p, &out, &dir);
        assert_eq!(out.stdout, expected.as_bytes());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
fn partial_write_and_restart(route: Route) {
    for (source, data) in super::partial_write::CASES {
        let program = hir(source);
        let text = route.emit(&program, Default::default());
        let Some((dir, exe)) = route.build(&text, "-O2", &[]) else {
            return;
        };
        super::partial_write::on_disk(&program, data, &dir, |cmd, root| {
            cmd.arg(&exe)
                .args(["--cerune-runtime-v1", "--file-root"])
                .arg(root)
                .arg("--");
        });
        fs::remove_dir_all(dir).unwrap();
    }
}

macro_rules! cases {
    ($route:expr) => {
        #[cfg(target_os = "linux")]
        #[test]
        fn partial_write_and_restart() {
            super::partial_write_and_restart($route);
        }
        #[test]
        fn push_into_file_reservation() {
            super::push_into_file_reservation($route);
        }
        #[test]
        fn short_read_capacity() {
            super::short_read_capacity($route);
        }
        #[test]
        fn count_report() {
            super::count_report($route);
        }
        #[test]
        fn little_endian_fields() {
            super::little_endian_fields($route);
        }
        #[test]
        fn root_handle_survives_move_and_composes_with_stdin_arguments() {
            super::root_handle_survives_move_and_composes_with_stdin_arguments($route);
        }
        #[test]
        fn argument_errors_precede_root_connection() {
            super::argument_errors_precede_root_connection($route);
        }
        #[test]
        fn unicode_names_and_empty_creation_use_exclusive_open() {
            super::unicode_names_and_empty_creation_use_exclusive_open($route);
        }
        #[test]
        fn roundtrip_preserves_bytes_and_existing_files() {
            super::roundtrip_preserves_bytes_and_existing_files($route);
        }
        #[test]
        fn read_failures_limits_and_source_locations_match_executors() {
            super::read_failures_limits_and_source_locations_match_executors($route);
        }
        #[test]
        fn runtime_marker_preserves_arguments_and_validates_settings() {
            super::runtime_marker_preserves_arguments_and_validates_settings($route);
        }
        #[test]
        fn names_budget_and_unconfigured_precede_open() {
            super::names_budget_and_unconfigured_precede_open($route);
        }
        #[test]
        fn ownership_recursion_short_circuit_and_order_match_executors() {
            super::ownership_recursion_short_circuit_and_order_match_executors($route);
        }
        #[test]
        fn rejects_links_special_files_and_invalid_roots() {
            super::rejects_links_special_files_and_invalid_roots($route);
        }
        #[test]
        fn configuration_is_excluded_from_argument_snapshot_limits() {
            super::configuration_is_excluded_from_argument_snapshot_limits($route);
        }
    };
}
fn binary_eof_probe_and_array_lifetime(route: Route) {
    let program = hir(r#"import "std:fs::bytes" as fs;
        fs::write_bytes_new("empty", fs::read_bytes("x", 0), 0);
        print("created");"#);
    let emitted = route.emit(&program, Default::default());
    let Some((dir, exe)) = route.build(&emitted, "-O2", &[]) else {
        return;
    };
    fs::write(dir.join("x"), [0xff]).unwrap();
    let out = connected(&dir, &exe, &dir);
    compare(&program, &out, &dir);
    assert!(String::from_utf8_lossy(&out.stderr).contains("transferred=1"));
    assert!(!dir.join("empty").exists());
    fs::write(dir.join("x"), []).unwrap();
    let out = connected(&dir, &exe, &dir);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"created\n");
    assert_eq!(fs::read(dir.join("empty")).unwrap(), b"");
    fs::remove_dir_all(dir).unwrap();

    let mut program = hir(r#"import "std:fs::bytes" as fs;
        mut i: i64 = 0;
        while i < 8 {
            data: [u8] = fs::read_bytes("x",4);
            mut copy: [u8] = data;
            copy[0] = 55;
            print(data[0]); i = i + 1;
        }"#);
    program.array_heap_limit = 64;
    let emitted = route.emit(&program, Default::default());
    let (dir, exe) = route.build(&emitted, "-O2", &[]).unwrap();
    fs::write(dir.join("x"), [0xff]).unwrap();
    let out = connected(&dir, &exe, &dir);
    compare(&program, &out, &dir);
    assert_eq!(out.stdout, b"255\n".repeat(8));
    fs::remove_dir_all(dir).unwrap();
}

mod c_tests {
    cases!(super::Route::C);
    #[test]
    fn binary_eof_probe_and_array_lifetime() {
        super::binary_eof_probe_and_array_lifetime(super::Route::C);
    }
    #[test]
    fn binary_elf_and_array_budget() {
        super::binary_elf_and_array_budget_match_the_executors(super::Route::C);
    }
}
mod qbe_tests {
    cases!(super::Route::Qbe);
    #[test]
    fn binary_eof_probe_and_array_lifetime() {
        super::binary_eof_probe_and_array_lifetime(super::Route::Qbe);
    }
    #[test]
    fn binary_elf_and_array_budget() {
        super::binary_elf_and_array_budget_match_the_executors(super::Route::Qbe);
    }
}
mod llvm_tests {
    cases!(super::Route::Llvm);
    #[test]
    fn binary_eof_probe_and_array_lifetime() {
        super::binary_eof_probe_and_array_lifetime(super::Route::Llvm);
    }
    #[test]
    fn binary_elf_and_array_budget() {
        super::binary_elf_and_array_budget_match_the_executors(super::Route::Llvm);
    }
}

fn root_handle_survives_move_and_composes_with_stdin_arguments(route: Route) {
    use std::{io::Write, process::Stdio, thread, time::Instant};
    let program = hir(
        r#"import "std:fs" as fs; import "std:io" as io; import "std:env" as env;
        print("ready"); flush();
        line:infer=io::read_line(1);
        text:string=fs::read_text("x",3); fs::write_new("saved",text,3);
        print(text); print(env::arg_count());"#,
    );
    let text = route.emit(&program, Default::default());
    let Some((dir, exe)) = route.build(&text, "-O2", &[]) else {
        return;
    };
    let root = dir.join("root");
    let moved = dir.join("moved");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x"), b"old").unwrap();
    let stdout = dir.join("stdout");
    let stderr = dir.join("stderr");
    let child = Command::new(exe)
        .current_dir(&dir)
        .arg("--cerune-runtime-v1")
        .arg("--file-root")
        .arg(&root)
        .arg("--")
        .arg("user-argument")
        .stdin(Stdio::piped())
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();
    // 検証失敗時も、この試験が起動した子だけを終了・回収します。
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = Child(child);
    let deadline = Instant::now() + Duration::from_secs(20);
    while fs::read(&stdout).unwrap() != b"ready\n" {
        assert!(
            Instant::now() < deadline,
            "waiting for ready: {:?}",
            fs::read(&stderr)
        );
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "{:?}",
            fs::read(&stderr)
        );
        thread::sleep(Duration::from_millis(10));
    }
    fs::rename(&root, &moved).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x"), b"new").unwrap();
    child.0.stdin.take().unwrap().write_all(b"\n").unwrap();
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "{:?}", fs::read(&stderr));
            break;
        }
        assert!(Instant::now() < deadline, "waiting for read");
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read(&stdout).unwrap(), b"ready\nold\n1\n");
    assert!(fs::read(&stderr).unwrap().is_empty());
    assert_eq!(fs::read(moved.join("saved")).unwrap(), b"old");
    assert!(!root.join("saved").exists());
    drop(child);
    fs::remove_dir_all(dir).unwrap();
}
fn argument_errors_precede_root_connection(route: Route) {
    let program =
        hir(r#"import "std:fs" as fs; fn unused()->void {fs::write_new("x","",0);} print(99);"#);
    let text = route.emit(
        &program,
        cerune_lang::runtime::arguments::Limits {
            max_count: 1,
            max_bytes: 1,
        },
    );
    let Some((dir, exe)) = route.build(
        &text,
        "-O2",
        &[
            "-DCERUNE_ARGUMENT_COUNT_LIMIT=1",
            "-DCERUNE_ARGUMENT_BYTE_LIMIT=1",
        ],
    ) else {
        return;
    };
    let root = dir.join("missing");
    let out = run(
        &dir,
        &exe,
        &[
            "--cerune-runtime-v1".as_ref(),
            "--file-root".as_ref(),
            root.as_os_str(),
            "--".as_ref(),
            "x".as_ref(),
            "y".as_ref(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "cerune: arguments-v1 phase=capture code=count-limit-exceeded"
    );
    #[cfg(any(windows, target_os = "linux"))]
    {
        #[cfg(windows)]
        let invalid = {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[0xd800])
        };
        #[cfg(target_os = "linux")]
        let invalid = {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(vec![0xff])
        };
        let out = run(
            &dir,
            &exe,
            &[
                "--cerune-runtime-v1".as_ref(),
                "--file-root".as_ref(),
                root.as_os_str(),
                "--".as_ref(),
                invalid.as_os_str(),
            ],
        );
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .contains("arguments-v1 phase=capture code=invalid-unicode"),
            "{out:?}"
        );
    }
    assert!(!root.exists());
    fs::remove_dir_all(dir).unwrap();
}
fn unicode_names_and_empty_creation_use_exclusive_open(route: Route) {
    let program = hir(r#"import "std:fs" as fs;
        fs::write_new("日本語-é.txt","",0);
        print(byte_len(fs::read_text("日本語-é.txt",0)));
        fs::write_new("日本語-é.txt","replacement",11);
        print("unreachable");"#);
    let text = route.emit(&program, Default::default());
    for opt in ["-O0", "-O2"] {
        let Some((dir, exe)) = route.build(&text, opt, &[]) else {
            return;
        };
        let root = dir.join("root");
        fs::create_dir(&root).unwrap();
        let out = connected(&dir, &exe, &root);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stdout, b"0\n");
        assert!(String::from_utf8_lossy(&out.stderr).contains("phase=open code=already-exists"));
        assert_eq!(fs::read(root.join("日本語-é.txt")).unwrap(), b"");
        fs::remove_dir_all(dir).unwrap();
    }
}

fn native_build(bytes: &[u8], object: bool) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    if !cfg!(all(
        target_arch = "x86_64",
        any(windows, target_os = "linux")
    )) {
        return None;
    }
    let configured = std::env::var_os("CERUNE_TEST_ASM_CLANG");
    let cc = configured.clone().unwrap_or_else(|| "clang".into());
    if !Command::new(&cc)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        assert!(configured.is_none(), "required Native linker unavailable");
        eprintln!("Native file comparison skipped; set CERUNE_TEST_ASM_CLANG");
        return None;
    }
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cerune-native-files-os-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(if object { "program.o" } else { "program.s" });
    fs::write(&path, bytes).unwrap();
    let exe = dir.join(if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    });
    let output = process::bounded_output(
        Command::new(cc)
            .args(["-target", llvm_target().triple()])
            .arg(&path)
            .arg("-o")
            .arg(&exe),
        &dir,
        "native-files-link",
        Duration::from_secs(60),
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        path.display()
    );
    Some((dir, exe))
}
fn binary_elf_and_array_budget_match_the_executors(route: Route) {
    let object = cerune_lang::compile_to_native_object(
        include_str!("../../examples/recursion/factorial.ceru"),
        cerune_lang::codegen::x86_64::Target::X86_64UnknownLinuxGnu,
        false,
    )
    .unwrap();
    let p = hir(include_str!("../../examples/files/elf_header.ceru"));
    let emitted = route.emit(&p, Default::default());
    let Some((dir, exe)) = route.build(&emitted, "-O2", &[]) else {
        return;
    };
    let root = dir.join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("input.o"), &object).unwrap();
    let out = connected(&dir, &exe, &root);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"1\n1\n0\n");
    assert_eq!(fs::read(root.join("copy.o")).unwrap(), object);
    compare(&p, &connected(&dir, &exe, &root), &root);
    assert_eq!(fs::read(root.join("copy.o")).unwrap(), object);
    fs::remove_dir_all(dir).unwrap();

    let mut budget =
        hir(r#"import "std:fs::bytes" as fs; print(7); print(fs::read_bytes("missing",4));"#);
    budget.array_heap_limit = 31;
    let emitted = route.emit(&budget, Default::default());
    let (dir, exe) = route.build(&emitted, "-O2", &[]).unwrap();
    let out = connected(&dir, &exe, &dir);
    compare(&budget, &out, &dir);
    assert!(String::from_utf8_lossy(&out.stderr).contains("phase=reserve code=budget-exceeded"));
    fs::remove_dir_all(dir).unwrap();
}
mod native_asm_tests {
    cases!(super::Route::Native(false));
    #[test]
    fn binary_elf_and_array_budget() {
        super::binary_elf_and_array_budget_match_the_executors(super::Route::Native(false));
    }
}
mod native_object_tests {
    cases!(super::Route::Native(true));
    #[test]
    fn binary_elf_and_array_budget() {
        super::binary_elf_and_array_budget_match_the_executors(super::Route::Native(true));
    }
}
