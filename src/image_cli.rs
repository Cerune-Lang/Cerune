//! Build, inspect or run a self-contained image.
mod inspect;
pub(super) mod release;
use cerune_lang::{
    bytecode::InstructionOrigin,
    diagnostic::render,
    ir::image,
    ir_executor, runtime,
    source::{SourceKind, SourceMap},
    vm,
};
pub(super) use inspect::inspect;
use std::{
    fs::File,
    io::{IsTerminal, Read, Write},
    path::Path,
};

const BUILD: &str = "usage: cerune build (ir|vm) (<file> --include-sources -o <new-file> | --source-stdin --include-sources --stdout) [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]";
pub(super) const PROJECT_BUILD: &str = "usage: cerune project build (ir|vm) <name> --manifest <path> [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] --allow-read <project-directory> --include-sources -o <new-file> [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]";
const RUN: &str = "usage: cerune run-image (ir|vm) (<file> [--allow-stdin] [--manifest <path> --target <app> --permissions-sha256 <digest> [--file-root <directory>] [--process-config <json>]]|--image-stdin) [--clock-samples-ns <0,...>] [--diagnostic-format runtime-v1] [--trace <new-file>] [--argument-count-limit <count>] [--argument-byte-limit <bytes>] [-- <arguments...>]";

pub(super) fn build(
    args: Vec<String>,
    project: Option<super::project_cli::Build>,
) -> Result<(), String> {
    let (args, string_limit, array_limit) = super::parse_heap_limits(args, "build")?;
    let (args, depth) = super::call_depth_cli::parse(args, "build")?;
    let (args, include) = super::parse_flag(args, "--include-sources")?;
    if !include {
        let usage = if project.is_some() {
            PROJECT_BUILD
        } else {
            BUILD
        };
        return Err(usage.into());
    }
    let (route, mut ir, sources, output) = if let Some(build) = project {
        let [flag, path] = args.as_slice() else {
            return Err(PROJECT_BUILD.into());
        };
        if !matches!(flag.as_str(), "-o" | "--output") {
            return Err(PROJECT_BUILD.into());
        }
        let (ir, sources) = compile_project(&build)?;
        (build.route, ir, sources, Some(path))
    } else {
        let (route, name, reader, output): (_, _, Box<dyn Read>, _) = match args.as_slice() {
            [route, input, flag] if input == "--source-stdin" && flag == "--stdout" => {
                if std::io::stdout().is_terminal() {
                    return Err("redirect the image containing the source to a file or pipe".into());
                }
                (
                    route,
                    "<stdin>",
                    Box::new(super::pipe_cli::stream()?.lock()),
                    None,
                )
            }
            [route, input, flag, output]
                if input != "--source-stdin" && matches!(flag.as_str(), "-o" | "--output") =>
            {
                let name = Path::new(input)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or(BUILD)?;
                let file =
                    File::open(input).map_err(|e| format!("cannot read image source: {e}"))?;
                (route, name, Box::new(file), Some(output))
            }
            _ => return Err(BUILD.into()),
        };
        let (ir, sources) = compile_single(name, reader)?;
        (route.clone(), ir, sources, output)
    };
    ir.string_heap_limit = string_limit;
    ir.array_heap_limit = array_limit;
    let bytes = match route.as_str() {
        "ir" => image::save_ir_with_sources(&ir, &sources, depth)
            .map_err(|e| build_error(&route, e, &sources)),
        "vm" => image::save_vm_with_sources_detailed(&ir, &sources, depth)
            .map_err(|e| vm_build_error(e, &ir, &sources)),
        _ => return Err(BUILD.into()),
    }?;
    let mut f: Box<dyn Write> = match output {
        Some(path) => {
            Box::new(File::create_new(path).map_err(|e| format!("cannot create image: {e}"))?)
        }
        None => Box::new(std::io::stdout().lock()),
    };
    f.write_all(&bytes)
        .and_then(|_| f.flush())
        .map_err(|e| format!("incomplete image: {e}"))
}

