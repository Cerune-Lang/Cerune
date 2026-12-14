//! CLI orchestration; generation and external linking have separate contracts.
mod archive;
pub(super) mod file_connection;
mod generate;
pub(super) mod link;
pub(super) mod process_runtime;
pub(super) mod runtimes;
use cerune_lang::{codegen::x86_64::Target, runtime::arguments::Limits};
use std::{fs, path::PathBuf, time::Duration};

struct Options {
    output: PathBuf,
    target: Target,
    linker: PathBuf,
    process_runtime: Option<PathBuf>,
    db_runtime: Option<PathBuf>,
    tcp_runtime: Option<PathBuf>,
    ssa: super::SsaMode,
    sources: bool,
    timeout: Duration,
}
impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let (mut output, mut target, mut linker, mut timeout) = (None, None, None, None);
        let mut process_runtime = None;
        let mut db_runtime = None;
        let mut tcp_runtime = None;
        let (mut ssa, mut sources) = (false, false);
        let mut pass = None;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--target" if target.is_none() => {
                    let value = args.next().ok_or("missing target")?;
                    target = Some(Target::parse(&value).ok_or("unsupported native build target")?);
                }
                "--linker" if linker.is_none() => {
                    linker = Some(PathBuf::from(args.next().ok_or("missing Clang path")?))
                }
                "-o" | "--output" if output.is_none() => {
                    output = Some(PathBuf::from(
                        args.next().ok_or("missing output directory")?,
                    ))
                }
                "--process-runtime" if process_runtime.is_none() => {
                    process_runtime = Some(PathBuf::from(
                        args.next().ok_or("missing process runtime archive")?,
                    ));
                }
                "--db-runtime" if db_runtime.is_none() => {
                    db_runtime = Some(PathBuf::from(
                        args.next()
                            .filter(|s| !s.is_empty() && !s.starts_with("--"))
                            .ok_or("missing database runtime archive")?,
                    ));
                }
                "--tcp-runtime" if tcp_runtime.is_none() => {
                    tcp_runtime = Some(PathBuf::from(
                        args.next()
                            .filter(|s| !s.is_empty() && !s.starts_with("--"))
                            .ok_or("missing tcp runtime archive")?,
                    ));
                }
                "--ssa" if !ssa => ssa = true,
                "--pass" if pass.is_none() => {
                    pass = Some(args.next().ok_or("missing SSA pass name")?)
                }
                "--include-sources" if !sources => sources = true,
                "--link-timeout-seconds" if timeout.is_none() => {
                    let value = args.next().ok_or("missing link timeout")?;
                    let seconds = value
                        .parse::<u64>()
                        .ok()
                        .filter(|n| (1..=3600).contains(n))
                        .filter(|_| value.bytes().all(|b| b.is_ascii_digit()))
                        .ok_or("link timeout must be a decimal integer from 1 to 3600")?;
                    timeout = Some(Duration::from_secs(seconds));
                }
                _ => return Err(format!("unexpected or duplicate native build option {arg}")),
            }
        }
        let target = target.ok_or("build native requires --target")?;
        let linker = linker
            .ok_or("build native requires --linker <path-to-clang>; PATH discovery is not used")?;
        let output = output.ok_or("build native requires -o <new-directory>")?;
        if linker.as_os_str().is_empty() || output.as_os_str().is_empty() {
            return Err("expected nonempty linker and output paths".into());
        }
        Ok(Self {
            output,
            target,
            linker,
            process_runtime,
            db_runtime,
            tcp_runtime,
            ssa: super::SsaMode::new(ssa, pass.as_deref())?,
            sources,
            timeout: timeout.unwrap_or(Duration::from_secs(60)),
        })
    }
    fn validate_paths(&mut self) -> Result<(), String> {
        let linker = fs::canonicalize(&self.linker)
            .map_err(|e| format!("linker-unavailable: {}: {e}", self.linker.display()))?;
        #[cfg(windows)]
        if linker
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
        {
            return Err("unsupported-linker: select a Clang executable, not a shell script".into());
        }
        if !linker.is_file() {
            return Err("linker-unavailable: expected a Clang executable file".into());
        }
        match fs::symlink_metadata(&self.output) {
            Ok(_) => return Err("native build output already exists".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        self.linker = linker;
        Ok(())
    }
}

pub(super) fn run(
    mut args: impl Iterator<Item = String>,
    project_build: Option<super::project_cli::Build>,
    string_limit: u64,
    array_limit: u64,
    limits: Limits,
    call_depth_limit: std::num::NonZeroU32,
) -> Result<(), String> {
    let (options, source, project_record) = if let Some(build) = project_build {
        let mut options = Options::parse(args)?;
        let list = super::project::read_targets(&build.manifest)?;
        let target = list.application(&build.name)?;
        let mut profile_record = None;
        if let Some(name) = &build.profile {
            let profile = list.native_profile(name)?;
            if options.ssa.enabled() {
                return Err(
                    "--profile selects transformations; remove --ssa or choose an SSA profile"
                        .into(),
                );
            }
            options.ssa = super::SsaMode::new(profile.uses_ssa(), None)?;
            profile_record = Some(profile.record(name));
        }
        let mut plan = serde_json::json!({
            "schema": "cerune-project-native-build-plan-v1",
            "project": list.project.name, "application": build.name, "entry": target.entry,
            "manifest": build.manifest, "roots": list.roots,
            "allow_read": super::project::manifest_directory(&build.manifest),
            "route": "native", "target": options.target.triple(),
            "linker": options.linker, "output": options.output,
            "process_runtime": options.process_runtime, "ssa": options.ssa.enabled(),
            "include_sources": options.sources, "link_timeout_seconds": options.timeout.as_secs(),
            "string_heap_limit": string_limit, "array_heap_limit": array_limit,
            "argument_count_limit": limits.max_count, "argument_byte_limit": limits.max_bytes,
            "call_depth_limit": call_depth_limit
        });
        if options.ssa.pass().is_some() {
            plan["optimization_passes"] = serde_json::json!(options.ssa.passes());
        }
        if let Some(path) = &options.db_runtime {
            plan["db_runtime"] = serde_json::json!(path);
        }
        if let Some(path) = &options.tcp_runtime {
            plan["tcp_runtime"] = serde_json::json!(path);
        }
        if let Some(profile) = profile_record {
            plan["profile"] = profile;
        }
        if let Some(expected) = &build.source_sha256 {
            plan["expected_source_sha256"] = serde_json::json!(expected);
        }
        if let Some(expected) = &build.dependency_lock_sha256 {
            if !list.project.lock_dependencies {
                return Err("--dependency-lock-sha256 requires lock-dependencies = true".into());
            }
            plan["expected_dependency_lock_sha256"] = serde_json::json!(expected);
        }
        list.record_dependencies(&mut plan);
        let Some(grant) = build.grant else {
            println!(
                "{}",
                serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?
            );
            return Ok(());
        };
        options.validate_paths()?;
        let source = list.load_application(&build.manifest, &grant, &build.name)?;
        let digest = super::project_cli::checked_digest(
            &source,
            build.source_sha256.as_deref(),
            build.dependency_lock_sha256.as_deref(),
        )?;
        let mut record = serde_json::json!({"plan": plan, "source_sha256": digest});
        if let Some(hash) = &source.dependency_lock_sha256 {
            record["dependency_lock_sha256"] = hash.clone().into();
        }
        (options, source, Some(record))
    } else {
        if args.next().as_deref() != Some("native") {
            return Err("build requires an explicit route (ir, vm or native)".into());
        }
        let input: PathBuf = args
            .next()
            .ok_or("build native requires a source file")?
            .into();
        let mut options = Options::parse(args)?;
        options.validate_paths()?;
        let source = super::read_source(&input)?;
        (options, source, None)
    };
    let hir = super::ir_for(&source, string_limit, array_limit)?;
    cerune_lang::codegen::x86_64::check_executor_calls(&hir).map_err(|d| source.render(&d))?;
    let process = match (hir.first_process_span(), options.process_runtime.as_deref()) {
        (Some(span),None)=>return Err(source.render(&cerune_lang::diagnostic::Diagnostic::new(
            "subprocess Native build requires --process-runtime <archive>; no runtime is discovered implicitly",span))),
        (None,Some(_))=>return Err("--process-runtime requires a program containing subprocess operations".into()),
        (Some(_),Some(path))=>Some(process_runtime::snapshot(path,options.target)?),
        (None,None)=>None,
    };
    match (hir.first_database_span(), options.db_runtime.as_ref()) {
        (Some(span), None) => {
            return Err(source.render(&cerune_lang::diagnostic::Diagnostic::new(
                "SQLite Native build requires --db-runtime <archive>",
                span,
            )));
        }
        (None, Some(_)) => {
            return Err("--db-runtime requires a program containing database operations".into());
        }
        _ => {}
    }
    match (
        hir.first_tcp_call().map(|(_, span)| span),
        options.tcp_runtime.as_ref(),
    ) {
        (Some(span), None) => {
            return Err(source.render(&cerune_lang::diagnostic::Diagnostic::new(
                "TCP Native build requires --tcp-runtime <archive>",
                span,
            )));
        }
        (None, Some(_)) => {
            return Err("--tcp-runtime requires a program containing tcp operations".into());
        }
        _ => {}
    }
    let (mut runtimes, archives) = runtimes::Runtimes::snapshot(
        process,
        options.db_runtime.as_deref(),
        options.tcp_runtime.as_deref(),
        options.target,
    )?;
    // No external tools or filesystem output until the shared frontend/generator succeeds.
    let mut generated = generate::prepare(
        &source,
        &hir,
        options.target,
        options.ssa,
        options.sources,
        limits,
        call_depth_limit,
    )?;
    if generated.clock {
        let clock = cerune_lang::codegen::clock::runtime_c(false).into_bytes();
        runtimes.clock = Some(runtimes::clock_record(&clock));
        generated.files.push((runtimes::CLOCK, clock));
    }
    if runtimes.linked() {
        let runtime = generated
            .files
            .iter_mut()
            .find(|(n, _)| *n == "runtime.json")
            .unwrap();
        let mut record: serde_json::Value =
            serde_json::from_slice(&runtime.1).map_err(|e| e.to_string())?;
        if let Some(tcp) = &mut runtimes.tcp {
            runtimes::select_tcp_config(tcp, &record);
        }
        runtimes.write(&mut record, "cerune-native-runtime", "policy");
        record["cerune_runtime"] = runtimes.description().into();
        runtime.1 = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
        generated.files.extend(archives);
    }
    fs::create_dir(&options.output)
        .map_err(|e| format!("cannot create native build directory: {e}"))?;
    let output = fs::canonicalize(&options.output).map_err(|e| e.to_string())?;
    let write = |name: &str, bytes: &[u8]| -> Result<(), String> {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output.join(name))
            .map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())
    };
    for (name, bytes) in &generated.files {
        write(name, bytes)?;
    }
    let request = link::Request::clang(
        options.linker,
        options.target,
        &output,
        options.timeout,
        &runtimes,
    );
    write("link-plan.json", request.plan().as_bytes())?;
    let manifest = |status: &str, error: Option<&str>, executable_hash: Option<&str>| {
        let text = format!(
            "{{\n  \"schema\":\"cerune-native-build-v1\",\n  \"status\":{},\n  \"cerune_version\":{},\n  \"route\":\"native\",\n  \"target\":{},\n  \"executable\":{},\n  \"executed\":false,\n  \"optimization_passes\":[],\n  \"ssa\":{},\n  \"string_heap_limit\":{},\n  \"array_heap_limit\":{},\n  \"argument_count_limit\":{},\n  \"call_depth_limit\":{},\n  \"argument_byte_limit\":{},\n  \"sources_included\":{},\n  \"artifacts\":[{}],\n  \"link_plan\":\"link-plan.json\",\n  \"link_result\":\"link-result.json\",\n  \"runtime_policy\":\"target-system-runtime\",\n  \"file_connection\":{},\n  \"error\":{}\n}}\n",
            json(status),
            json(env!("CARGO_PKG_VERSION")),
            json(options.target.triple()),
            json(request.executable),
            options.ssa.enabled(),
            hir.string_heap_limit,
            hir.array_heap_limit,
            limits.max_count,
            call_depth_limit,
            limits.max_bytes,
            options.sources,
            generated
                .files
                .iter()
                .map(|(name, _)| json(name))
                .collect::<Vec<_>>()
                .join(","),
            generated.file_connection,
            error.map(json).unwrap_or("null".into())
        );
        if project_record.is_some() || runtimes.linked() || options.ssa.pass().is_some() {
            let mut record: serde_json::Value =
                serde_json::from_str(&text).expect("generated manifest JSON");
            record["optimization_passes"] = serde_json::json!(options.ssa.passes());
            if let Some(project) = &project_record {
                record["project"] = project.clone();
                if let Some(hash) = executable_hash {
                    record["project"]["executable_sha256"] = hash.into();
                }
            }
            runtimes.write(&mut record, "cerune-native-build", "runtime_policy");
            serde_json::to_string_pretty(&record).expect("generated manifest")
        } else {
            text
        }
    };
    write("manifest.json", manifest("building", None, None).as_bytes())?;
    let result = request.execute();
    // A failed link remains inspectable, and is never described as a successful build.
    let result = result.and_then(|()| {
        if project_record.is_none() {
            return Ok(None);
        }
        let file = fs::File::open(output.join(request.executable)).map_err(|e| e.to_string())?;
        crate::native_release::hash_reader(file)
            .map(Some)
            .map_err(|e| e.to_string())
    });
    let contents = match &result {
        Ok(hash) => manifest("success", None, hash.as_deref()),
        Err(e) => manifest("failed", Some(e), None),
    };
    write("manifest.tmp", contents.as_bytes())?;
    fs::rename(output.join("manifest.tmp"), output.join("manifest.json"))
        .map_err(|e| e.to_string())?;
    result
        .map(|_| ())
        .map_err(|e| format!("{e}; build records: {}", output.display()))
}

fn json(text: &str) -> String {
    use std::fmt::Write;
    let mut result = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c <= '\u{1f}' => write!(result, "\\u{:04x}", c as u32).unwrap(),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}
