//! Package an already saved image and compare the recipient's copy before use.
use super::inspect::{Report, describe};
use crate::{native_release as files, project_cli::valid_digest};
use cerune_lang::{
    ir::image,
    project::{identifier, permissions::Requests, read_targets},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const PACKAGE: &str = "usage: cerune release (ir|vm) <image-file> --include-sources -o <new-directory> [--manifest <path> --target <app>]";
const INSPECT: &str = "usage: cerune inspect-release (ir|vm) <directory> [--manifest <path> --target <app>] [--release-sha256 <digest>] [--json]";
const SCHEMA: &str = "cerune-image-release-v1";

struct Selection<'a> {
    route: &'a str,
    image_file: &'static str,
    path: &'a Path,
    project: Option<(&'a Path, &'a str)>,
}

fn parse<'a>(
    args: &'a [String],
    usage: &str,
    options: &[&str],
) -> Result<(Selection<'a>, Option<&'a str>), String> {
    let [route, input, rest @ ..] = args else {
        return Err(usage.into());
    };
    let image_file = match route.as_str() {
        "ir" => "program.ir.json",
        "vm" => "program.vm.json",
        _ => return Err(usage.into()),
    };
    if input.is_empty() || input.starts_with('-') {
        return Err(usage.into());
    }
    let (mut manifest, mut target, mut extra) = (None, None, None);
    let mut args = rest.iter();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .ok_or(usage)?
            .as_str();
        match flag.as_str() {
            "--manifest" if manifest.is_none() => manifest = Some(Path::new(value)),
            "--target" if target.is_none() => target = Some(value),
            name if options.contains(&name) && extra.is_none() => extra = Some(value),
            _ => return Err(usage.into()),
        }
    }
    let project = match (manifest, target) {
        (None, None) => None,
        (Some(manifest), Some(target)) => Some((manifest, target)),
        _ => return Err(usage.into()),
    };
    Ok((
        Selection {
            route,
            image_file,
            path: Path::new(input),
            project,
        },
        extra,
    ))
}

// The image carries no writer build ID. Record the binary that successfully
// read these bytes, even when it has the same version label as an older kit.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reader {
    version: semver::Version,
    sha256: String,
}