fn vm_build_error(
    error: image::VmSaveError,
    ir: &cerune_lang::ir::Program,
    sources: &SourceMap,
) -> String {
    let image::VmSaveError::BodySize {
        function,
        slots,
        slot_limit,
        instructions,
        instruction_limit,
    } = error
    else {
        return build_error("vm", error.message(), sources);
    };
    let body = match function {
        Some(id) => format!("function {:?}", ir.function_definitions[id].name),
        None => "entry".to_owned(),
    };
    format!(
        "cannot build vm image: {}; {body} has {slots} slots (limit {slot_limit}) and {instructions} instructions (limit {instruction_limit})",
        error.message()
    )
}

// Report the first oversized file and the totals from the same source map
// the writer checked. No file needs to be reopened for a diagnostic.
fn build_error(route: &str, error: &str, sources: &SourceMap) -> String {
    let mut message = format!("cannot build {route} image: {error}");
    let mut user = 0;
    let mut bundled = 0;
    let mut oversized = None;
    let user_limit = image::user_file_byte_limit(sources);
    for file in sources.files() {
        let bytes = file.text().len();
        let limit = match file.kind() {
            SourceKind::User => {
                user += bytes;
                user_limit
            }
            SourceKind::Standard { .. } => {
                bundled += bytes;
                image::MAX_SOURCE_BYTES
            }
        };
        if bytes > limit && oversized.is_none() {
            oversized = Some((file, limit));
        }
    }
    if let Some((file, limit)) = oversized {
        message.push_str(&format!(
            "; file {} {:?} has {} bytes (limit {})",
            file.id().index(),
            file.name(),
            file.text().len(),
            limit,
        ));
    }
    for (kind, bytes, limit) in [
        ("user sources", user, image::MAX_PROJECT_SOURCE_BYTES),
        ("bundled modules", bundled, image::MAX_BUNDLED_SOURCE_BYTES),
    ] {
        if bytes > limit {
            message.push_str(&format!("; {kind} total {bytes} bytes (limit {limit})"));
        }
    }
    message
}

fn compile_project(
    build: &super::project_cli::Build,
) -> Result<(cerune_lang::ir::Program, SourceMap), String> {
    let grant = build.grant.as_deref().ok_or(PROJECT_BUILD)?;
    let list = super::project::read_targets(&build.manifest)?;
    let app = list.load_application(&build.manifest, grant, &build.name)?;
    super::project_cli::checked_digest(
        &app,
        build.source_sha256.as_deref(),
        build.dependency_lock_sha256.as_deref(),
    )?;
    let ir = app.to_ir().map_err(|d| app.render(&d))?;
    let sources = if app.modular {
        app.sources
    } else {
        // A project without imports keeps the anonymous spans of a standalone run.
        let root = app.sources.files().next().ok_or("missing project entry")?;
        SourceMap::with_anonymous(root.name(), root.text())
    };
    Ok((ir, sources))
}

