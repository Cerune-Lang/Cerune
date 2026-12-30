#[cfg(any(unix, windows))]
#[path = "project/git_fetch.rs"]
mod git_fetch;
#[cfg(any(unix, windows))]
#[path = "project/registry_fetch.rs"]
mod registry_fetch;
#[cfg(any(target_os = "linux", windows))]
#[path = "project/saved_grants.rs"]
mod saved_grants;
use crate::project::{self, testing::Route};
use cerune_lang::{modules::Compilation, project::permissions::Requests};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub(crate) fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn set_digest(
    slot: &mut Option<String>,
    flag: &str,
    value: String,
) -> Result<(), String> {
    if !valid_digest(&value) {
        let command = if matches!(flag, "--source-sha256" | "--dependency-lock-sha256") {
            "check --sources"
        } else {
            "plan"
        };
        return Err(format!(
            "{flag} requires the lowercase SHA-256 from project {command}"
        ));
    }
    if slot.replace(value).is_some() {
        return Err(format!("duplicate {flag}"));
    }
    Ok(())
}

pub(super) fn check_permissions(
    policy: Option<&cerune_lang::project::permissions::Plan>,
    expected: &str,
) -> Result<(), String> {
    if policy.map(|p| p.sha256.as_str()) != Some(expected) {
        return Err("project run permissions differ from the approved SHA-256".into());
    }
    Ok(())
}

pub(crate) fn checked_digest(
    source: &Compilation,
    expected: Option<&str>,
    expected_lock: Option<&str>,
) -> Result<String, String> {
    if let Some(pin) = expected_lock {
        let hash = source
            .dependency_lock_sha256
            .as_deref()
            .ok_or("--dependency-lock-sha256 requires lock-dependencies = true")?;
        if pin != hash {
            return Err(format!(
                "project dependency lock SHA-256 mismatch: expected {pin}, loaded {hash}"
            ));
        }
    }
    let actual = project::source_sha256(source);
    if let Some(expected) = expected
        && expected != actual
    {
        return Err(format!(
            "project source SHA-256 mismatch: expected {expected}, loaded {actual}"
        ));
    }
    Ok(actual)
}

pub struct Application {
    name: String,
    manifest: PathBuf,
    grant: PathBuf,
    permissions_sha256: Option<String>,
    source_sha256: Option<String>,
    dependency_lock_sha256: Option<String>,
    saved_grant: Option<String>,
    pub route: Route,
}

pub struct Connections {
    pub file_root: Option<PathBuf>,
    pub processes: bool,
    pub database: bool,
    pub tcp: bool,
    pub ffi: bool,
}

impl Application {
    pub const USAGE: &str = "usage: cerune project run <name> --manifest <path> --allow-read <project-directory> [--route <route>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] [--permissions-sha256 <digest> | --saved-grant <name>] [run options] [-- <arguments...>]";
    pub fn connect(mut self, connections: Connections) -> Result<Loaded, String> {
        let expected = self.source_sha256.take();
        let lock = self.dependency_lock_sha256.take();
        let loaded = self.load_connection(connections)?;
        if expected.is_some() || lock.is_some() {
            checked_digest(&loaded.source, expected.as_deref(), lock.as_deref())?;
        }
        Ok(loaded)
    }

    fn load_connection(self, connections: Connections) -> Result<Loaded, String> {
        if let Some(name) = &self.saved_grant {
            if connections.ffi {
                return Err("saved file grants cannot connect C functions".into());
            }
            if connections.database {
                return Err("saved file grants cannot connect a database".into());
            }
            if connections.tcp {
                return Err("saved file grants cannot connect TCP endpoints".into());
            }
            #[cfg(any(target_os = "linux", windows))]
            return saved_grants::run(
                name,
                &self,
                connections.file_root.as_deref(),
                connections.processes,
            );
            #[cfg(not(any(target_os = "linux", windows)))]
            return Err(format!("saved file grant {name} requires Windows or Linux"));
        }
        let (source, requests) = self.load(&connections)?;
        Ok(Loaded {
            source,
            requests,
            files: FileRoot::Path(connections.file_root),
        })
    }

