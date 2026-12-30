//! Package an existing successful build; never compile, link, or execute it.
mod dependencies;
mod reports;
use super::native_build::runtimes::Runtimes;
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(crate) const FILE_LIMIT: u64 = 128 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 512 * 1024 * 1024;
pub(crate) const JSON_LIMIT: usize = 16 * 1024 * 1024;
const BASE: &[&str] = &[
    "program.ceir",
    "program.mir.txt",
    "program.lir.txt",
    "program.origins.s",
    "program.machine.txt",
    "program.object-map.txt",
    "program.origins.json",
    "runtime.json",
    "source-index.json",
    "program.o",
];
const SSA: &[&str] = &[
    "program.ssa.txt",
    "program.ssa-map.txt",
    "program.ssa-lowered.mir.txt",
    "program.ssa-lowered-map.txt",
];
const RECORDS: &[&str] = &[
    "manifest.json",
    "link-plan.json",
    "link-result.json",
    "version.stdout.log",
    "version.stderr.log",
    "version.result.json",
    "link.stdout.log",
    "link.stderr.log",
    "link.result.json",
    "program.link.map",
];

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    if args.next().as_deref() != Some("native") {
        return Err("release requires the explicit route native".into());
    }
    let input = PathBuf::from(
        args.next()
            .ok_or("release native requires a build directory")?,
    );
    let mut output = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-o" | "--output" if output.is_none() => {
                output = Some(PathBuf::from(
                    args.next().ok_or("missing output directory")?,
                ))
            }
            _ => {
                return Err(format!(
                    "unexpected or duplicate native release option {arg}; target and build options come from the saved build"
                ));
            }
        }
    }
    let output = output.ok_or("release native requires -o <new-directory>")?;
    package_directory(&input, &output)
}