fn compile_single(
    name: &str,
    reader: impl Read,
) -> Result<(cerune_lang::ir::Program, SourceMap), String> {
    // The byte after the limit may be in the middle of a UTF-8 character.
    let mut bytes = Vec::new();
    reader
        .take((image::MAX_SOURCE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read image source: {e}"))?;
    if bytes.len() > image::MAX_SOURCE_BYTES {
        return Err(format!(
            "source too large for an image: {name:?} exceeds {} bytes",
            image::MAX_SOURCE_BYTES
        ));
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| {
        format!(
            "cannot read image source: invalid UTF-8 at byte {}",
            e.valid_up_to()
        )
    })?;
    let (program, sources) =
        cerune_lang::modules::parse_inline_with_sources(name, text).map_err(|e| e.render())?;
    let ir = cerune_lang::ir::builder::build_with_sources(&program, &sources)
        .map_err(|d| render::render_compact_with_sources(&d, &sources))?;
    Ok((ir, sources))
}

type Connections = (
    runtime::files::Files<runtime::files::Directory>,
    super::process_cli::Connection,
);

// Only the operator supplies a policy. Source names in the image help catch
// a mismatched project entry, but cannot authenticate the image.
struct ProjectGrant<'a> {
    manifest: &'a Path,
    target: &'a str,
    digest: String,
    root: Option<&'a Path>,
    processes: Option<&'a Path>,
}

impl<'a> ProjectGrant<'a> {
    fn parse(args: &'a [String]) -> Result<(Option<Self>, bool), String> {
        let (mut manifest, mut target, mut digest, mut root) = (None, None, None, None);
        let mut processes = None;
        let mut machine = false;
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let value = args
                .next()
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or(RUN)?;
            match flag.as_str() {
                "--manifest" if manifest.is_none() => manifest = Some(Path::new(value)),
                "--target" if target.is_none() => target = Some(value.as_str()),
                "--permissions-sha256" => {
                    super::project_cli::set_digest(&mut digest, flag, value.clone())?
                }
                "--file-root" if root.is_none() => root = Some(Path::new(value)),
                "--process-config" if processes.is_none() => processes = Some(Path::new(value)),
                "--diagnostic-format" if !machine && value == "runtime-v1" => machine = true,
                _ => return Err(RUN.into()),
            }
        }
        let grant = match (manifest, target, digest) {
            (None, None, None) if root.is_none() && processes.is_none() => None,
            (Some(manifest), Some(target), Some(digest))
                if root.is_some() || processes.is_some() =>
            {
                Some(Self {
                    manifest,
                    target,
                    digest,
                    root,
                    processes,
                })
            }
            _ => return Err(RUN.into()),
        };
        Ok((grant, machine))
    }

    fn connect(self, sources: &SourceMap) -> Result<Connections, String> {
        let list = super::project::read_targets(self.manifest)?;
        let entry = &list.application(self.target)?.entry;
        if sources.files().next().map(|f| f.name()) != Some(entry.as_str()) {
            return Err("image entry differs from the selected project application".into());
        }
        let plan = list
            .run_permissions(self.manifest, self.target)?
            .ok_or("run-image requires a project with run-permissions enabled")?;
        super::project_cli::check_permissions(Some(&plan), &self.digest)?;
        let request = plan.requests;
        if self.processes.is_some() && request.process_targets.is_empty() {
            return Err("application requests no process targets".into());
        }
        let files = if let Some(root) = self.root {
            if request.file_read.is_empty() && request.file_create.is_empty() {
                return Err("application requests no runtime files".into());
            }
            super::file_cli::connect(Some(root.into()))?
                .restrict_names(request.file_read, request.file_create)
        } else {
            runtime::files::Files::unconfigured()
        };
        let processes = super::process_cli::connect(
            self.processes.map(Path::to_owned),
            Some(&request.process_targets),
        )?;
        Ok((files, processes))
    }
}

enum Code {
    Ir(image::Loaded<cerune_lang::ir::Program>),
    Vm(image::Loaded<cerune_lang::bytecode::BytecodeProgram>),
}

fn open_image(file: &str) -> Result<Box<dyn Read>, String> {
    match file {
        "--image-stdin" => Ok(Box::new(super::pipe_cli::stream()?.lock())),
        _ => File::open(file)
            .map(|f| Box::new(f) as Box<dyn Read>)
            .map_err(|e| format!("cannot read image: {e}")),
    }
}

impl Code {
    fn load<R: Read>(
        route: &str,
        usage: &str,
        open: impl FnOnce() -> Result<R, String>,
    ) -> Result<Self, String> {
        let decoded = match route {
            "ir" => image::load_ir(open()?).map(Self::Ir),
            "vm" => image::load_vm(open()?).map(Self::Vm),
            _ => return Err(usage.into()),
        };
        // A mismatch can also mean the image was edited. Recommend the
        // original project, never the source text embedded in the image.
        decoded.map_err(|reason| match reason {
            "standard module version or text differs from this compiler" => {
                format!("{reason}. Rebuild the image from trusted source files with this compiler.")
            }
            _ => reason.to_owned(),
        })
    }
}