    fn load(self, connections: &Connections) -> Result<(Compilation, Option<Requests>), String> {
        let list = project::read_targets(&self.manifest)?;
        let policy = list.run_permissions(&self.manifest, &self.name)?;
        let Connections {
            processes,
            database,
            tcp,
            ffi,
            ..
        } = *connections;
        let files = connections.file_root.is_some();
        let attaching = files || processes || database || tcp || ffi;
        if ffi && policy.is_none() {
            return Err(
                "project run requires declared FFI permissions before using --ffi-config".into(),
            );
        }
        if database
            && policy
                .as_ref()
                .is_none_or(|p| p.requests.database.is_none())
        {
            return Err(
                "application requests no database connection in Cerune.permissions.toml".into(),
            );
        }
        if tcp && policy.is_none() {
            return Err(
                "project TCP connections require declared TCP permissions in Cerune.permissions.toml".into(),
            );
        }
        if self.permissions_sha256.is_some() || (policy.is_some() && attaching) {
            let expected = self.permissions_sha256.as_deref().ok_or(
                "pass --permissions-sha256 from project plan before connecting runtime resources",
            )?;
            check_permissions(policy.as_ref(), expected)?;
        }
        let requests = policy.map(|p| p.requests);
        if let Some(request) = &requests {
            if files && request.file_read.is_empty() && request.file_create.is_empty() {
                return Err("application requests no runtime files".into());
            }
            if tcp && request.tcp_targets.is_empty() && request.tcp_listeners.is_empty() {
                return Err("application requests no TCP targets".into());
            }
            if ffi && request.ffi_targets.is_empty() {
                return Err("application requests no FFI targets".into());
            }
            if processes && request.process_targets.is_empty() {
                return Err("application requests no process targets".into());
            }
        }
        Ok((
            list.load_application(&self.manifest, &self.grant, &self.name)?,
            requests,
        ))
    }

    pub fn parse(
        args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<Self, String> {
        let (name, manifest) = target_manifest(args, Self::USAGE)?;
        if args.next().as_deref() != Some(std::ffi::OsStr::new("--allow-read")) {
            return Err(Self::USAGE.into());
        }
        let grant = args
            .next()
            .filter(|p| !p.is_empty())
            .ok_or(Self::USAGE)?
            .into();
        let mut source_sha256 = None;
        let mut dependency_lock_sha256 = None;
        let mut permissions_sha256 = None;
        let mut saved_grant = None;
        let mut route = None;
        while let Some(option) = args.next_if(|s| {
            s == "--route"
                || s == "--source-sha256"
                || s == "--dependency-lock-sha256"
                || s == "--permissions-sha256"
                || s == "--saved-grant"
        }) {
            let value = args
                .next()
                .and_then(|s| s.into_string().ok())
                .ok_or(Self::USAGE)?;
            if option == "--route" {
                if route.replace(Route::parse(&value)?).is_some() {
                    return Err("duplicate --route".into());
                }
            } else if option == "--saved-grant" {
                if saved_grant.replace(value).is_some() {
                    return Err("duplicate --saved-grant".into());
                }
            } else if option == "--dependency-lock-sha256" {
                set_digest(
                    &mut dependency_lock_sha256,
                    "--dependency-lock-sha256",
                    value,
                )?;
            } else if option == "--source-sha256" {
                set_digest(&mut source_sha256, "--source-sha256", value)?;
            } else {
                set_digest(&mut permissions_sha256, "--permissions-sha256", value)?;
            }
        }
        if saved_grant.is_some() && permissions_sha256.is_some() {
            return Err("choose either --saved-grant or --permissions-sha256".into());
        }
        Ok(Self {
            saved_grant,
            name,
            manifest,
            grant,
            source_sha256,
            dependency_lock_sha256,
            permissions_sha256,
            route: route.unwrap_or_default(),
        })
    }
}

pub struct Loaded {
    pub source: Compilation,
    pub requests: Option<Requests>,
    pub files: FileRoot,
}

pub enum FileRoot {
    Path(Option<PathBuf>),
    #[cfg(any(windows, target_os = "linux"))]
    Approved(cerune_lang::runtime::files::Directory),
}

fn target_manifest(
    args: &mut impl Iterator<Item = OsString>,
    usage: &'static str,
) -> Result<(String, PathBuf), String> {
    let name = args
        .next()
        .ok_or(usage)?
        .into_string()
        .map_err(|_| "invalid Unicode in project target")?;
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--manifest")) {
        return Err(usage.into());
    }
    let manifest = args.next().filter(|p| !p.is_empty()).ok_or(usage)?.into();
    Ok((name, manifest))
}

