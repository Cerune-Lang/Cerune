//! Archive the native distribution, extract that archive and replay its verified case.
use super::verify::{execute::replay, require_host};
use crate::native_release::{self, hash, hash_reader};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Seek},
    path::Path,
};
use tempfile::NamedTempFile;

mod receipt;

pub const USAGE: &str = "usage: cerune project release package --receipt <candidate.json> --build <directory> --archive <new-file.tar.gz> [--json]";

pub fn run(receipt_path: &Path, build: &Path, output: &Path) -> Result<Value, String> {
    if !output
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with(".tar.gz"))
    {
        return Err(USAGE.into());
    }
    let parent = super::manifest_directory(output)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if parent.starts_with(build.canonicalize().map_err(|e| e.to_string())?) {
        return Err("archive must be outside the native build directory".into());
    }
    if output.symlink_metadata().is_ok() {
        return Err("output archive already exists".into());
    }
    let receipt_bytes =
        native_release::read(receipt_path, &mut (native_release::JSON_LIMIT as u64))?;
    let verification: Value = serde_json::from_slice(&receipt_bytes)
        .map_err(|e| format!("invalid verification receipt: {e}"))?;
    let candidate = receipt::validate(&verification)?;
    let target = candidate.target()?;
    require_host(target)?;

    let mut temp = tempfile::Builder::new();
    temp.prefix("cerune-distribution-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.permissions(fs::Permissions::from_mode(0o700));
    }
    let scratch = temp.tempdir().map_err(|e| e.to_string())?;
    let packed = scratch.path().join("release");
    native_release::package_directory(build, &packed)?;
    let release: Value =
        serde_json::from_slice(&fs::read(packed.join("release.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let entry = match target {
        cerune_lang::codegen::x86_64::Target::X86_64PcWindowsMsvc => "build/program.exe",
        cerune_lang::codegen::x86_64::Target::X86_64UnknownLinuxGnu => "build/program",
    };
    if release["entry"] != entry
        || release["target"] != candidate.target
        || !entry.ends_with(&format!("/{}", candidate.executable))
    {
        return Err("release entry or target differs from the candidate".into());
    }
    let manifest_path = Path::new("build/manifest.json");
    let manifest_bytes = fs::read(packed.join(manifest_path)).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes).map_err(|e| e.to_string())?;
    super::check_profile(&verification["plan"], &manifest)?;
    let build_record = &manifest["project"];
    if hash(&manifest_bytes) != candidate.build_manifest_sha256
        || build_record["executable_sha256"] != candidate.sha256
        || build_record["plan"]["dependency_lock"]
            != verification["plan"]["source_read"]["dependency_lock"]
        || build_record["dependency_lock_sha256"]
            != verification["candidate"]["dependency_lock_sha256"]
        || build_record["source_sha256"] != candidate.source_sha256
        || build_record["plan"]["application"] != candidate.application
        || build_record["plan"]["roots"] != verification["plan"]["source_read"]["roots"]
        || build_record["plan"]["dependencies"]
            != verification["plan"]["source_read"]["dependencies"]
        || ["project", "entry", "target"]
            .iter()
            .any(|k| build_record["plan"][*k] != verification["plan"][*k])
    {
        return Err("build manifest differs from the verified candidate".into());
    }
    let file_hash = |path| {
        fs::File::open(path)
            .and_then(hash_reader)
            .map_err(|e| e.to_string())
    };
    if file_hash(packed.join(entry))? != candidate.sha256 {
        return Err("packaged executable SHA-256 differs from candidate".into());
    }

    // The inventory comes from the private directory freshly written by package_directory.
    let sums = fs::read_to_string(packed.join("SHA256SUMS")).map_err(|e| e.to_string())?;
    let files: Vec<_> = sums
        .lines()
        .map(|line| line.split_once("  ").ok_or("invalid release checksum"))
        .collect::<Result<_, _>>()?;
    let mut archive = NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let extracted = scratch.path().join("extracted");
    archive_round_trip(&packed, &files, &mut archive, &extracted)
        .map_err(|e| format!("native distribution archive: {e}"))?;
    if fs::read(extracted.join("SHA256SUMS")).map_err(|e| e.to_string())? != sums.as_bytes() {
        return Err("extracted checksum list differs from packaged list".into());
    }
    for (expected, name) in &files {
        if file_hash(extracted.join(name))? != *expected {
            return Err(format!("extracted file SHA-256 differs: {name}"));
        }
    }
    let exe = extracted.join(entry);
    let executable_hash = file_hash(exe.clone())?;
    let manifest_hash = file_hash(extracted.join(manifest_path))?;
    if executable_hash != candidate.sha256 || manifest_hash != candidate.build_manifest_sha256 {
        return Err("extracted executable or build manifest differs from candidate".into());
    }
    crate::native_build::link::validate(&exe, target)?;
    let observed = replay(
        &exe,
        &extracted,
        &manifest,
        &candidate.args,
        &candidate.stdin,
        &candidate.observed.stdout,
    )?;
    archive.rewind().map_err(|e| e.to_string())?;
    let archive_hash = hash_reader(archive.as_file_mut()).map_err(|e| e.to_string())?;
    archive
        .persist_noclobber(output)
        .map_err(|e| format!("could not save new archive: {e}"))?;
    Ok(json!({
        "schema":"cerune-project-release-distribution-v1", "verification_sha256":hash(&receipt_bytes),
        "application":candidate.application,"target":candidate.target,"archive":output,"archive_sha256":archive_hash,
        "extracted":{"entry":entry,"executable_sha256":executable_hash,"build_manifest_sha256":manifest_hash,
        "case":candidate.case,"args":candidate.args,"stdin":candidate.stdin,"observed":observed}
    }))
}

fn archive_round_trip(
    packed: &Path,
    files: &[(&str, &str)],
    output: &mut NamedTempFile,
    extracted: &Path,
) -> io::Result<()> {
    let mut tar = tar::Builder::new(GzEncoder::new(output.as_file_mut(), Compression::fast()));
    for name in files.iter().map(|(_, name)| *name).chain(["SHA256SUMS"]) {
        tar.append_path_with_name(packed.join(name), name)?;
    }
    tar.into_inner()?.finish()?;
    output.rewind()?;
    fs::create_dir(extracted)?;
    tar::Archive::new(GzDecoder::new(output.as_file_mut())).unpack(extracted)
}