pub(super) fn run(
    args: Vec<String>,
    arguments: &runtime::arguments::Arguments,
    trace: Option<runtime::trace::file::Config>,
) -> Result<(), String> {
    if trace.as_ref().is_some_and(|t| t.database || t.tcp) {
        return Err(RUN.into());
    }
    let [route, file, rest @ ..] = args.as_slice() else {
        return Err(RUN.into());
    };
    let (rest, allow_stdin) = super::parse_flag(rest.to_vec(), "--allow-stdin")?;
    if allow_stdin && file == "--image-stdin" {
        return Err("--image-stdin and --allow-stdin would use the same input".into());
    }
    let (rest, clock) = super::parse_clock(rest)?;
    let (grant, machine) = ProjectGrant::parse(&rest)?;
    if grant.is_some() && file == "--image-stdin" {
        return Err(RUN.into());
    }
    let code = Code::load(route, RUN, || open_image(file))?;
    let options = runtime::RunOptions {
        call_depth_limit: match &code {
            Code::Ir(i) => i.call_depth_limit(),
            Code::Vm(i) => i.call_depth_limit(),
        },
        trace_event_limit: trace.as_ref().map(|c| c.events),
    };
    let mut input = if allow_stdin {
        runtime::input::stdin()
    } else {
        runtime::input::Input::unconfigured()
    };
    let mut output = runtime::output::Output::new(super::program_output::stdout());
    let (mut files, mut processes) = match grant {
        Some(grant) => grant.connect(match &code {
            Code::Ir(i) => i.sources(),
            Code::Vm(i) => i.sources(),
        })?,
        None => (runtime::files::Files::unconfigured(), None),
    };
    let mut resources = runtime::RunResources::new(
        &mut files,
        arguments,
        processes.as_mut().map(|(p, n)| (p, *n)),
    );
    resources.clock = clock;
    let (mut result, events) = match &code {
        Code::Ir(i) => {
            let (outcome, events) = ir_executor::run_with_resources(
                i.program(),
                &mut input,
                &mut output,
                resources,
                options,
            );
            (
                outcome.map_err(|err| {
                    if machine && let ir_executor::ErrorKind::Arguments(f) = err.kind() {
                        return f.record();
                    }
                    if machine && let Some(f) = err.call_failure() {
                        return f.record();
                    }
                    if machine && let Some(f) = err.runtime_failure() {
                        return f.record();
                    }
                    render::render_compact_with_sources(&err.diagnostic(), i.sources())
                }),
                events,
            )
        }
        Code::Vm(i) => {
            let (outcome, events) = cerune_lang::run_bytecode_with_resources(
                i.program(),
                &mut input,
                &mut output,
                resources,
                options,
            );
            (
                outcome.map_err(|err| {
                    if machine && let vm::VmErrorKind::Arguments(f) = err.vm_error().kind() {
                        return f.record();
                    }
                    if machine && let Some(f) = err.vm_error().call_failure() {
                        return f.record();
                    }
                    if machine && let Some(f) = err.runtime_failure() {
                        return f.record();
                    }
                    match err.origin() {
                        Some(InstructionOrigin::Source { span, .. }) => {
                            vm::render::render_compact_with_sources(
                                err.vm_error(),
                                i.sources(),
                                span,
                            )
                        }
                        _ => vm::render::render_compact(err.vm_error()),
                    }
                }),
                events,
            )
        }
    };
    if machine && let Some(failure) = files.failure() {
        result = Err(failure.record());
    }
    if machine && let Some(failure) = input.failure() {
        result = Err(failure.record());
    }
    if let Some(failure) = output.failure() {
        if machine {
            result = Err(failure.record());
        }
    } else if let Err(failure) = output.flush() {
        let msg = if machine {
            failure.record()
        } else {
            failure.to_string()
        };
        result = Err(match result {
            Ok(()) => msg,
            Err(primary) => format!("{primary}\n{msg}"),
        });
    }
    if let (Some(config), Some(log)) = (trace, events) {
        let save = match &code {
            Code::Ir(i) => config.save(i.program(), &log),
            Code::Vm(i) => config.save_bytecode(i.program(), &log),
        };
        if let Err(e) = save {
            let _ = writeln!(std::io::stderr().lock(), "cerune: {e}");
        }
    }
    result
}
