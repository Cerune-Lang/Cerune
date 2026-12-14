use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::Duration,
};

#[path = "../support/crash_dialogs.rs"]
mod crash_dialogs;

fn execute(command: &mut Command, dir: &Path, name: &str) -> Output {
    super::process::bounded_output(command, dir, name, Duration::from_secs(90)).unwrap()
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Route {
    C,
    Llvm,
    Qbe,
    Native,
    NativeSsa,
}

impl Route {
    pub(super) fn compile(self, dir: &Path, src: &Path, flags: &[&str]) -> Option<PathBuf> {
        self.compile_mode(dir, src, flags, true)
    }

    pub(super) fn compile_mode(
        self,
        dir: &Path,
        src: &Path,
        flags: &[&str],
        traced: bool,
    ) -> Option<PathBuf> {
        self.compile_program(dir, src, flags, traced, false)
    }
    pub(super) fn compile_clock(self, dir: &Path, src: &Path, traced: bool) -> Option<PathBuf> {
        self.compile_program(dir, src, &[], traced, true)
    }
    fn compile_program(
        self,
        dir: &Path,
        src: &Path,
        flags: &[&str],
        traced: bool,
        clock: bool,
    ) -> Option<PathBuf> {
        let (var, command, extension) = match self {
            Self::C => ("CERUNE_TEST_CC", "emit-c", "c"),
            Self::Llvm => ("CERUNE_TEST_LLVM_CLANG", "emit-llvm", "ll"),
            Self::Qbe => ("CERUNE_TEST_QBE_CLANG", "emit-qbe", "ssa"),
            Self::Native | Self::NativeSsa => ("CERUNE_TEST_NATIVE_CLANG", "emit-obj", "o"),
        };
        let cc = std::env::var_os(var)?;
        let mut emit = Command::new(env!("CARGO_BIN_EXE_cerune"));
        emit.arg(command).arg(src);
        if matches!(self, Self::NativeSsa) {
            emit.arg("--ssa");
        }
        if !matches!(self, Self::C) {
            let target = match (std::env::consts::ARCH, std::env::consts::OS) {
                ("x86_64", "windows") => "x86_64-pc-windows-msvc",
                ("x86_64", "linux") => "x86_64-unknown-linux-gnu",
                _ => return None,
            };
            emit.args(["--target", target]);
            if matches!(self, Self::Llvm) {
                emit.arg("--annotate-origins");
            }
        }
        crash_dialogs::suppress();
        fs::create_dir_all(dir).unwrap();
        let artifact = dir.join(format!("program.{extension}"));
        let exe = dir.join(format!("program{}", std::env::consts::EXE_SUFFIX));
        if traced {
            emit.arg("--with-trace");
        }
        let emit = execute(emit.args(flags).arg("-o").arg(&artifact), dir, "trace/emit");
        assert!(
            emit.status.success(),
            "{}",
            String::from_utf8_lossy(&emit.stderr)
        );
        let mut build = Command::new(cc);
        build.args(["-std=c11", "-O2"]);
        if matches!(self, Self::Qbe) {
            let qbe = std::env::var_os("CERUNE_TEST_QBE")
                .expect("CERUNE_TEST_QBE_CLANG requires CERUNE_TEST_QBE");
            let asm = dir.join("program.s");
            let target = if cfg!(windows) {
                "amd64_win"
            } else {
                "amd64_sysv"
            };
            let assembly = execute(
                Command::new(qbe)
                    .args(["-t", target, "-o"])
                    .arg(&asm)
                    .arg(&artifact),
                dir,
                "trace/qbe",
            );
            assert!(
                assembly.status.success(),
                "{}",
                String::from_utf8_lossy(&assembly.stderr)
            );
            build.arg(asm);
        } else {
            build.arg(&artifact);
        }
        if (traced || clock) && !matches!(self, Self::C) {
            let runtime = dir.join("runtime.c");
            let source = execute(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .arg(if clock {
                        "emit-clock-runtime"
                    } else {
                        "emit-trace-runtime"
                    })
                    .args((clock && traced).then_some("--with-trace"))
                    .arg("-o")
                    .arg(&runtime),
                dir,
                "trace/runtime",
            );
            assert!(
                source.status.success(),
                "{}",
                String::from_utf8_lossy(&source.stderr)
            );
            build.arg(runtime);
        }
        if cfg!(target_os = "linux") && matches!(self, Self::Native | Self::NativeSsa) {
            build.arg("-lm");
        }
        let build = execute(build.arg("-o").arg(&exe), dir, "trace/compile");
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        Some(exe)
    }
}

pub(super) fn run(exe: &Path, args: &[&str]) -> Output {
    execute(
        Command::new(exe).args(args),
        exe.parent().unwrap(),
        "trace/run",
    )
}