pub struct Build {
    pub route: String,
    pub name: String,
    pub manifest: PathBuf,
    pub grant: Option<PathBuf>,
    pub profile: Option<String>,
    pub source_sha256: Option<String>,
    pub dependency_lock_sha256: Option<String>,
}

impl Build {
    pub fn parse(args: &mut impl Iterator<Item = OsString>) -> Result<Self, String> {
        const USAGE: &str = "usage: cerune project build native <name> --manifest <path> [--profile <name>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] (--plan | --allow-read <project-directory>) --target <triple> --linker <clang-path> -o <new-directory>";
        let route = args
            .next()
            .and_then(|s| s.into_string().ok())
            .ok_or(USAGE)?;
        let usage = match route.as_str() {
            "native" => USAGE,
            "ir" | "vm" => super::image_cli::PROJECT_BUILD,
            _ => return Err("project build requires an explicit route (ir, vm or native)".into()),
        };
        let (name, manifest) = target_manifest(args, usage)?;
        manifest
            .to_str()
            .ok_or("project build manifest path must be UTF-8")?;
        let mut profile = None;
        let mut source_sha256 = None;
        let mut dependency_lock_sha256 = None;
        let grant = loop {
            match args.next().as_deref().and_then(|arg| arg.to_str()) {
                Some("--profile") if route == "native" && profile.is_none() => {
                    let value = args.next().ok_or(usage)?.into_string().map_err(|_| usage)?;
                    if !cerune_lang::project::identifier(&value) {
                        return Err(usage.into());
                    }
                    profile = Some(value);
                }
                Some("--dependency-lock-sha256") => {
                    let value = args.next().ok_or(usage)?.into_string().map_err(|_| usage)?;
                    set_digest(
                        &mut dependency_lock_sha256,
                        "--dependency-lock-sha256",
                        value,
                    )?;
                }
                Some("--source-sha256") => {
                    let value = args.next().ok_or(usage)?.into_string().map_err(|_| usage)?;
                    set_digest(&mut source_sha256, "--source-sha256", value)?;
                }
                Some("--plan") if route == "native" => break None,
                Some("--allow-read") => {
                    break Some(args.next().filter(|p| !p.is_empty()).ok_or(usage)?.into());
                }
                _ => return Err(usage.into()),
            }
        };
        Ok(Self {
            route,
            name,
            manifest,
            grant,
            source_sha256,
            dependency_lock_sha256,
            profile,
        })
    }
}

#[cfg(any(unix, windows))]
fn graph(args: &[String], json: bool) -> Result<(), String> {
    const USAGE: &str = "usage: cerune project graph <name> --manifest <path> --allow-read <project-directory> [--json]";
    let [name, flag, manifest, allow, grant] = args else {
        return Err(USAGE.into());
    };
    if flag != "--manifest" || allow != "--allow-read" || manifest.is_empty() || grant.is_empty() {
        return Err(USAGE.into());
    }
    let graph = cerune_lang::project::project_graph(Path::new(manifest), Path::new(grant), name)?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&graph).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "{} / {} ({}) -> #{}",
        graph.project, graph.target, graph.kind, graph.entry
    );
    for (path, package) in &graph.packages {
        let version = package.version.as_deref().unwrap_or("-");
        println!("package {path}  {} {version}", package.name);
        for (alias, dependency) in &package.dependencies {
            println!("  {alias} -> {dependency}");
        }
    }
    for file in &graph.sources.files {
        println!("#{} {}", file.id, file.name);
    }
    for edge in &graph.imports {
        let visibility = if edge.public { "pub " } else { "" };
        println!(
            "#{} -> #{}  {visibility}import {:?} as {}  [{}..{}]",
            edge.from, edge.to, edge.path, edge.alias, edge.byte_start, edge.byte_end
        );
    }
    Ok(())
}

