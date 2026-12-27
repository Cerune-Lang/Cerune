use super::{Target, Workspace, bounded_output};
use cerune_lang::{ir_executor, modules};
use std::{fs, num::NonZeroU32, process::Command, time::Duration};

// Call the executable's existing entry in a child so a depth failure can exit normally.
const LOADER: &str = r#"
#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    void *library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!library) { fprintf(stderr, "%s\n", dlerror()); return 3; }
    int (*entry)(void) = (int (*)(void))dlsym(library, "main");
    if (!entry) { fprintf(stderr, "%s\n", dlerror()); return 4; }
    int result = entry();
    return dlclose(library) == 0 ? result : 5;
}
"#;

#[test]
fn shared_asm_and_object_match_executable_on_flush_and_depth_failure() {
    let workspace = Workspace::new();
    let dir = &workspace.0;
    let cc = std::env::var_os("CERUNE_TEST_CC").unwrap_or_else(|| "cc".into());
    let run = |cmd: &mut Command, label: &str| {
        bounded_output(cmd, dir, label, Duration::from_secs(30)).unwrap()
    };
    let build = |cmd: &mut Command, label: &str| {
        let output = run(cmd, label);
        assert!(
            output.status.success(),
            "{label}: {cmd:?}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    let loader = dir.join("loader");
    let source = dir.join("program.ceru");
    let exe = dir.join("program");
    let library = dir.join("program.so");
    fs::write(dir.join("loader.c"), LOADER).unwrap();
    build(
        Command::new(&cc)
            .arg(dir.join("loader.c"))
            .args(["-ldl", "-o"])
            .arg(&loader),
        "build-loader",
    );
    fs::write(
        &source,
        "fn inner() -> i32 { return 8; }
         fn outer() -> i32 { return inner(); }
         print(7); flush(); print(outer());",
    )
    .unwrap();

    let ir = modules::load(&source).unwrap().to_ir().unwrap();
    let failure = ir_executor::run_with_call_limit(&ir, NonZeroU32::MIN).unwrap_err();
    let diagnostic = format!("{}\n", failure.call_failure().unwrap().record());

    for (mode, name) in [("emit-asm", "program.s"), ("emit-obj", "program.o")] {
        let input = dir.join(name);
        for (flags, code, stdout, stderr) in [
            (&[][..], 0, "7\n8\n", ""),
            (
                &["--call-depth-limit", "1"][..],
                1,
                "7\n",
                diagnostic.as_str(),
            ),
        ] {
            build(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .arg(mode)
                    .arg(&source)
                    .args(["--target", Target::X86_64UnknownLinuxGnu.triple()])
                    .args(flags)
                    .arg("-o")
                    .arg(&input),
                mode,
            );
            build(
                Command::new(&cc).arg(&input).arg("-o").arg(&exe),
                "link-executable",
            );
            build(
                Command::new(&cc)
                    .args(["-shared", "-nostdlib", "-Wl,-z,text"])
                    .arg(&input)
                    .arg("-o")
                    .arg(&library),
                "link-shared",
            );

            let expected = run(&mut Command::new(&exe), "run-executable");
            let actual = run(Command::new(&loader).arg(&library), "run-shared");
            assert_eq!(expected.status.code(), Some(code), "{mode}: {expected:?}");
            assert_eq!(expected.stdout, stdout.as_bytes(), "{mode}");
            assert_eq!(expected.stderr, stderr.as_bytes(), "{mode}");
            assert_eq!(actual, expected, "{mode} {flags:?}");
        }
    }
}
