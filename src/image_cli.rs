//! Build a new, self-contained image or run an explicitly selected image.
use cerune_lang::{
    bytecode::InstructionOrigin, diagnostic::render, ir::image, ir_executor, runtime,
    source::SourceMap, vm,
};
use std::{
    fs::File,
    io::{IsTerminal, Read, Write},
    path::Path,
};

const BUILD: &str = "usage: cerune build (ir|vm) (<file> --include-sources -o <new-file> | --source-stdin --include-sources --stdout) [--call-depth-limit <1..128>] [--string-heap-limit <bytes>] [--array-heap-limit <bytes>]";
const RUN: &str = "usage: cerune run-image (ir|vm) (<file>|--image-stdin) [--diagnostic-format runtime-v1] [--trace <new-file>]";

pub(super) fn build(args: Vec<String>) -> Result<(), String> {
    let (args, string_limit, array_limit) = super::parse_heap_limits(args, "build")?;
    let (args, depth) = super::call_depth_cli::parse(args, "build")?;
    let (args, include) = super::parse_flag(args, "--include-sources")?;
    if !include {
        return Err(BUILD.into());
    }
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
            let file = File::open(input).map_err(|e| format!("cannot read image source: {e}"))?;
            (route, name, Box::new(file), Some(output))
        }
        _ => return Err(BUILD.into()),
    };
    let mut text = String::new();
    reader
        .take((image::MAX_SOURCE_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|e| format!("cannot read image source: {e}"))?;
    if text.len() > image::MAX_SOURCE_BYTES {
        return Err("source too large for an image".into());
    }
    let sources = SourceMap::with_anonymous(name, text);
    let id = cerune_lang::source::SourceId::ANONYMOUS;
    let source = sources.get(id).ok_or("missing source")?;
    let mut ir = cerune_lang::compile_source_to_ir(source)
        .map_err(|d| render::render_compact_with_sources(&d, &sources))?;
    ir.string_heap_limit = string_limit;
    ir.array_heap_limit = array_limit;
    let bytes = match route.as_str() {
        "ir" => image::save_ir(&ir, source, depth),
        "vm" => image::save_vm(&ir, source, depth),
        _ => return Err(BUILD.into()),
    }
    .map_err(|e| format!("cannot build {route} image: {e}"))?;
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

enum Code {
    Ir(image::Loaded<cerune_lang::ir::Program>),
    Vm(image::Loaded<cerune_lang::bytecode::BytecodeProgram>),
}
pub(super) fn run(args: Vec<String>) -> Result<(), String> {
    let (args, trace) = super::trace_cli::parse(args)?;
    if trace.as_ref().is_some_and(|t| t.database || t.tcp) {
        return Err(RUN.into());
    }
    let [route, file, rest @ ..] = args.as_slice() else {
        return Err(RUN.into());
    };
    let machine = match rest {
        [] => false,
        [flag, value] if flag == "--diagnostic-format" && value == "runtime-v1" => true,
        _ => return Err(RUN.into()),
    };
    let open = || -> Result<Box<dyn Read>, String> {
        match file.as_str() {
            "--image-stdin" => Ok(Box::new(super::pipe_cli::stream()?.lock())),
            _ => File::open(file)
                .map(|f| Box::new(f) as Box<dyn Read>)
                .map_err(|e| format!("cannot read image: {e}")),
        }
    };
    let code = match route.as_str() {
        "ir" => Code::Ir(image::load_ir(open()?)?),
        "vm" => Code::Vm(image::load_vm(open()?)?),
        _ => return Err(RUN.into()),
    };
    let options = runtime::RunOptions {
        call_depth_limit: match &code {
            Code::Ir(i) => i.call_depth_limit(),
            Code::Vm(i) => i.call_depth_limit(),
        },
        trace_event_limit: trace.as_ref().map(|c| c.events),
    };
    let mut input = runtime::input::Input::<std::io::Empty>::unconfigured();
    let mut output = runtime::output::Output::new(super::program_output::stdout());
    let mut files = runtime::files::Files::<runtime::files::Directory>::unconfigured();
    let arguments = runtime::arguments::Arguments::unconfigured();
    let resources = runtime::RunResources::<_, super::process_cli::OsBackend>::new(
        &mut files, &arguments, None,
    );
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
