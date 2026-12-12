type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() -> Result<()> {
    host::main()
}
#[cfg(not(windows))]
fn main() -> Result<()> {
    Err("The window adapter requires Windows".into())
}
