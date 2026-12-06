//! Start external build tools with a deadline and reap their child on failure.
use std::{
    process::{Child, Command, ExitStatus},
    time::{Duration, Instant},
};

pub fn start(command: &mut Command, tool: &str, phase: &str) -> Result<Child, String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .spawn()
        .map_err(|e| format!("{tool}-start-failed ({phase}): {e}"))
}
pub fn wait(
    child: &mut Child,
    tool: &str,
    phase: &str,
    timeout: Duration,
) -> Result<ExitStatus, String> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(10)),
            other => {
                // Terminate the driver tree where supported, then reap our own child.
                #[cfg(unix)]
                {
                    unsafe extern "C" {
                        fn kill(pid: i32, signal: i32) -> i32;
                    }
                    unsafe {
                        kill(-(child.id() as i32), 9);
                    }
                }
                #[cfg(windows)]
                {
                    if let Some(root) = std::env::var_os("SystemRoot") {
                        let _ = Command::new(
                            std::path::PathBuf::from(root).join("System32/taskkill.exe"),
                        )
                        .args(["/PID", &child.id().to_string(), "/T", "/F"])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(match other {
                    Err(e) => format!("{tool}-wait-failed ({phase}): {e}"),
                    _ => format!("{tool}-timeout ({phase}): {} seconds", timeout.as_secs()),
                });
            }
        }
    }
}
