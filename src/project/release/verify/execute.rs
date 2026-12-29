use crate::project::stdout::{Comparison, Report};
use crate::project::tcp_fixture::TcpFixture;
use crate::project::testing::{Case, SqliteFixture};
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

// Read at most one byte beyond the expectation. Compare each chunk on
// the reader thread so the supervisor only receives the result.
fn compare(pipe: impl Read + Send + 'static, expected: &str) -> mpsc::Receiver<io::Result<Report>> {
    let (tx, rx) = mpsc::channel();
    let expected = expected.as_bytes().to_owned();
    thread::spawn(move || {
        let mut cmp = Comparison::new(&expected);
        let read = io::copy(&mut pipe.take(expected.len() as u64 + 1), &mut cmp);
        let _ = tx.send(read.map(|_| cmp.finish()));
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
    replay(
        &exe,
        scratch.path(),
        manifest,
        Invocation {
            args: &case.args,
            stdin: &case.stdin,
            clock_samples_ns: case.clock_samples_ns.as_deref(),
            expected_stdout: &case.expect.stdout,
            sqlite: case.sqlite.as_ref(),
            tcp: case.tcp.as_ref(),
        },
    )
}

pub(in crate::project::release) struct Invocation<'a> {
    pub args: &'a [String],
    pub stdin: &'a str,
    pub clock_samples_ns: Option<&'a str>,
    pub expected_stdout: &'a str,
    pub sqlite: Option<&'a SqliteFixture>,
    pub tcp: Option<&'a TcpFixture>,
}

/// Execute at the supplied location, including when testing an extracted release.
pub(in crate::project::release) fn replay(
    exe: &std::path::Path,
    directory: &std::path::Path,
    manifest: &Value,
    invocation: Invocation<'_>,
) -> Result<Value, String> {
    let Invocation {
        args,
        stdin,
        clock_samples_ns,
        expected_stdout,
        sqlite,
        tcp,
    } = invocation;
    let mut input = tempfile::tempfile().map_err(|e| e.to_string())?;
    input
        .write_all(stdin.as_bytes())
        .and_then(|()| input.rewind())
        .map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    // With runtime options enabled, a leading marker in user argv must stay a program argument.
    let database = sqlite.map(SqliteFixture::prepare).transpose()?;
    let tcp_config;
    let mut peer = None;
    if sqlite.is_some() || tcp.is_some() || clock_samples_ns.is_some() {
        cmd.arg("--cerune-runtime-v1");
        if let Some(samples) = clock_samples_ns {
            if manifest.get("clock_runtime").is_none() {
                return Err("candidate requires the clock runtime for clock_samples_ns".into());
            }
            cmd.args(["--clock-samples-ns", samples]);
        }
        if let Some(db) = &database {
            if manifest.get("db_runtime").is_none() {
                return Err("candidate requires the SQLite runtime for its test fixture".into());
            }
            cmd.arg("--db-config").arg(db.config_path());
        }
        if let Some(tcp) = tcp {
            if manifest.get("tcp_runtime").is_none() {
                return Err("candidate requires the TCP runtime for its test peer".into());
            }
            let started = tcp.start()?;
            tcp_config = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
            serde_json::to_writer(tcp_config.as_file(), &tcp.config(&started))
                .map_err(|e| e.to_string())?;
            cmd.arg("--tcp-config").arg(tcp_config.path());
            peer = Some(started);
        }
        cmd.arg("--");
    } else if args.first().is_some_and(|s| s == "--cerune-runtime-v1")
        && (manifest["file_connection"]["enabled"] == true
            || manifest.get("process_runtime").is_some()
            || manifest.get("db_runtime").is_some()
            || manifest.get("tcp_runtime").is_some()
            || manifest.get("clock_runtime").is_some())
    {
        cmd.args(["--cerune-runtime-v1", "--"]);
    }
    let mut child = cmd
        .args(args)
        .current_dir(directory)
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("candidate launch: {e}"))?;
    let deadline = Instant::now() + TIMEOUT;
    let stdout = compare(child.stdout.take().unwrap(), expected_stdout);
    let stderr = compare(child.stderr.take().unwrap(), "");
    let run = || -> Result<Value, String> {
        let receive = |pipe: mpsc::Receiver<io::Result<Report>>| {
            pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "candidate output deadline reached".to_owned())?
                .map_err(|e| e.to_string())
        };
        if let Some(message) = receive(stdout)?.message(expected_stdout) {
            return Err(format!("candidate {message}"));
        }
        if !receive(stderr)?.matched() {
            return Err("candidate wrote unexpected stderr".into());
        }
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err(format!("candidate stopped with {status}"));
                }
                // Every byte matched, so the expectation is also the observed stdout.
                return Ok(json!({"exit_code":status.code(),"stdout":expected_stdout,"stderr":""}));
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
    let exchange = peer.map(|peer| peer.finish()).transpose();
    match (outcome, exchange) {
        (Err(run), Err(peer)) => Err(format!("{run}\n{peer}")),
        (Ok(_), Err(peer)) => Err(peer),
        (Ok(mut observed), Ok(_)) => {
            if let (Some(fixture), Some(db)) = (sqlite, database)
                && let Some(hash) = fixture.check_rows(&db)?
            {
                observed["sqlite_rows_sha256"] = json!(hash);
            }
            Ok(observed)
        }
        (Err(error), _) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_pipes_compare_split_line_endings_and_stop_after_one_extra_byte() {
        let expected = "one\ntwo\n";
        let pipe = b"one\ntwo\r".as_slice().chain(b"\n".as_slice());
        let report = compare(pipe, expected)
            .recv_timeout(TIMEOUT)
            .unwrap()
            .unwrap();
        assert_eq!(
            report.message(expected).unwrap(),
            "stdout differs at byte 7 (line 2, expected LF, got CRLF)"
        );

        let report = compare(io::repeat(b'x'), "xxx")
            .recv_timeout(TIMEOUT)
            .unwrap()
            .unwrap();
        assert_eq!(
            report.message("xxx").unwrap(),
            "stdout differs at byte 3 (line 1, byte 4, expected output ended)"
        );
    }
}
