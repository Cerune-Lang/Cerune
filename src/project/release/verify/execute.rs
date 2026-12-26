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
    let stdout = capture(child.stdout.take().unwrap(), expected_stdout.len());
    let stderr = capture(child.stderr.take().unwrap(), 0);
    let run = || -> Result<Value, String> {
        let receive = |pipe: mpsc::Receiver<io::Result<Vec<u8>>>| {
            pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "candidate output deadline reached".to_owned())?
                .map_err(|e| e.to_string())
        };
        let out = receive(stdout)?;
        let mut cmp = crate::project::stdout::Comparison::new(expected_stdout.as_bytes());
        cmp.observe(&out);
        if let Some(offset) = cmp.first_difference() {
            let mut message = format!("candidate stdout differs at byte {offset}");
            if let Some(ending) = cmp.line_ending {
                message.push_str(&format!(" ({ending})"));
            }
            return Err(message);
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