#[cfg(any(unix, windows))]
fn inspect_lock(manifest: &Path, grant: &Path, mode: &str, json: bool) -> Result<(), String> {
    if mode == "--check" {
        let list = cerune_lang::project::read_targets(manifest)?;
        if !list.project.lock_dependencies {
            return Err("project lock --check requires lock-dependencies = true".into());
        }
        let hash = list
            .checked_dependency_lock(manifest, grant)?
            .ok_or("missing dependency lock")?;
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "schema": "cerune-dependency-lock-check-v1",
                    "locked_sha256": hash,
                })
            );
        } else {
            println!("{hash}  Cerune.lock");
        }
        return Ok(());
    }

    let diff = cerune_lang::project::dependency_lock_diff(manifest, grant)?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&diff).map_err(|e| e.to_string())?
        );
    } else {
        println!("{}  Cerune.lock", diff.locked_sha256);
        println!("{}  candidate", diff.candidate_sha256);
        for change in diff.changes {
            print!("{} {} {:?}", change.action, change.section, change.key);
            if change.old_version != change.new_version {
                print!(
                    "  {:?} -> {:?}",
                    change.old_version.as_deref().unwrap_or("-"),
                    change.new_version.as_deref().unwrap_or("-")
                );
            }
            println!();
        }
    }
    Ok(())
}

#[cfg(any(unix, windows))]
#[path = "project/format_cli.rs"]
mod format_cli;

