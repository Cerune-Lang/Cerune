#[cfg(all(windows, target_env = "msvc"))]
#[path = "../../../scripts/windows/icon.rs"]
mod icon;

fn main() {
    #[cfg(all(windows, target_env = "msvc"))]
    icon::embed("../../../scripts/windows");
    println!("cargo:rerun-if-changed=src/appkit.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("src/appkit.m")
            .flag("-fobjc-arc")
            .cargo_metadata(false)
            .compile("cerune_appkit");
        println!(
            "cargo:rustc-link-search=native={}",
            std::env::var("OUT_DIR").unwrap()
        );
    }
}
