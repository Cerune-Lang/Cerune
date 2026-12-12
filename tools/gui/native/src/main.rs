type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[cfg(any(windows, target_os = "linux"))]
mod files;
#[cfg(any(windows, target_os = "linux"))]
mod host;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

#[cfg(any(windows, target_os = "linux"))]
fn main() -> Result<()> {
    host::main()
}
#[cfg(not(any(windows, target_os = "linux")))]
fn main() -> Result<()> {
    Err("The window adapter requires Windows".into())
}
