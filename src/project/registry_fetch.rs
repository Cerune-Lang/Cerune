//! Acquire one HTTPS catalog entry. Normal project resolution only opens local files.
use cerune_lang::project::{
    CatalogRelease, PACKAGE_CATALOG_LIMIT, SOURCE_PACKAGE_LIMIT, identifier,
};
use semver::VersionReq;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use url::Url;

const USAGE: &str = "usage: cerune project fetch --allow-registry <https-catalog-url> --package <name> --require <range> --curl <curl-path> [--ca-file <pem>] -o <new-package>";

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let [
        allow,
        address,
        pkg_flag,
        package,
        req_flag,
        require,
        curl_flag,
        driver,
        rest @ ..,
    ] = args
    else {
        return Err(USAGE.into());
    };
    if allow != "--allow-registry"
        || pkg_flag != "--package"
        || req_flag != "--require"
        || curl_flag != "--curl"
    {
        return Err(USAGE.into());
    }
    let (ca_file, name) = match rest {
        [out, name] if out == "-o" => (None, name),
        [ca, pem, out, name] if ca == "--ca-file" && out == "-o" => {
            (Some(regular_file(pem, "CA file")?), name)
        }
        _ => return Err(USAGE.into()),
    };
    let catalog_url = parse_catalog_url(address)?;
    if !identifier(package) {
        return Err("invalid registry package name".into());
    }
    let range = VersionReq::parse(require)
        .map_err(|e| format!("invalid registry version requirement: {e}"))?;
    let driver = regular_file(driver, "curl executable")?;
    let output = Path::new(name);
    if name.is_empty() || output.try_exists().map_err(|e| e.to_string())? {
        return Err("expected a new source package output path".into());
    }
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let curl = Curl {
        driver,
        ca_file,
        directory: scratch.path(),
    };
    let catalog = curl.get(&catalog_url, "catalog", PACKAGE_CATALOG_LIMIT)?;
    let (release, catalog_hash) =
        CatalogRelease::select(&catalog, package, &range).map_err(|e| e.to_string())?;
    let mut file_url = catalog_url.clone();
    file_url
        .path_segments_mut()
        .map_err(|_| "expected a catalog URL with a path")?
        .pop()
        .extend(release.file.split('/'));
    let bytes = curl.get(&file_url, "package", SOURCE_PACKAGE_LIMIT)?;
    release.save_new(&bytes, output)?;
    println!(
        "{}",
        serde_json::json!({
            "path": name,
            "package": release.package,
            "version": release.version,
            "sha256": release.sha256,
            "acquisition": {
                "catalog_url": catalog_url.as_str(),
                "catalog_sha256": catalog_hash,
                "require": require,
                "package_url": file_url.as_str(),
                "package_bytes": bytes.len(),
                "driver": curl.driver
            }
        })
    );
    Ok(())
}

fn regular_file(name: &str, kind: &str) -> Result<PathBuf, String> {
    let path = Path::new(name)
        .canonicalize()
        .map_err(|e| format!("{kind}: {e}"))?;
    if !path.is_file() {
        return Err(format!("{kind} must be a regular file"));
    }
    Ok(path)
}

fn parse_catalog_url(input: &str) -> Result<Url, String> {
    const ERROR: &str = "expected an HTTPS catalog file URL without credentials, query or fragment";
    let url = Url::parse(input).map_err(|_| ERROR)?;
    let authority = input
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or(ERROR)?
        .0;
    if authority.is_empty()
        || authority.contains('@')
        || input.contains('\\')
        || input.chars().any(|c| c.is_control() || c.is_whitespace())
        || !url.has_host()
        || url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path().ends_with('/')
    {
        return Err(ERROR.into());
    }
    Ok(url)
}

struct Curl<'a> {
    driver: PathBuf,
    ca_file: Option<PathBuf>,
    directory: &'a Path,
}

impl Curl<'_> {
    fn get(&self, url: &Url, phase: &str, limit: u64) -> Result<Vec<u8>, String> {
        let mut cmd = Command::new(&self.driver);
        cmd.current_dir(self.directory)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "--disable",
                "--globoff",
                "--silent",
                "--proto",
                "=https",
                "--noproxy",
                "*",
                "--max-time",
                "30",
                "--max-filesize",
            ])
            .arg(limit.to_string())
            .args(["--write-out", "%{http_code}"]);
        #[cfg(windows)]
        if let Some(path) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", path);
        }
        if let Some(ca) = &self.ca_file {
            cmd.arg("--cacert").arg(ca);
        }
        cmd.arg("--url").arg(url.as_str());
        let mut child = crate::tool_process::start(&mut cmd, "curl", phase)?;
        let pipe = child.stdout.take().expect("piped curl output");
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            // curl appends three status digits. One further byte detects an oversized stream
            // even when its HTTP response omits Content-Length.
            pipe.take(limit + 4).read_to_end(&mut bytes)?;
            Ok::<_, io::Error>(bytes)
        });
        let status = crate::tool_process::wait(&mut child, "curl", phase, Duration::from_secs(35))?;
        let mut bytes = reader
            .join()
            .map_err(|_| "registry response reader stopped")?
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit + 3 || status.code() == Some(63) {
            return Err(format!("registry {phase} exceeds {limit} bytes"));
        }
        if !status.success() {
            return Err(format!("registry {phase} transfer failed ({status})"));
        }
        let body_len = bytes
            .len()
            .checked_sub(3)
            .ok_or("missing HTTP status from curl")?;
        if &bytes[body_len..] != b"200" {
            let code = std::str::from_utf8(&bytes[body_len..]).unwrap_or("unknown");
            return Err(format!(
                "registry {phase} returned HTTP {code}, expected 200"
            ));
        }
        bytes.truncate(body_len);
        Ok(bytes)
    }
}
