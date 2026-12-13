#[cfg(any(target_os = "linux", target_os = "macos"))]
mod font;
#[cfg(target_os = "macos")]
mod macos;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod files;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod film;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod host;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod renderer;
#[cfg(windows)]
mod win;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn main() -> Result<()> {
    host::main()
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() -> Result<()> {
    Err("The window adapter requires Windows, Linux or macOS".into())
}