pub(crate) fn package_directory(input: &Path, output: &Path) -> Result<(), String> {
    if fs::symlink_metadata(output).is_ok() {
        return Err("native release output already exists".into());
    }
    let metadata = fs::symlink_metadata(input).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err("release input must be a regular build directory, not a link".into());
    }
    let input = fs::canonicalize(input).map_err(|e| e.to_string())?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| format!("release output parent: {e}"))?;
    if parent.starts_with(&input) {
        return Err("release output must be outside its input build directory".into());
    }
    let mut remaining = TOTAL_LIMIT;
    let mut report_space = reports::TOTAL;
    let mut reports = BTreeMap::new();
    let manifest_bytes = read(&input.join("manifest.json"), &mut remaining)?;
    let manifest = parse(&manifest_bytes)?;
    let (target, executable, expected) = validate_manifest(&manifest)?;
    let mut files = BTreeMap::new();
    files.insert("manifest.json".to_owned(), manifest_bytes);
    for name in &expected {
        if let Some(limit) = reports::limit(name) {
            let report = reports::Report::inspect(&input.join(name), limit, &mut report_space)?;
            if name == "program.link.map" && report.size == 0 {
                return Err("empty link map".into());
            }
            reports.insert(format!("build/{name}"), report);
        } else if name != "manifest.json" {
            files.insert(name.clone(), read(&input.join(name), &mut remaining)?);
        }
    }
    // A fixed allowlist prevents path traversal and accidental inclusion of unrelated files.
    let found = fs::read_dir(&input)
        .map_err(|e| e.to_string())?
        .map(|entry| {
            entry
                .map_err(|e| e.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "non-UTF-8 build filename".to_owned())
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    if found != expected {
        return Err("build directory contains missing or unexpected files".into());
    }
    validate_records(&files, target, executable)?;
    let file_connection = super::native_build::file_connection::validate(
        &manifest,
        &parse(&files["runtime.json"])?,
        target,
    )?;
    let runtimes = Runtimes::read(&manifest)?;
    runtimes.validate(&files, target)?;
    let mut requirements = dependencies::inspect(&files[executable], target)?;
    requirements["file_connection"] = file_connection.clone();
    if runtimes.linked() {
        runtimes.write(&mut requirements, "cerune-native-requirements", "policy");
        requirements["libraries_bundled"] = json!(runtimes.has_archives());
        requirements["system_libraries_bundled"] = json!(false);
    }
    #[cfg(unix)]
    if target == Target::X86_64UnknownLinuxGnu {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(input.join(executable))
            .map_err(|e| e.to_string())?
            .permissions()
            .mode()
            & 0o111
            == 0
        {
            return Err("build executable lacks execute permission".into());
        }
    }
    let mut payload: BTreeMap<String, Vec<u8>> = files
        .into_iter()
        .map(|(name, data)| (format!("build/{name}"), data))
        .collect();
    payload.insert("runtime-requirements.json".into(), encoded(&requirements)?);
    payload.insert(
        "README.md".into(),
        guide(target, executable, false, &file_connection, &runtimes).into_bytes(),
    );
    payload.insert(
        "README.en.md".into(),
        guide(target, executable, true, &file_connection, &runtimes).into_bytes(),
    );
    payload.insert(
        "CERUNE-LICENSE-MIT".into(),
        include_bytes!("../LICENSE-MIT").to_vec(),
    );
    payload.insert(
        "CERUNE-LICENSE-APACHE".into(),
        include_bytes!("../LICENSE-APACHE").to_vec(),
    );
    let entry_path = format!("build/{executable}");
    // Merge the two inventories in the same path order as older packages.
    let inventory: BTreeMap<_, _> = payload
        .iter()
        .map(|(name, bytes)| (name, (bytes.len() as u64, hash(bytes))))
        .chain(
            reports
                .iter()
                .map(|(name, report)| (name, (report.size, report.digest.clone()))),
        )
        .collect();
    let mut entries = Vec::with_capacity(inventory.len());
    let mut sums = String::new();
    for (name, (size, digest)) in inventory {
        sums.push_str(&format!("{digest}  {name}\n"));
        entries.push(json!({
            "path": name, "bytes": size, "sha256": digest,
            "executable": name == &entry_path,
        }));
    }
    let mut release_record = json!({
        "schema":"cerune-native-release-v1", "status":"success", "route":"native",
        "cerune_version":env!("CARGO_PKG_VERSION"), "build_cerune_version":manifest["cerune_version"],
        "target":target.triple(), "entry":entry_path,
        "build_manifest":"build/manifest.json", "runtime_requirements":"runtime-requirements.json",
        "runtime_policy":"target-system-runtime", "libraries_bundled":false,
        "compiled":false, "linked":false, "executed":false, "optimization_passes":manifest["optimization_passes"],
        "sources_included":manifest["sources_included"], "files":entries,
        "call_depth_limit":manifest["call_depth_limit"],
        "file_connection":file_connection
    });
    if runtimes.linked() {
        runtimes.write(
            &mut release_record,
            "cerune-native-release",
            "runtime_policy",
        );
        release_record["libraries_bundled"] = json!(runtimes.has_archives());
        release_record["system_libraries_bundled"] = json!(false);
    }
    let release = encoded(&release_record)?;
    sums.push_str(&format!("{}  release.json\n", hash(&release)));
    publish(output, &entry_path, &payload, &mut reports, &sums, &release)
}

// All input validation precedes directory creation. The last file is the
// success record, so any failed copy leaves an incomplete package.
fn publish(
    output: &Path,
    _entry_path: &str,
    payload: &BTreeMap<String, Vec<u8>>,
    reports: &mut BTreeMap<String, reports::Report>,
    sums: &str,
    release: &[u8],
) -> Result<(), String> {
    fs::create_dir(output).map_err(|e| format!("cannot create release directory: {e}"))?;
    fs::create_dir(output.join("build")).map_err(|e| e.to_string())?;
    for (name, bytes) in payload {
        write(&output.join(name), bytes)?;
    }
    for (name, report) in reports.iter_mut() {
        let path = output.join(name);
        fs::File::create_new(&path)
            .and_then(|file| report.copy_to(file))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    #[cfg(unix)]
    for name in payload.keys().chain(reports.keys()) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if name == _entry_path { 0o755 } else { 0o644 };
        fs::set_permissions(output.join(name), fs::Permissions::from_mode(mode))
            .map_err(|e| e.to_string())?;
    }
    finish_release(output, sums, release)
}

pub(crate) fn finish_release(output: &Path, sums: &str, release: &[u8]) -> Result<(), String> {
    write(&output.join("SHA256SUMS"), sums.as_bytes())?;
    // A short write must not leave a partial release.json at its final path.
    let mut marker = tempfile::Builder::new();
    marker.prefix(".cerune-release-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        marker.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut record = marker.tempfile_in(output).map_err(|e| e.to_string())?;
    record
        .write_all(release)
        .map_err(|e| format!("release.json: {e}"))?;
    record
        .persist_noclobber(output.join("release.json"))
        .map_err(|e| format!("release.json: {e}"))?;
    Ok(())
}
pub(crate) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}
fn open_input(path: &Path, limit: u64, remaining: u64) -> Result<(fs::File, u64), String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(format!(
            "expected a regular non-link build file: {}",
            path.display()
        ));
    }
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size > limit {
        return Err(format!(
            "release input size limit exceeded: {} ({size} bytes, file limit {limit} bytes)",
            path.display()
        ));
    }
    if size > remaining {
        return Err(format!(
            "release input size limit exceeded: {} ({size} bytes, {remaining} bytes remaining in total)",
            path.display()
        ));
    }
    Ok((file, size))
}

