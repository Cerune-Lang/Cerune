#[cfg(all(windows, target_env = "msvc"))]
#[path = "scripts/windows/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(all(windows, target_env = "msvc"))]
    icon::embed("scripts/windows");
}