pub fn run(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let args = args
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "invalid Unicode in Cerune command line")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if args.first().is_some_and(|s| s == "fmt") {
        #[cfg(any(unix, windows))]
        return format_cli::run(&args[1..]);
        #[cfg(not(any(unix, windows)))]
        return Err("project fmt requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "lsp") {
        #[cfg(any(unix, windows))]
        return crate::lsp::run_project(&args[1..]);
        #[cfg(not(any(unix, windows)))]
        return Err("project lsp requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "catalog") {
        const USAGE: &str = "usage: cerune project catalog --allow-read <package-directory> -o <new-catalog> <relative-package-file>...";
        let [_, grant_flag, directory, out_flag, output, files @ ..] = args.as_slice() else {
            return Err(USAGE.into());
        };
        if grant_flag != "--allow-read" || out_flag != "-o" || files.is_empty() {
            return Err(USAGE.into());
        }
        #[cfg(any(unix, windows))]
        return cerune_lang::project::write_package_catalog(
            Path::new(directory),
            files,
            Path::new(output),
        );
        #[cfg(not(any(unix, windows)))]
        return Err("project catalog requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "fetch") {
        #[cfg(any(unix, windows))]
        if args.get(1).is_some_and(|arg| arg == "--allow-registry") {
            return registry_fetch::run(&args[1..]);
        }
        #[cfg(any(unix, windows))]
        return git_fetch::run(&args[1..]);
        #[cfg(not(any(unix, windows)))]
        return Err("project fetch requires a supported host filesystem".into());
    }
    if let [verb, flag, manifest, allow, grant, mode, rest @ ..] = args.as_slice()
        && verb == "lock"
        && matches!(mode.as_str(), "--check" | "--diff")
    {
        if flag != "--manifest"
            || manifest.is_empty()
            || allow != "--allow-read"
            || grant.is_empty()
            || !(rest.is_empty() || matches!(rest, [arg] if arg == "--json"))
        {
            return Err("usage: cerune project lock --manifest <path> --allow-read <project-directory> (--check | --diff) [--json]".into());
        }
        #[cfg(any(unix, windows))]
        return inspect_lock(
            Path::new(manifest),
            Path::new(grant),
            mode,
            !rest.is_empty(),
        );
        #[cfg(not(any(unix, windows)))]
        return Err("project lock requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "lock" || s == "pack") {
        const USAGE: &str = "usage: cerune project (lock | pack) --manifest <path> --allow-read <project-directory> -o <new-file>";
        let [
            _,
            manifest_flag,
            manifest,
            grant_flag,
            grant,
            output_flag,
            output,
        ] = args.as_slice()
        else {
            return Err(USAGE.into());
        };
        if manifest_flag != "--manifest" || grant_flag != "--allow-read" || output_flag != "-o" {
            return Err(USAGE.into());
        }
        #[cfg(any(unix, windows))]
        if args[0] == "pack" {
            let hash = cerune_lang::project::pack_libraries(
                Path::new(manifest),
                Path::new(grant),
                Path::new(output),
            )?;
            println!("{hash}  {output}");
            return Ok(());
        }
        #[cfg(any(unix, windows))]
        return cerune_lang::project::write_dependency_lock(
            Path::new(manifest),
            Path::new(grant),
            Path::new(output),
        );
        #[cfg(not(any(unix, windows)))]
        return Err("project lock and pack require a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "grant") {
        #[cfg(any(target_os = "linux", windows))]
        return saved_grants::command(&args[1..]);
        #[cfg(not(any(target_os = "linux", windows)))]
        return Err("saved file grants require Windows or Linux".into());
    }
    if args.first().is_some_and(|s| s == "init") {
        const USAGE: &str = "usage: cerune project init <new-directory>";
        let [_, directory] = args.as_slice() else {
            return Err(USAGE.into());
        };
        if directory.is_empty() || directory.starts_with('-') {
            return Err(USAGE.into());
        }
        project::create_project(Path::new(directory))?;
        println!(
            "Created {}",
            Path::new(directory).join("Cerune.toml").display()
        );
        return Ok(());
    }
    let (args, json) = match args.last().map(String::as_str) {
        Some("--json") => (&args[..args.len() - 1], true),
        _ => (&args[..], false),
    };
    if args.first().is_some_and(|s| s == "plan") {
        return plan(&args[1..], json);
    }
    if args.first().is_some_and(|s| s == "graph") {
        #[cfg(any(unix, windows))]
        return graph(&args[1..], json);
        #[cfg(not(any(unix, windows)))]
        return Err("project graph requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "release") {
        #[cfg(any(unix, windows))]
        if args.get(1).is_some_and(|s| s == "package") {
            let [
                _,
                _,
                receipt_flag,
                receipt,
                build_flag,
                build,
                archive_flag,
                archive,
            ] = args
            else {
                return Err(project::release::package::USAGE.into());
            };
            if receipt_flag != "--receipt" || build_flag != "--build" || archive_flag != "--archive"
            {
                return Err(project::release::package::USAGE.into());
            }
            let report = project::release::package::run(
                Path::new(receipt),
                Path::new(build),
                Path::new(archive),
            )?;
            if json {
                println!("{report}");
            } else {
                println!("{report:#}");
            }
            return Ok(());
        }
        return release_command(&args[1..], json);
    }
    if args.first().is_some_and(|s| s == "matrix") {
        #[cfg(any(unix, windows))]
        return project::matrix::command(&args[1..], json);
        #[cfg(not(any(unix, windows)))]
        return Err("project matrix requires a supported host filesystem".into());
    }
    if args.first().is_some_and(|s| s == "test") {
        return test(&args[1..], json);
    }
    if let [command, option, file, allow, directory, tail @ ..] = args
        && (tail.is_empty() || tail == ["--sources"])
        && command == "check"
        && option == "--manifest"
        && allow == "--allow-read"
    {
        if !tail.is_empty() {
            let (list, sources) =
                project::check_target_sources(Path::new(file), Path::new(directory))?;
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "schema":"cerune-project-sources-v1", "project":list.project.name,
                        "checked":list.targets, "sources":sources
                    })
                );
            } else {
                for (name, target) in sources {
                    println!("source-sha256\t{name}\t{}", target.source_sha256);
                    if let Some(lock) = target.dependency_lock_sha256 {
                        println!("dependency-lock-sha256\t{name}\t{lock}");
                    }
                    for file in target.files {
                        println!(
                            "  file\t{}\t{}\t{}\t{}",
                            file.id, file.name, file.utf8_bytes, file.sha256
                        );
                    }
                }
            }
            return Ok(());
        }
        let list = project::check_targets(Path::new(file), Path::new(directory))?;
        if json {
            println!(
                "{}",
                serde_json::json!({"schema":"cerune-project-check-v1","project":list.project.name,"checked":list.targets})
            );
        } else {
            for (name, target) in list.targets {
                println!("OK\t{name}\t{}", target.entry);
            }
        }
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "check") {
        return Err("usage: cerune project check --manifest <path> --allow-read <project-directory> [--sources] [--json]".into());
    }
    let [command, option, file] = args else {
        return Err("usage: cerune project list --manifest <path> [--json]".into());
    };
    if command != "list" || option != "--manifest" {
        return Err("usage: cerune project list --manifest <path> [--json]".into());
    }
    let list = project::read_targets(Path::new(file))?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&list).map_err(|e| e.to_string())?
        );
    } else {
        println!("project\t{}", list.project.name);
        for (name, target) in list.targets {
            let default = if list.project.default_target.as_ref() == Some(&name) {
                "\t(default)"
            } else {
                ""
            };
            println!("{name}\t{}\t{}{default}", target.kind, target.entry);
        }
    }
    Ok(())
}