pub(crate) fn read(path: &Path, remaining: &mut u64) -> Result<Vec<u8>, String> {
    let limit = if path.extension().is_some_and(|ext| ext == "json") {
        JSON_LIMIT as u64
    } else {
        FILE_LIMIT
    };
    let (file, size) = open_input(path, limit, *remaining)?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 != size {
        return Err(format!("release input size changed: {}", path.display()));
    }
    *remaining -= size;
    Ok(bytes)
}
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|e| format!("{}: {e}", path.display()))
}
fn parse(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > JSON_LIMIT {
        return Err("release JSON size limit exceeded".into());
    }
    serde_json::from_slice(bytes).map_err(|e| format!("invalid build JSON: {e}"))
}
fn encoded(value: &Value) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|e| e.to_string())
}
pub(crate) fn hash_reader(mut reader: impl Read) -> std::io::Result<String> {
    let mut digest = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(hex_digest(&digest.finalize()))
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    hex_digest(&Sha256::digest(bytes))
}

fn hex_digest(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(64);
    for &byte in digest {
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 15)]));
    }
    text
}
fn require(value: &Value, key: &str, expected: Value) -> Result<(), String> {
    if value.get(key) != Some(&expected) {
        return Err(format!(
            "invalid build record field {key}: expected {expected}"
        ));
    }
    Ok(())
}
pub(crate) fn validate_manifest(
    m: &Value,
) -> Result<(Target, &'static str, BTreeSet<String>), String> {
    let runtimes = Runtimes::read(m)?;
    for (key, value) in [
        ("status", json!("success")),
        ("route", json!("native")),
        ("executed", json!(false)),
        ("error", Value::Null),
        ("runtime_policy", json!(runtimes.policy())),
        ("link_plan", json!("link-plan.json")),
        ("link_result", json!("link-result.json")),
    ] {
        require(m, key, value)?;
    }
    for (pin, measured, label) in [
        ("expected_source_sha256", "source_sha256", "source"),
        (
            "expected_dependency_lock_sha256",
            "dependency_lock_sha256",
            "dependency lock",
        ),
    ] {
        if let Some(expected) = m["project"]["plan"].get(pin)
            && (!expected
                .as_str()
                .is_some_and(super::project_cli::valid_digest)
                || expected != &m["project"][measured])
        {
            return Err(format!(
                "project {label} SHA-256 differs from the build plan"
            ));
        }
    }
    if m["cerune_version"].as_str().is_none_or(str::is_empty) {
        return Err("missing build Cerune version".into());
    }
    for key in [
        "string_heap_limit",
        "array_heap_limit",
        "argument_count_limit",
        "argument_byte_limit",
    ] {
        if m[key].as_u64().is_none() {
            return Err(format!("invalid build limit {key}"));
        }
    }
    // Older builds have no recorded limit. Preserve that absence; never invent a default.
    if let Some(limit) = m.get("call_depth_limit")
        && limit
            .as_u64()
            .is_none_or(|n| !(1..=u64::from(super::call_depth_cli::MAX)).contains(&n))
    {
        return Err("invalid build limit call_depth_limit".into());
    }
    let target = m["target"]
        .as_str()
        .and_then(Target::parse)
        .ok_or("unsupported build target")?;
    let executable = match target {
        Target::X86_64UnknownLinuxGnu => "program",
        Target::X86_64PcWindowsMsvc => "program.exe",
    };
    require(m, "executable", json!(executable))?;
    let ssa = m["ssa"].as_bool().ok_or("missing build SSA selection")?;
    let sources = m["sources_included"]
        .as_bool()
        .ok_or("missing source inclusion selection")?;
    let mut artifacts: BTreeSet<String> = BASE.iter().map(|s| s.to_string()).collect();
    if runtimes.clock.is_some() {
        artifacts.insert(super::native_build::runtimes::CLOCK.into());
    }
    artifacts.extend(runtimes.archives(target).into_iter().map(str::to_owned));
    if m["optimization_passes"] != json!([]) {
        use cerune_lang::mir::ssa::Pass;
        let pass = Pass::ALL
            .into_iter()
            .find(|p| m["optimization_passes"] == json!([p.name()]))
            .ok_or("invalid optimization_passes")?;
        if !ssa {
            return Err("optimization requires SSA".into());
        }
        artifacts.extend(crate::ssa_cli::files(pass).iter().map(|s| s.to_string()));
    }
    if ssa {
        artifacts.extend(SSA.iter().map(|s| s.to_string()));
    }
    if sources {
        artifacts.insert("sources.json".into());
    }
    let recorded = m["artifacts"].as_array().ok_or("missing build artifacts")?;
    let recorded_set = recorded
        .iter()
        .map(|v| v.as_str().map(str::to_owned).ok_or("invalid artifact name"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if recorded_set != artifacts || recorded.len() != artifacts.len() {
        return Err("invalid build artifact inventory".into());
    }
    artifacts.extend(RECORDS.iter().map(|s| s.to_string()));
    artifacts.insert(executable.into());
    Ok((target, executable, artifacts))
}
fn validate_records(
    files: &BTreeMap<String, Vec<u8>>,
    target: Target,
    executable: &str,
) -> Result<(), String> {
    let result = parse(&files["link-result.json"])?;
    require(&result, "schema", json!("cerune-link-result-v1"))?;
    require(&result, "status", json!("success"))?;
    require(&result, "executed", json!(false))?;
    for phase in ["version", "link"] {
        let result = parse(&files[&format!("{phase}.result.json")])?;
        require(&result, "phase", json!(phase))?;
        require(&result, "exit_code", json!(0))?;
        if result.get("error").is_some() {
            return Err("failed linker phase record".into());
        }
    }
    let runtimes = Runtimes::read(&parse(&files["manifest.json"])?)?;
    let plan = parse(&files["link-plan.json"])?;
    for (key, value) in [
        ("schema", json!(runtimes.schema("cerune-link-plan"))),
        ("target", json!(target.triple())),
        ("input", json!("program.o")),
        ("output", json!(executable)),
    ] {
        require(&plan, key, value)?;
    }
    let runtime = parse(&files["runtime.json"])?;
    for (key, value) in [
        ("schema", json!(runtimes.schema("cerune-native-runtime"))),
        ("policy", json!(runtimes.policy())),
        ("target", json!(target.triple())),
        ("system_libraries_bundled", json!(false)),
    ] {
        require(&runtime, key, value)?;
    }
    // Validate JSON syntax without interpreting observation formats as an executable Image.
    for (name, bytes) in files {
        if name.ends_with(".json") {
            parse(bytes)?;
        }
    }
    Ok(())
}
fn guide(
    target: Target,
    executable: &str,
    english: bool,
    file_connection: &Value,
    runtimes: &Runtimes,
) -> String {
    let command = match target {
        Target::X86_64UnknownLinuxGnu => format!("./build/{executable}"),
        Target::X86_64PcWindowsMsvc => format!(".\\build\\{executable}"),
    };
    let mut flags = Vec::new();
    if runtimes.process.is_some() {
        flags.push("--process-config <json>");
    }
    if runtimes.database.is_some() {
        flags.push("--db-config <json>");
    }
    if runtimes.tcp.is_some() {
        flags.push("--tcp-config <json>");
    }
    if file_connection["enabled"] == true {
        flags.push("--file-root <directory>");
    }
    let command = if flags.is_empty() && runtimes.clock.is_some() {
        command
    } else if flags.is_empty() {
        format!("{command} 3")
    } else {
        format!(
            "{command} --cerune-runtime-v1 {} --{}",
            flags.join(" "),
            if runtimes.linked() {
                " <arguments...>"
            } else {
                ""
            }
        )
    };
    let mut files = file_guide(target, executable, english, file_connection);
    if runtimes.linked() {
        files = files
            .replace(" or interpret the file startup marker", "")
            .replace(
                "ファイル接続を生成せず、ファイル接続用の起動マーカーを解釈しません",
                "ファイル接続を生成しません",
            );
        if runtimes.clock.is_some() {
            files.push_str(if english {"The program reads elapsed nanoseconds. To replay readings, put --clock-samples-ns 0,19 after --cerune-runtime-v1 and before --. Supply a value for each clock read. See build/clock-runtime.c and runtime-requirements.json for the linked code and its SHA-256.\n\n"} else {"時計は初回からの経過時間をナノ秒で返します。時刻を再生する場合は --cerune-runtime-v1 と -- の間に --clock-samples-ns 0,19 のように読取り回数分の値を指定します。時計のコードは build/clock-runtime.c、SHA-256 は runtime-requirements.json で確認できます。\n\n"});
        }
        files.push_str(&super::native_build::process_runtime::guide(
            english,
            runtimes.process.is_some(),
        ));
        if runtimes.database.is_some() {
            files.push_str(if english { "This executable statically links the SQLite runtime. Supply a cerune-sqlite-config-v1 JSON file at execution to select the database, permissions and limits. The archive hash is in runtime-requirements.json.\n\n" } else { "実行ファイルは SQLite runtime を静的にリンクしています。起動時に cerune-sqlite-config-v1 の JSON で DB、操作権限、上限を指定します。リンクしたアーカイブの SHA-256 は runtime-requirements.json で確認できます。\n\n" });
        }
        if runtimes.tcp.is_some() {
            files.push_str(if english { "This executable statically links the TCP runtime. Pass --tcp-config at startup. Use cerune-tcp-config-v1 for clients, v2 for listeners or v3 with a TLS-enabled runtime for secure clients. Keep operator settings outside the package. The archive hash is in runtime-requirements.json.\n\n" } else { "実行ファイルは TCP runtime を静的にリンクしています。起動時に --tcp-config で配布物の外にある設定を指定します。接続には cerune-tcp-config-v1、待受には v2、TLS 対応ランタイムで暗号化通信を使うときは v3 を選びます。リンクしたアーカイブの SHA-256 は runtime-requirements.json で確認できます。\n\n" });
        }
    }
    if english {
        format!(
            "# Native distribution\n\n[日本語](README.md)\n\nTarget: {}. Entry: build/{executable}. From this directory, run the entry with your program arguments, for example:\n\n    {command}\n\n{files}No Cerune compiler or Clang is needed to run it. The target OS must supply the dependencies recorded in runtime-requirements.json, including their own transitive dependencies. The direct list records binary dependencies; file_connection records Cerune connection requirements. Neither is a tested minimum OS or a guarantee of compatibility. No system libraries are bundled.\n\nCopy the whole directory. Preserve execute permission on Linux (chmod +x build/program if transferred through Windows). SHA256SUMS covers all payload files and release.json; verify it with sha256sum -c SHA256SUMS or a SHA-256 tool such as Get-FileHash. These hashes detect changed contents; they are not signatures or proof of provenance.\n\nThe build/ files are unchanged snapshots, including generation stages and failure-origin maps. Paths in link logs describe the original build environment. Packaging performs no compilation, link, execution, stripping, or optimization. Source contents are included only if selected at build time, but code literals, filenames and local toolchain paths may still appear. See release.json for the source-inclusion choice and file inventory.\n",
            target.triple()
        )
    } else {
        format!(
            "# Native配布物\n\n[English](README.en.md)\n\ntarget: {}。実行入口: build/{executable}。このディレクトリから、用途に応じた引数で実行します。例：\n\n    {command}\n\n{files}実行にCeruneコンパイラ・Clangは不要です。対象OSにはruntime-requirements.jsonの依存物と、その依存先が必要です。directは実行ファイルの直接依存、file_connectionはCerune接続の必要条件を示します。検証済み最低OSや互換性の保証ではありません。システムライブラリは同梱しません。\n\nディレクトリ全体をコピーします。Linuxでは実行権限を保ってください（Windows経由の転送時はchmod +x build/program）。SHA256SUMSはpayload全体とrelease.jsonを対象とします。sha256sum -c SHA256SUMSまたはGet-FileHash等のSHA-256ツールで確認できます。ハッシュは内容の変更検知であり、署名や出自の証明ではありません。\n\nbuild/には生成過程・停止出自を含む元のバイト列を保持します。リンク記録内のパスは元の構築環境の履歴です。配布処理はコンパイル・リンク・実行・strip・最適化を行いません。本文はbuild時の選択を引き継ぎますが、省略時もリテラル・ファイル名・toolchainのローカルパスは含まれることがあります。本文同梱の有無と一覧はrelease.jsonに記録します。\n",
            target.triple()
        )
    }
}

fn file_guide(target: Target, executable: &str, english: bool, contract: &Value) -> String {
    let Some(enabled) = contract["enabled"].as_bool() else {
        return if english {
            "File connection requirements were not recorded in this older build; absence is not proof that file operations are unused. Consult the program provider before execution.\n\n".into()
        } else {
            "旧buildではファイル接続の要件が未記録です。未使用を意味しません。実行前にプログラムの提供元へ確認してください。\n\n".into()
        };
    };
    if !enabled {
        return if english {
            "This build does not generate a file connection or interpret the file startup marker.\n\n".into()
        } else {
            "このbuildはファイル接続を生成せず、ファイル接続用の起動マーカーを解釈しません。\n\n"
                .into()
        };
    }
    let command = match target {
        Target::X86_64UnknownLinuxGnu => format!("./build/{executable}"),
        Target::X86_64PcWindowsMsvc => format!(".\\build\\{executable}"),
    };
    let os = match (target, english) {
        (Target::X86_64UnknownLinuxGnu, true) => "Linux reads require /proc/self/fd (procfs).",
        (Target::X86_64UnknownLinuxGnu, false) => {
            "Linuxの読取りには/proc/self/fd（procfs）が必要です。"
        }
        (Target::X86_64PcWindowsMsvc, true) => {
            "Windows requires NtCreateFile from ntdll.dll, resolved dynamically; this requirement does not come from the PE import table."
        }
        (Target::X86_64PcWindowsMsvc, false) => {
            "Windowsはntdll.dllのNtCreateFileを動的に解決します。この要件はPE import tableから得たものではありません。"
        }
    };
    if english {
        format!(
            "This build includes file-connection contract cerune-native-file-connection-v1. Select an existing working directory explicitly at execution time, replacing <directory>; build/release never select or open it:\n\n    {command} --cerune-runtime-v1 --file-root <directory> -- <program-arguments...>\n\nOnly a leading marker enables configuration; everything after -- is passed to the program unchanged. With no root configured, a file operation stops with file-v1/unconfigured. Existing files are not overwritten. {os} The metadata describes requirements; it neither configures execution nor verifies the deployment environment.\n\n"
        )
    } else {
        format!(
            "このbuildはcerune-native-file-connection-v1のファイル接続を含みます。<directory>を既存の作業ディレクトリへ置き換え、実行時に明示します。build/releaseは接続先を選択・openしません。\n\n    {command} --cerune-runtime-v1 --file-root <directory> -- <プログラム引数...>\n\n先頭のマーカーがある場合だけ設定を解釈し、--以降はそのままプログラム引数にします。root未設定でファイル操作を行うとfile-v1/unconfiguredで停止します。既存ファイルは上書きしません。{os} 記録は必要条件を示すもので、実行設定の変更や配布先の検証は行いません。\n\n"
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_report_changed_after_inspection_prevents_publication() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("program.machine.txt");
        let out = dir.path().join("package");
        std::fs::write(&input, b"old").unwrap();
        let mut remaining = 3;
        let report = super::reports::Report::inspect(&input, 3, &mut remaining).unwrap();
        let mut reports = super::BTreeMap::from([("build/program.machine.txt".into(), report)]);
        std::fs::write(&input, b"new").unwrap();
        let error = super::publish(
            &out,
            "build/program",
            &super::BTreeMap::new(),
            &mut reports,
            "",
            b"{}",
        )
        .unwrap_err();
        assert!(error.contains("changed after validation"));
        assert!(out.join("build").is_dir());
        assert!(!out.join("SHA256SUMS").exists());
        assert!(!out.join("release.json").exists());
    }

    #[test]
    fn sha256_records_keep_the_standard_lowercase_encoding() {
        assert_eq!(
            super::hash(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            super::hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
