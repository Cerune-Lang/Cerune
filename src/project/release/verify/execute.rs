use crate::project::testing::Case;
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Seek, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(10);

// The first extra byte proves a mismatch. Keeping it also bounds each pipe reader.
fn capture(pipe: impl Read + Send + 'static, limit: usize) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe.take(limit as u64 + 1).read_to_end(&mut bytes);
        let _ = tx.send(read.map(|_| bytes));
    });
    rx
}

pub(super) fn candidate(
    bytes: &[u8],
    name: &str,
    target: Target,
    manifest: &Value,
    case: &Case,
) -> Result<Value, String> {
    let mut directory = tempfile::Builder::new();
    directory.prefix("cerune-candidate-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        directory.permissions(fs::Permissions::from_mode(0o700));
    }
    let scratch = directory.tempdir().map_err(|e| e.to_string())?;
    let exe = scratch.path().join(name);
    fs::write(&exe, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o500)).map_err(|e| e.to_string())?;
    }
    crate::native_build::link::validate(&exe, target)?;
    let mut input = tempfile::tempfile_in(scratch.path()).map_err(|e| e.to_string())?;
    input
        .write_all(case.stdin.as_bytes())
        .and_then(|()| input.rewind())
        .map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    // With runtime options enabled, a leading marker in user argv must stay a program argument.
    if case
        .args
        .first()
        .is_some_and(|s| s == "--cerune-runtime-v1")
        && (manifest["file_connection"]["enabled"] == true
            || manifest.get("process_runtime").is_some())
    {
        cmd.args(["--cerune-runtime-v1", "--"]);
    }
    let mut child = cmd
        .args(&case.args)
        .current_dir(scratch.path())
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("candidate launch: {e}"))?;
    let deadline = Instant::now() + TIMEOUT;
    let stdout = capture(child.stdout.take().unwrap(), case.expect.stdout.len());
    let stderr = capture(child.stderr.take().unwrap(), 0);
    let run = || -> Result<Value, String> {
        let receive = |pipe: mpsc::Receiver<io::Result<Vec<u8>>>| {
            pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "candidate output deadline reached".to_owned())?
                .map_err(|e| e.to_string())
        };
        let out = receive(stdout)?;
        let expected = case.expect.stdout.as_bytes();
        if out != expected {
            let matched = out.iter().zip(expected).take_while(|(a, b)| a == b).count();
            return Err(format!("candidate stdout differs at byte {matched}"));
        }
        if !receive(stderr)?.is_empty() {
            return Err("candidate wrote unexpected stderr".into());
        }
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err(format!("candidate stopped with {status}"));
                }
                return Ok(
                    json!({"exit_code":status.code(),"stdout":String::from_utf8(out).expect("matched UTF-8 expectation"),"stderr":""}),
                );
            }
            if Instant::now() >= deadline {
                return Err("candidate exit deadline reached".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    };
    let outcome = run();
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}