impl Reader {
    fn current() -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        let exe = Ok(std::path::PathBuf::from("/proc/self/exe"));
        #[cfg(not(target_os = "linux"))]
        let exe = std::env::current_exe();
        let sha256 = exe
            .and_then(fs::File::open)
            .and_then(files::hash_reader)
            .map_err(|e| format!("cannot identify the Cerune reader: {e}"))?;
        Ok(Self {
            version: env!("CARGO_PKG_VERSION")
                .parse()
                .expect("Cargo package version"),
            sha256,
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Permissions {
    sha256: String,
    requests: Requests,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Application {
    name: String,
    target: String,
    entry: String,
    permissions: Option<Permissions>,
}

impl Application {
    fn read(manifest: &Path, target: &str) -> Result<Self, String> {
        let list = read_targets(manifest)?;
        let entry = list.application(target)?.entry.clone();
        let permissions = list
            .run_permissions(manifest, target)?
            .map(|plan| Permissions {
                sha256: plan.sha256,
                requests: plan.requests,
            });
        Ok(Self {
            name: list.project.name,
            target: target.to_owned(),
            entry,
            permissions,
        })
    }

    fn check(&self, report: &Report<'_>) -> Result<(), String> {
        if !identifier(&self.name)
            || !identifier(&self.target)
            || self
                .permissions
                .as_ref()
                .is_some_and(|p| !valid_digest(&p.sha256))
        {
            return Err("invalid release application or permissions".into());
        }
        if report.sources.files.first().map(|file| file.name.as_str()) != Some(&self.entry) {
            return Err("image entry differs from the selected project application".into());
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    schema: String,
    image_file: String,
    reader_at_release: Reader,
    project: Option<Application>,
    image: Value,
}

fn encoded(record: &Release) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    if bytes.len() > files::JSON_LIMIT {
        return Err("release JSON size limit exceeded".into());
    }
    Ok(bytes)
}

fn checksums(name: &str, image: &Report<'_>, release_sha256: &str) -> String {
    format!(
        "{}  {name}\n{release_sha256}  release.json\n",
        image.image_sha256
    )
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut budget = limit as u64;
    files::read(path, &mut budget)
}

pub(crate) fn package(args: Vec<String>) -> Result<(), String> {
    let (args, include) = crate::parse_flag(args, "--include-sources")?;
    if !include {
        return Err(PACKAGE.into());
    }
    let (selection, output) = parse(&args, PACKAGE, &["-o", "--output"])?;
    let output = Path::new(output.ok_or(PACKAGE)?);
    let bytes = read(selection.path, image::MAX_BYTES)?;
    let report = describe(selection.route, PACKAGE, || Ok(bytes.as_slice()))?;
    let project = selection
        .project
        .map(|(manifest, target)| Application::read(manifest, target))
        .transpose()?;
    if let Some(app) = &project {
        app.check(&report)?;
    }
    let release = encoded(&Release {
        schema: SCHEMA.into(),
        image_file: selection.image_file.into(),
        reader_at_release: Reader::current()?,
        project,
        image: serde_json::to_value(&report).map_err(|e| e.to_string())?,
    })?;
    let digest = files::hash(&release);
    let sums = checksums(selection.image_file, &report, &digest);
    fs::create_dir(output).map_err(|e| format!("cannot create release directory: {e}"))?;
    files::write(&output.join(selection.image_file), &bytes)?;
    files::finish_release(output, &sums, &release)?;
    writeln!(io::stdout().lock(), "release_sha256\t{digest}").map_err(|e| e.to_string())
}

// Only the selected route determines which paths we read. A package cannot
// refer to a file on the recipient's machine via a name inside release.json.
fn check_directory(dir: &Path, image_file: &str) -> Result<(), String> {
    let metadata = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || files::is_link(&metadata) {
        return Err("expected a regular non-link image release directory".into());
    }
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let name = item.map_err(|e| e.to_string())?.file_name();
        if name != image_file && name != "release.json" && name != "SHA256SUMS" {
            return Err(format!("unexpected file in {image_file} release: {name:?}"));
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct Inspection {
    schema: &'static str,
    release: Release,
    release_sha256: String,
    release_sha256_checked: bool,
    project_checked: bool,
    reader: Reader,
}

impl Inspection {
    fn write_text(&self, report: &Report<'_>, mut out: impl Write) -> io::Result<()> {
        writeln!(out, "image_file\t{}", self.release.image_file)?;
        writeln!(out, "release_sha256\t{}", self.release_sha256)?;
        writeln!(
            out,
            "release_sha256_checked\t{}",
            self.release_sha256_checked
        )?;
        let previous = &self.release.reader_at_release;
        writeln!(
            out,
            "reader_at_release\t{}\t{}",
            previous.version, previous.sha256
        )?;
        writeln!(
            out,
            "reader\t{}\t{}",
            self.reader.version, self.reader.sha256
        )?;
        writeln!(out, "project_checked\t{}", self.project_checked)?;
        write!(out, "project\t")?;
        serde_json::to_writer(&mut out, &self.release.project)?;
        writeln!(out)?;
        report.write_text(out)
    }
}

pub(crate) fn inspect(args: Vec<String>) -> Result<(), String> {
    let (args, json) = crate::parse_flag(args, "--json")?;
    let (selection, pin) = parse(&args, INSPECT, &["--release-sha256"])?;
    if pin.is_some_and(|s| !valid_digest(s)) {
        return Err("--release-sha256 requires the lowercase SHA-256 of release.json".into());
    }
    let dir = selection.path;
    check_directory(dir, selection.image_file)?;
    let metadata = read(&dir.join("release.json"), files::JSON_LIMIT)?;
    let release_sha256 = files::hash(&metadata);
    if pin.is_some_and(|s| s != release_sha256) {
        return Err("release.json differs from the supplied SHA-256".into());
    }
    let release: Release =
        serde_json::from_slice(&metadata).map_err(|e| format!("invalid release.json: {e}"))?;
    if release.schema != SCHEMA
        || release.image_file != selection.image_file
        || !valid_digest(&release.reader_at_release.sha256)
    {
        return Err("unsupported image release schema, route or reader record".into());
    }

    let bytes = read(&dir.join(selection.image_file), image::MAX_BYTES)?;
    let report = describe(selection.route, INSPECT, || Ok(bytes.as_slice())).map_err(|e| {
        format!("this Cerune reader could not load the released image: {e}. Check the reader_at_release build and the image bytes.")
    })?;
    if release.image != serde_json::to_value(&report).map_err(|e| e.to_string())? {
        return Err("released image differs from the inspection in release.json".into());
    }
    let sums = checksums(selection.image_file, &report, &release_sha256);
    if read(&dir.join("SHA256SUMS"), sums.len())? != sums.as_bytes() {
        return Err("SHA256SUMS differs from the image or release.json".into());
    }
    if let Some(app) = &release.project {
        app.check(&report)?;
    }
    // When explicitly requested, compare both the declared names and the
    // digest of the recipient's permissions file. Never load any connections.
    if let Some((manifest, target)) = selection.project {
        let local = Application::read(manifest, target)?;
        local.check(&report)?;
        if serde_json::to_value(&release.project).map_err(|e| e.to_string())?
            != serde_json::to_value(&local).map_err(|e| e.to_string())?
        {
            return Err(
                "release application or permissions differ from the selected project".into(),
            );
        }
    }
    // Enforce the writer's unique encoding, including nested JSON keys.
    if encoded(&release)? != metadata {
        return Err("unexpected encoding of release.json".into());
    }
    let inspection = Inspection {
        schema: "cerune-image-release-inspection-v1",
        release,
        release_sha256,
        release_sha256_checked: pin.is_some(),
        project_checked: selection.project.is_some(),
        reader: Reader::current()?,
    };
    let mut out = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut out, &inspection).map_err(|e| e.to_string())?;
        writeln!(out)
    } else {
        inspection.write_text(&report, &mut out)
    }
    .and_then(|_| out.flush())
    .map_err(|e| e.to_string())
}
