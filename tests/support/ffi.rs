use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn build(dir: &Path) -> PathBuf {
    let file = dir.join(format!("probe.{}", std::env::consts::DLL_EXTENSION));
    let compiler = std::env::var_os("CERUNE_TEST_CC")
        .unwrap_or_else(|| if cfg!(windows) { "clang" } else { "cc" }.into());
    let mut build = Command::new(&compiler);
    build.current_dir(dir);
    if !cfg!(windows) {
        build.arg("-fPIC");
    }
    let output = build
        .arg(if cfg!(target_os = "macos") {
            "-dynamiclib"
        } else {
            "-shared"
        })
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/ffi/probe.c"
        ))
        .arg("-o")
        .arg(&file)
        .output();
    let output = output.unwrap_or_else(|e| panic!("C test compiler {compiler:?}: {e}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    file
}