fn plan(args: &[String], json: bool) -> Result<(), String> {
    const USAGE: &str =
        "usage: cerune project plan <name> --manifest <path> [--route <route>] [--json]";
    let [name, flag, manifest, options @ ..] = args else {
        return Err(USAGE.into());
    };
    if flag != "--manifest" {
        return Err(USAGE.into());
    }
    let route = match options {
        [] => Route::default(),
        [option, value] if option == "--route" => Route::parse(value)?,
        _ => return Err(USAGE.into()),
    };
    let manifest = Path::new(manifest);
    let list = project::read_targets(manifest)?;
    let app = list.application(name)?;
    let permissions = list.run_permissions(manifest, name)?;
    let directory = project::manifest_directory(manifest);
    if json {
        let mut plan = serde_json::json!({
            "schema": "cerune-project-run-plan-v1",
            "project": list.project.name,
            "target": name,
            "entry": app.entry,
            "route": route,
            "allow_read": directory,
            "roots": list.roots,
        });
        if let Some(permissions) = permissions {
            plan["run_permissions"] = serde_json::json!(permissions);
        }
        list.record_dependencies(&mut plan);
        println!("{plan}");
    } else {
        println!(
            "target\t{name}\nentry\t{}\nroute\t{}\nallow-read\t{}",
            app.entry,
            route.name(),
            directory.display()
        );
        if let Some(policy) = permissions {
            println!("permissions-sha256\t{}", policy.sha256);
            if let Some(db) = policy.requests.database {
                println!(
                    "database\tread={} write={} ddl={}",
                    db.read, db.write, db.ddl
                );
            }
            for (label, names) in [
                ("file-read", policy.requests.file_read),
                ("file-create", policy.requests.file_create),
                ("tcp-listener", policy.requests.tcp_listeners),
                ("tcp-target", policy.requests.tcp_targets),
                ("process-target", policy.requests.process_targets),
                ("ffi-target", policy.requests.ffi_targets),
            ] {
                for name in names {
                    println!("{label}\t{name}");
                }
            }
        }
        if list.project.lock_dependencies {
            println!("dependency-lock\tCerune.lock");
        }
        for (alias, dep) in &list.dependencies {
            println!("dependency\t{alias}\t{}", dep.path);
            if let Some(name) = &dep.package {
                println!("dependency-package\t{alias}\t{name}");
            }
            if let Some(version) = &dep.version {
                println!("dependency-version\t{alias}\t{version}");
            }
        }
        for root in list.roots {
            println!("source-root\t{root}");
        }
    }
    Ok(())
}

