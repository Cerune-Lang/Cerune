use cerune_lang::project::{GIT_ARCHIVE_LIMIT, GitSource, inspect_git_archive, manifest_directory};
use std::{
    ffi::OsStr,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

const USAGE: &str = "usage: cerune project fetch (--allow-git <https-url> | --mirror <repository> --url <https-url>) [--subdir <directory>] --rev <commit> --git <git-path> -o <new-tar>";

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let (url, mirror, rest) = match args {
        [flag, url, rest @ ..] if flag == "--allow-git" => (url, None, rest),
        [flag, dir, url_flag, url, rest @ ..] if flag == "--mirror" && url_flag == "--url" => {
            let dir = Path::new(dir)
                .canonicalize()
                .map_err(|e| format!("Git mirror: {e}"))?;
            if !dir.is_dir() {
                return Err("Git mirror must be a directory".into());
            }
            // Git for Windows interprets the colon in a verbatim drive path as an SSH address.
            #[cfg(windows)]
            let dir = {
                let path = dir.to_str().ok_or("Git mirror path must be UTF-8")?;
                if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
                    PathBuf::from(format!("//{}", unc.replace('\\', "/")))
                } else {
                    PathBuf::from(
                        path.strip_prefix(r"\\?\")
                            .unwrap_or(path)
                            .replace('\\', "/"),
                    )
                }
            };
            (url, Some(dir), rest)
        }
        _ => return Err(USAGE.into()),
    };
    let (subdir, rest) = match rest {
        [flag, subdir, rest @ ..] if flag == "--subdir" => (Some(subdir.as_str()), rest),
        _ => (None, rest),
    };
    let [rev_flag, rev, git_flag, driver, output_flag, name] = rest else {
        return Err(USAGE.into());
    };
    if rev_flag != "--rev" || git_flag != "--git" || output_flag != "-o" || name.is_empty() {
        return Err(USAGE.into());
    }
    if !GitSource::valid_request(url, rev, subdir) {
        return Err("expected an HTTPS repository URL and a full lowercase Git commit ID".into());
    }
    let driver = Path::new(driver)
        .canonicalize()
        .map_err(|e| format!("Git executable: {e}"))?;
    if !driver.is_file() {
        return Err("Git executable must be a file".into());
    }
    let output = Path::new(name);
    if output.try_exists().map_err(|e| e.to_string())? {
        return Err("Git archive output already exists".into());
    }
    let mut new =
        tempfile::NamedTempFile::new_in(manifest_directory(output)).map_err(|e| e.to_string())?;
    let mut scratch = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        scratch.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let scratch = scratch
        .prefix("cerune-fetch-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let git = Git {
        driver,
        directory: scratch.path(),
        protocol: if mirror.is_some() { "file" } else { "https" },
    };
    let mut init = git.command();
    init.args(["init", "--quiet", "--bare", "--template="]);
    if rev.len() == 64 {
        init.arg("--object-format=sha256");
    }
    git.execute("init", init.arg("."), false)?;
    let mut fetch = git.command();
    // Older Git defaults to v0 and refuses pinned ancestors of the advertised branch tip.
    fetch.args([
        "-c",
        "protocol.version=2",
        "fetch",
        "--quiet",
        "--depth=1",
        "--no-tags",
        "--no-recurse-submodules",
        "--no-auto-gc",
        "--",
    ]);
    fetch
        .arg(mirror.as_deref().map_or(OsStr::new(url), Path::as_os_str))
        .arg(rev);
    git.execute("fetch", &mut fetch, false)?;
    let mut archive = git.command();
    archive.args(["--literal-pathspecs", "archive", "--format=tar", rev]);
    if let Some(path) = subdir {
        archive.arg("--").arg(path);
    }
    let bytes = git.execute("archive", &mut archive, true)?;
    let pin = inspect_git_archive(url, rev, subdir, &bytes)?;
    new.write_all(&bytes)
        .and_then(|()| new.flush())
        .map_err(|e| e.to_string())?;
    new.persist_noclobber(output)
        .map_err(|e| format!("cannot save new Git archive: {e}"))?;
    println!(
        "{}",
        serde_json::json!({"path":name,"git":pin,"acquisition":{"transport":git.protocol,"mirror":mirror,"driver":git.driver,"archive_bytes":bytes.len()}})
    );
    Ok(())
}

struct Git<'a> {
    driver: PathBuf,
    directory: &'a Path,
    protocol: &'static str,
}

impl Git<'_> {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.driver);
        cmd.current_dir(self.directory)
            .env_clear()
            .env("PATH", self.driver.parent().unwrap())
            .env("HOME", self.directory)
            .env("XDG_CONFIG_HOME", self.directory)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.directory.join("no-global-config"))
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", self.protocol)
            .args([
                "-c",
                "http.followRedirects=false",
                "-c",
                "credential.helper=",
                "-c",
                "fetch.fsckObjects=true",
                "-c",
                "core.autocrlf=false",
                "-c",
                "tar.umask=0002",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
        cmd
    }
    fn execute(
        &self,
        phase: &str,
        command: &mut Command,
        capture: bool,
    ) -> Result<Vec<u8>, String> {
        command.stdout(if capture {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let mut child = crate::tool_process::start(command, "git", phase)?;
        let reader = child.stdout.take().map(|pipe| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                pipe.take(GIT_ARCHIVE_LIMIT + 1).read_to_end(&mut bytes)?;
                Ok::<_, std::io::Error>(bytes)
            })
        });
        let status = crate::tool_process::wait(&mut child, "git", phase, Duration::from_secs(120))?;
        let bytes = match reader {
            Some(reader) => reader
                .join()
                .map_err(|_| "Git archive reader stopped")?
                .map_err(|e| e.to_string())?,
            None => Vec::new(),
        };
        if bytes.len() as u64 > GIT_ARCHIVE_LIMIT {
            return Err("Git archive exceeds 64 MiB".into());
        }
        if !status.success() {
            return Err(format!("Git {phase} failed ({status})"));
        }
        Ok(bytes)
    }
}
