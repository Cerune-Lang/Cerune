use std::{env, path::Path, process::Command};

pub fn embed(directory: &str) {
    println!("cargo:rerun-if-changed={directory}/cerune.ico");
    println!("cargo:rerun-if-changed={directory}/product.rc");
    let target = env::var("TARGET").unwrap();
    if !target.ends_with("-windows-msvc") {
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let sdk = find_msvc_tools::find_windows_sdk(&arch).expect("Windows SDK required");
    let rc = sdk
        .path()
        .map(|dir| dir.join("rc.exe"))
        .find(|path| path.is_file())
        .expect("Windows SDK resource compiler (rc.exe) required");
    let output = Path::new(&env::var_os("OUT_DIR").unwrap()).join("cerune.res");
    let status = Command::new(rc)
        .current_dir(directory)
        .args(["/nologo", "/fo"])
        .arg(&output)
        .arg("product.rc")
        .status()
        .expect("could not run the Windows resource compiler");
    assert!(status.success(), "failed to compile Cerune's product icon");
    println!("cargo:rustc-link-arg-bins={}", output.display());
}