fn test(args: &[String], json: bool) -> Result<(), String> {
    const USAGE: &str = "usage: cerune project test --manifest <path> --tests <path> --allow-read <project-directory> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--plan-sha256 <digest>] [--json] or cerune project test preview --manifest <path> --tests <path> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--json] or cerune project test <list|plan> --manifest <path> --tests <path> [--json]";
    #[cfg(any(unix, windows))]
    if let [
        action,
        manifest,
        file,
        tests,
        cases,
        allow,
        directory,
        name,
        route,
        inputs,
    ] = args
        && action == "--case-worker"
        && manifest == "--manifest"
        && tests == "--tests"
        && allow == "--allow-read"
    {
        return project::runner::worker(
            Path::new(file),
            Path::new(cases),
            Path::new(directory),
            name,
            route,
            inputs,
        );
    }
    let (action, options) = match args {
        [name, rest @ ..] if matches!(name.as_str(), "list" | "plan" | "preview") => {
            (Some(name.as_str()), rest)
        }
        _ => (None, args),
    };
    let selectable = matches!(action, None | Some("preview"));
    let (mut manifest, mut tests, mut grant, mut pin) = (None, None, None, None);
    let (mut target, mut case, mut route) = (None, None, None);
    let mut options = options.iter();
    while let Some(option) = options.next() {
        // Keep flag-shaped names such as --json in one argument.
        let (option, attached) = match option.split_once('=') {
            Some((flag @ ("--case" | "--target"), name)) => (flag, Some(name)),
            _ => (option.as_str(), None),
        };
        let slot = match option {
            "--manifest" => &mut manifest,
            "--tests" => &mut tests,
            "--allow-read" if action.is_none() => &mut grant,
            "--plan-sha256" if action.is_none() => &mut pin,
            "--target" if selectable => &mut target,
            "--case" if selectable => &mut case,
            "--route" if selectable => &mut route,
            _ => return Err(USAGE.into()),
        };
        let value = attached
            .or_else(|| {
                options
                    .next()
                    .map(String::as_str)
                    .filter(|s| !s.starts_with("--"))
                    .filter(|s| {
                        !matches!(option, "--case" | "--target" | "--route") || !s.starts_with('-')
                    })
            })
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{option} needs a value"))?;
        if slot.replace(value).is_some() {
            return Err(format!("duplicate {option}"));
        }
    }
    let manifest = Path::new(manifest.ok_or(USAGE)?);
    let tests = Path::new(tests.ok_or(USAGE)?);
    if selectable {
        #[cfg(any(unix, windows))]
        {
            let selection = project::runner::Selection {
                target,
                case,
                route,
            };
            if action == Some("preview") {
                return project::runner::preview(manifest, tests, selection, json);
            }
            if pin.is_some_and(|value| !valid_digest(value)) {
                return Err(
                    "--plan-sha256 requires the lowercase SHA-256 from project test preview".into(),
                );
            }
            return project::runner::suite(
                manifest,
                tests,
                Path::new(grant.ok_or(USAGE)?),
                selection,
                pin,
                json,
            );
        }
        #[cfg(not(any(unix, windows)))]
        return Err("project tests require a supported host filesystem".into());
    }
    let plan = project::testing::plan(manifest, tests)?;
    if json {
        if action == Some("plan") {
            println!(
                "{}",
                serde_json::to_string(&plan).map_err(|e| e.to_string())?
            );
        } else {
            let tests: std::collections::BTreeMap<_, _> = plan
                .tests
                .iter()
                .map(|(name, t)| {
                    (
                        name,
                        serde_json::json!({"target":t.case.target,"entry":t.entry}),
                    )
                })
                .collect();
            println!(
                "{}",
                serde_json::json!({"schema":"cerune-project-test-list-v1","project":plan.project,"tests":tests})
            );
        }
    } else {
        println!("project\t{}", plan.project);
        for (name, t) in plan.tests {
            println!("{name}\t{}\t{}", t.case.target, t.entry);
            if action == Some("plan") {
                println!(
                    "  {}",
                    serde_json::to_string(&t.case).map_err(|e| e.to_string())?
                );
                if let Some(pin) = &t.permissions_sha256 {
                    println!("  permissions-sha256 {pin}");
                }
            }
        }
    }
    Ok(())
}

fn release_command(args: &[String], compact: bool) -> Result<(), String> {
    const USAGE: &str = "usage: cerune project release (plan | verify) --manifest <path> --tests <path> --release <path> --target <triple> [verify: --allow-read <project-directory> --build <directory> --receipt <new-file>] [--json]";
    let [
        action,
        manifest,
        project,
        tests_flag,
        tests,
        release_flag,
        release,
        target_flag,
        triple,
        rest @ ..,
    ] = args
    else {
        return Err(USAGE.into());
    };
    if manifest != "--manifest"
        || tests_flag != "--tests"
        || release_flag != "--release"
        || target_flag != "--target"
    {
        return Err(USAGE.into());
    }
    let target = cerune_lang::codegen::x86_64::Target::parse(triple)
        .ok_or("unsupported native release target")?;
    let (project, tests, release) = (Path::new(project), Path::new(tests), Path::new(release));
    let report = match (action.as_str(), rest) {
        ("plan", []) => project::release::plan(project, tests, release, target)?,
        #[cfg(any(unix, windows))]
        ("verify", [allow, grant, build_flag, build, output, receipt])
            if allow == "--allow-read" && build_flag == "--build" && output == "--receipt" =>
        {
            project::release::verify::run(
                project,
                tests,
                release,
                target,
                Path::new(grant),
                Path::new(build),
                Path::new(receipt),
            )?
        }
        _ => return Err(USAGE.into()),
    };
    if compact {
        println!("{report}");
    } else {
        println!("{report:#}");
    }
    Ok(())
}
