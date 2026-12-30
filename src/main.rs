mod call_depth_cli;
mod compute_cli;
mod db_cli;
mod debug_trace;
mod editor_wire;
mod file_cli;
mod format_cli;
mod image_cli;
mod installation;
mod lsp;
mod native_build;
mod native_registers;
mod native_release;
mod observation_bundle;
mod pipe_cli;
mod process_cli;
mod program_arguments;
mod program_output;
#[path = "project/commands.rs"]
mod project;
mod project_cli;
mod ssa_cli;
mod tcp_cli;
mod tool_process;
mod trace_cli;
mod wat_library_cli;
use ssa_cli::{SsaMode, parse_ssa_option};

use cerune_lang::{diagnostic::Diagnostic, modules::Compilation};
use std::{env, fs, path::PathBuf, process};

fn config_path(args: Vec<String>, flag: &str) -> Result<(Vec<String>, Option<PathBuf>), String> {
    let mut config = None;
    let mut rest = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == flag {
            if config.is_some() {
                return Err(format!("duplicate {flag}"));
            }
            let value = args
                .next()
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or_else(|| format!("{flag} requires a JSON file"))?;
            config = Some(PathBuf::from(value));
        } else {
            rest.push(arg)
        }
    }
    Ok((rest, config))
}

fn parse_clock(
    args: Vec<String>,
) -> Result<(Vec<String>, cerune_lang::runtime::clock::Clock), String> {
    use cerune_lang::runtime::clock::Clock;
    let mut clock = None;
    let mut rest = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg != "--clock-samples-ns" {
            rest.push(arg);
            continue;
        }
        if clock.is_some() {
            return Err("duplicate --clock-samples-ns".into());
        }
        let values = args
            .next()
            .ok_or("--clock-samples-ns needs comma-separated nanoseconds")?;
        clock = Some(Clock::parse_replay(&values)?);
    }
    Ok((rest, clock.unwrap_or_default()))
}

fn main() {
    if let Err(error) = run() {
        eprintln!("cerune: {error}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1).peekable();

    let Some(command) = args.next() else {
        print_help();
        return Ok(());
    };

    let command = command
        .into_string()
        .map_err(|_| "invalid Unicode in Cerune command")?;
    if command == "debug-trace" {
        return debug_trace::run(args);
    }
    if command == "lsp" {
        if args.next().is_some() {
            return Err("usage: cerune lsp".into());
        }
        return lsp::run();
    }
    if matches!(command.as_str(), "install" | "doctor") {
        return installation::run(command == "install", args);
    }
    let (command, application, project_build) = if command != "project" {
        (command, None, None)
    } else if args.next_if(|s| s == "run").is_some() {
        (
            "run".to_owned(),
            Some(project_cli::Application::parse(&mut args)?),
            None,
        )
    } else if args.next_if(|s| s == "build").is_some() {
        (
            "build".to_owned(),
            None,
            Some(project_cli::Build::parse(&mut args)?),
        )
    } else {
        return project_cli::run(args);
    };
    let (compiler_args, user_args) = program_arguments::split(&command, args)?;
    if command == "release"
        && matches!(compiler_args.first().map(String::as_str), Some("ir" | "vm"))
    {
        return image_cli::release::package(compiler_args);
    }
    if command == "inspect-release" {
        return image_cli::release::inspect(compiler_args);
    }
    if command == "inspect-image" {
        return image_cli::inspect(compiler_args);
    }
    if command == "build" {
        let route = project_build
            .as_ref()
            .map(|b| b.route.as_str())
            .or_else(|| compiler_args.first().map(String::as_str));
        if matches!(route, Some("ir" | "vm")) {
            return image_cli::build(compiler_args, project_build);
        }
    }
    let (compiler_args, trace_config) = if program_arguments::accepts_arguments(&command) {
        trace_cli::parse(compiler_args)?
    } else {
        (compiler_args, None)
    };
    let (compiler_args, program_arguments, argument_limits) =
        program_arguments::capture(&command, compiler_args, user_args)?;
    if command == "run-image" {
        return image_cli::run(compiler_args, &program_arguments, trace_config);
    }
    // Read output names before extracting limits, so "--emit" must be
    // immediately followed by a name even when both options are present.
    let (compiler_args, emissions) = if command == "observe" {
        observation_bundle::emissions::parse(compiler_args)?
    } else {
        (compiler_args, Default::default())
    };
    let (rest, string_heap_limit, array_heap_limit) = parse_heap_limits(compiler_args, &command)?;
    let (rest, call_depth_limit) = call_depth_cli::parse(rest, &command)?;
    let mut args = rest.into_iter();
    match command.as_str() {
        "compute" | "emit-wgsl" => {
            compute_cli::run(&command, args, string_heap_limit, array_heap_limit)
        }
        "fmt" => format_cli::run(args),
        "release" => native_release::run(args),
        "build" => native_build::run(
            args,
            project_build,
            string_heap_limit,
            array_heap_limit,
            argument_limits,
            call_depth_limit,
        ),
        // コードの構文チェック
        "check" => {
            let input = required_path(args.next(), "missing input file")?;

            reject_extra(args)?;

            let source = read_source(&input)?;

            render_compilation_result(cerune_lang::semantic::check(&source.program), &source)?;

            println!("OK {}", input.display());

            Ok(())
        }

        // 依存ファイルと正確な本文を明示的に出力します。
        "emit-sources" => {
            let input = required_path(args.next(), "missing input file")?;
            let rest: Vec<String> = args.collect();
            let output =
                parse_output_option(&rest, "cerune emit-sources <file> [-o <sources.json>]")?;
            let source = read_source(&input)?;
            ir_for(&source, string_heap_limit, array_heap_limit)?;
            write_or_print(output, source.source_manifest())
        }

        // 一回の共通frontendから生成した各段階をまとめて保存します。
        "observe" => {
            let input = required_path(args.next(), "missing input file")?;
            let (rest, ssa) = parse_ssa_option(args.collect())?;
            let (rest, lir) = parse_flag(rest, "--lir")?;
            let (rest, object) = parse_flag(rest, "--object")?;
            observation_bundle::emissions::validate_object(&emissions, object)?;
            let (rest, reuse) = parse_flag(rest, "--reuse-registers")?;
            let (output, target, _) = parse_native_options(&rest, "observe", "observation/")?;
            let output = output.ok_or("observe requires -o <new-directory>")?;
            let target = target.ok_or("observe requires an explicit --target")?;
            let target = cerune_lang::codegen::x86_64::Target::parse(&target)
                .ok_or("unsupported observation target; expected x86_64-unknown-linux-gnu or x86_64-pc-windows-msvc")?;
            let source = read_source(&input)?;
            let hir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            observation_bundle::save(
                &source,
                &hir,
                target,
                &output,
                observation_bundle::Options {
                    mode: ssa,
                    emissions,
                    lir,
                    object,
                    reuse,
                    call_depth_limit,
                },
            )
        }

        // Cerune IR 生成
        "emit-ir" => {
            let input = required_path(args.next(), "missing input file")?;

            let rest: Vec<String> = args.collect();

            let output = parse_output_option(&rest, "cerune emit-ir <file> [-o <output.ceir>]")?;

            let source = read_source(&input)?;

            let ir = render_compilation_result(
                Ok(cerune_lang::ir::text::emit(&ir_for(
                    &source,
                    string_heap_limit,
                    array_heap_limit,
                )?)),
                &source,
            )?;

            write_or_print(output, ir)
        }

        // 基準の非SSA MIR、または明示的に変換したSSAと元MIRを観測します。
        "emit-mir" => {
            let input = required_path(args.next(), "missing input file")?;
            let (rest, ssa) = parse_ssa_option(args.collect())?;
            let output =
                parse_output_option(&rest, "cerune emit-mir <file> [--ssa] [-o <output.txt>]")?;
            let source = read_source(&input)?;
            let hir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            let mir = render_compilation_result(
                cerune_lang::mir::lower(&hir).map_err(|e| e.diagnostic()),
                &source,
            )?;
            let text = if ssa.enabled() {
                let program = ssa.select(ssa_for(&mir, &source)?, &source)?;
                render_compilation_result(
                    (if let Some(pass) = ssa.pass() {
                        cerune_lang::mir::ssa::text::emit_optimized(&program, pass)
                    } else {
                        cerune_lang::mir::ssa::text::emit(&program)
                    })
                    .map_err(|e| e.diagnostic()),
                    &source,
                )?
            } else {
                cerune_lang::mir::text::emit(&mir)
            };
            write_or_print(output, text)
        }

        // C コード生成
        "emit-c" => {
            let input = required_path(args.next(), "missing input file")?;

            let (rest, with_trace) = parse_flag(args.collect(), "--with-trace")?;

            let (output, target, _) = parse_native_options(&rest, "emit-c", "c")?;
            let target = target
                .map(|t| {
                    cerune_lang::codegen::c::Target::parse(&t)
                        .ok_or("unsupported C subprocess target")
                })
                .transpose()?;

            let source = read_source(&input)?;

            let c = render_compilation_result(
                {
                    let program = ir_for(&source, string_heap_limit, array_heap_limit)?;
                    if with_trace {
                        cerune_lang::codegen::c::emit_c_with_trace(
                            &program,
                            target,
                            call_depth_limit,
                        )
                    } else if let Some(target) = target {
                        cerune_lang::codegen::c::emit_c_with_target(
                            &program,
                            target,
                            Some(call_depth_limit),
                        )
                    } else {
                        cerune_lang::codegen::c::emit_c_with_call_limit(&program, call_depth_limit)
                    }
                },
                &source,
            )?;

            write_or_print(output, c)
        }

        "emit-clock-runtime" => {
            let (rest, with_trace) = parse_flag(args.collect(), "--with-trace")?;
            let path = parse_output_option(
                &rest,
                "cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]",
            )?;
            write_or_print(path, cerune_lang::codegen::clock::runtime_c(with_trace))
        }

        "emit-trace-runtime" => {
            let path = parse_output_option(
                &args.collect::<Vec<_>>(),
                "cerune emit-trace-runtime [-o <runtime.c>]",
            )?;
            write_or_print(path, cerune_lang::codegen::trace::runtime_c())
        }

        // LLVM コード生成
        "emit-llvm" => {
            let input = required_path(args.next(), "missing input file")?;

            let (rest, with_trace) = parse_flag(args.collect(), "--with-trace")?;

            let (output, target, annotate_origins) =
                parse_native_options(&rest, "emit-llvm", "ll")?;
            let target = match target.as_deref() {
                None => None,
                Some(value) => Some(cerune_lang::codegen::llvm::Target::parse(value).ok_or_else(|| {
                    format!("unsupported LLVM target `{value}`; expected x86_64-unknown-linux-gnu or x86_64-pc-windows-msvc")
                })?),
            };

            let source = read_source(&input)?;

            let llvm = render_compilation_result(
                cerune_lang::codegen::llvm::emit_llvm_for_execution(
                    &ir_for(&source, string_heap_limit, array_heap_limit)?,
                    cerune_lang::codegen::llvm::Options {
                        target,
                        annotate_origins,
                    },
                    argument_limits,
                    call_depth_limit,
                    with_trace,
                ),
                &source,
            )?;

            write_or_print(output, llvm)
        }

        // WAT コード生成
        "emit-wat-library" => wat_library_cli::run(args.as_slice()),
        "emit-wat" => {
            let input = required_path(args.next(), "missing input file")?;

            let (rest, with_trace) = parse_flag(args.collect(), "--with-trace")?;
            let output = parse_output_option(
                &rest,
                "cerune emit-wat <file> [--with-trace] [-o <output.wat>]",
            )?;

            let source = read_source(&input)?;

            let wat = render_compilation_result(
                cerune_lang::codegen::wat::emit_wat_for_execution(
                    &ir_for(&source, string_heap_limit, array_heap_limit)?,
                    argument_limits,
                    call_depth_limit,
                    with_trace,
                ),
                &source,
            )?;

            write_or_print(output, wat)
        }

        // QBE コード生成
        "emit-qbe" => {
            let input = required_path(args.next(), "missing input file")?;

            let (rest, with_trace) = parse_flag(args.collect(), "--with-trace")?;

            let (output, target, _) = parse_native_options(&rest, "emit-qbe", "ssa")?;
            let target = match target.as_deref() {
                None => None,
                Some(value) => Some(cerune_lang::codegen::qbe::Target::parse(value).ok_or_else(
                    || {
                        format!(
                            "unsupported QBE target `{value}`; expected x86_64-unknown-linux-gnu or x86_64-pc-windows-msvc"
                        )
                    },
                )?),
            };

            let source = read_source(&input)?;

            let qbe = render_compilation_result(
                cerune_lang::codegen::qbe::emit_qbe_for_execution(
                    &ir_for(&source, string_heap_limit, array_heap_limit)?,
                    target,
                    argument_limits,
                    call_depth_limit,
                    with_trace,
                ),
                &source,
            )?;

            write_or_print(output, qbe)
        }

        // Native LIRの構造と出典を観測します。
        "emit-lir" => {
            let input = required_path(args.next(), "missing input file")?;
            let (rest, ssa) = parse_ssa_option(args.collect())?;
            let (output, target, _) = parse_native_options(&rest, "emit-lir", "lir.txt")?;
            let target = target.ok_or("emit-lir requires an explicit --target")?;
            let target = cerune_lang::codegen::x86_64::Target::parse(&target)
                .ok_or("unsupported native LIR target")?;
            let source = read_source(&input)?;
            let hir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            let mir = native_mir_for(&source, &hir, ssa)?;
            let lir = render_compilation_result(
                cerune_lang::codegen::x86_64::lower_mir_with_runtime_limits(
                    &mir,
                    target,
                    argument_limits,
                    call_depth_limit,
                ),
                &source,
            )?;
            let text =
                render_compilation_result(cerune_lang::codegen::x86_64::lir::emit(&lir), &source)?;
            write_or_print(output, text)
        }

        // Direct Assembly コード生成
        "emit-asm" => {
            let input = required_path(args.next(), "missing input file")?;

            let rest: Vec<String> = args.collect();

            let (rest, ssa) = parse_ssa_option(rest)?;
            let (rest, trace) = parse_flag(rest, "--with-trace")?;
            let (rest, reuse) = parse_flag(rest, "--reuse-registers")?;
            let (output, target, annotate_origins) = parse_native_options(&rest, "emit-asm", "s")?;
            let target = match target.as_deref() {
                None => cerune_lang::codegen::x86_64::Target::X86_64PcWindowsMsvc,
                Some(value) => cerune_lang::codegen::x86_64::Target::parse(value).ok_or_else(|| format!("unsupported assembly target `{value}`; expected x86_64-unknown-linux-gnu or x86_64-pc-windows-msvc"))?,
            };

            let source = read_source(&input)?;

            let hir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            let mir = native_mir_for(&source, &hir, ssa)?;
            let asm = render_compilation_result(
                cerune_lang::codegen::x86_64::lower_mir_with_runtime_limits(
                    &mir,
                    target,
                    argument_limits,
                    call_depth_limit,
                )
                .and_then(|lir| {
                    native_registers::select(&lir, annotate_origins, trace, reuse)?.render_asm()
                }),
                &source,
            )?;

            write_or_print(output, asm)
        }

        // バイナリは出力先とターゲットを必須にし、端末へ暗黙に書き出しません。
        "emit-obj" => {
            let input = required_path(args.next(), "missing input file")?;
            let rest: Vec<String> = args.collect();
            let (rest, ssa) = parse_ssa_option(rest)?;
            let (rest, trace) = parse_flag(rest, "--with-trace")?;
            let (rest, reuse) = parse_flag(rest, "--reuse-registers")?;
            let (output, target, origins) = parse_native_options(&rest, "emit-obj", "o")?;
            let output = output.ok_or("emit-obj requires -o <output.o>")?;
            let target = target.ok_or("emit-obj requires an explicit --target")?;
            let target = cerune_lang::codegen::x86_64::Target::parse(&target)
                .ok_or("unsupported native object target")?;
            let source = read_source(&input)?;
            let hir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            let mir = native_mir_for(&source, &hir, ssa)?;
            let bytes = render_compilation_result(
                cerune_lang::codegen::x86_64::lower_mir_with_runtime_limits(
                    &mir,
                    target,
                    argument_limits,
                    call_depth_limit,
                )
                .and_then(|lir| {
                    Ok(native_registers::select(&lir, origins, trace, reuse)?
                        .assemble()?
                        .object)
                }),
                &source,
            )?;
            fs::write(&output, bytes)
                .map_err(|e| format!("failed to write {}: {e}", output.display()))
        }

        // Cerune Bytecode 生成
        "emit-bytecode" => {
            let input = required_path(args.next(), "missing input file")?;

            let rest: Vec<String> = args.collect();

            let output =
                parse_output_option(&rest, "cerune emit-bytecode <file> [-o <output.cebc>]")?;

            let source = read_source(&input)?;

            let bytecode = render_compilation_result(
                cerune_lang::bytecode::lower(&ir_for(
                    &source,
                    string_heap_limit,
                    array_heap_limit,
                )?)
                .map(|program| cerune_lang::bytecode::format_program(&program)),
                &source,
            )?;

            write_or_print(output, bytecode)
        }

        // 同じ完成済みIRから、明示された実行経路を選びます。
        "run" | "run-ir" | "run-vm" | "run-mir" => {
            use project::testing::Route;
            enum Entry {
                Project(project_cli::Application),
                File(PathBuf),
            }
            let entry = match application {
                Some(app) => Entry::Project(app),
                None => Entry::File(required_path(args.next(), "missing input file")?),
            };
            let rest: Vec<_> = args.collect();
            let (rest, route) = match &entry {
                Entry::Project(app) => (rest, app.route),
                Entry::File(_) if command == "run-mir" => {
                    let (rest, ssa) = parse_ssa_option(rest)?;
                    (rest, Route::Mir(ssa))
                }
                Entry::File(_) if command == "run-vm" => (rest, Route::Vm),
                Entry::File(_) => (rest, Route::Hir),
            };
            let (rest, clock) = parse_clock(rest)?;
            let (rest, db_config) = db_cli::parse(rest)?;
            #[cfg(not(feature = "sqlite"))]
            if db_config.is_some() {
                return Err("--db-config requires Cerune built with the sqlite feature".into());
            }
            #[cfg(not(feature = "sqlite"))]
            if trace_config.as_ref().is_some_and(|c| c.database) {
                return Err("--trace-db requires Cerune built with the sqlite feature".into());
            }
            let (rest, process_config) = config_path(rest, "--process-config")?;
            let (rest, ffi_config) = config_path(rest, "--ffi-config")?;
            let file_entry = matches!(&entry, Entry::File(_));
            let piped = matches!(&entry, Entry::File(f) if f.as_os_str() == "--source-stdin");
            let (rest, tcp_config) = config_path(rest, "--tcp-config")?;
            let (rest, file_root) = file_cli::parse(rest)?;
            let runtime_format = match rest.as_slice() {
                [] => false,
                [flag, format] if flag == "--diagnostic-format" && format == "runtime-v1" => true,
                _ if matches!(entry, Entry::Project(_)) => {
                    return Err(project_cli::Application::USAGE.into());
                }
                _ => {
                    return Err(format!(
                        "usage: cerune {command} <file> [--file-root <directory>] [--process-config <json>] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--clock-samples-ns <0,...>] [--diagnostic-format runtime-v1]"
                    ));
                }
            };

            let project_cli::Loaded {
                source,
                requests,
                files,
            } = match entry {
                Entry::Project(app) => app.connect(project_cli::Connections {
                    file_root,
                    processes: process_config.is_some(),
                    database: db_config.is_some(),
                    tcp: tcp_config.is_some(),
                    ffi: ffi_config.is_some(),
                })?,
                Entry::File(_) if piped => {
                    if file_root.is_some()
                        || process_config.is_some()
                        || db_config.is_some()
                        || tcp_config.is_some()
                        || ffi_config.is_some()
                    {
                        return Err("--source-stdin accepts no file, process, database, TCP or FFI connections".into());
                    }
                    project_cli::Loaded {
                        source: pipe_cli::source()?,
                        requests: None,
                        files: project_cli::FileRoot::Path(None),
                    }
                }
                Entry::File(file) => project_cli::Loaded {
                    source: read_source(&file)?,
                    requests: None,
                    files: project_cli::FileRoot::Path(file_root),
                },
            };
            let ir = ir_for(&source, string_heap_limit, array_heap_limit)?;
            let mut files = match files {
                project_cli::FileRoot::Path(path) => file_cli::connect(path)?,
                #[cfg(any(windows, target_os = "linux"))]
                project_cli::FileRoot::Approved(directory) => {
                    cerune_lang::runtime::files::Files::new(directory)
                }
            };
            let mut processes = process_cli::connect(
                process_config,
                requests.as_ref().map(|r| &r.process_targets),
            )?;
            #[cfg(feature = "sqlite")]
            let requested_db = requests.as_ref().and_then(|r| r.database);
            let mut ffi = ffi_config
                .map(|path| {
                    let bytes =
                        std::fs::read(path).map_err(|_| "cannot read --ffi-config".to_owned())?;
                    let permit = |name: &str| {
                        file_entry
                            || requests
                                .as_ref()
                                .is_some_and(|r| r.ffi_targets.contains(name))
                    };
                    // SAFETY: only the operator supplies the library and exact C prototypes.
                    // An application can only narrow the list by registration name.
                    unsafe { cerune_lang::runtime::ffi::Registry::from_config(&bytes, permit) }
                        .map_err(|e| format!("--ffi-config: {}", e.name()))
                })
                .transpose()?;
            let mut network = tcp_cli::connect(tcp_config, requests.as_ref())?;
            if trace_config.as_ref().is_some_and(|c| c.tcp) {
                network
                    .get_or_insert_with(Default::default)
                    .set_trace_enabled(true);
            }
            if let Some(request) = requests {
                files = files.restrict_names(request.file_read, request.file_create);
            }
            let mut output = cerune_lang::runtime::output::Output::new(program_output::stdout());
            let mut stdin = if piped {
                cerune_lang::runtime::input::Input::exhausted()
            } else {
                cerune_lang::runtime::input::stdin()
            };
            let options = cerune_lang::runtime::RunOptions {
                call_depth_limit,
                trace_event_limit: trace_config.as_ref().map(|c| c.events),
            };
            #[cfg(feature = "sqlite")]
            let mut db = db_config
                .map(|path| db_cli::connect(path, requested_db))
                .transpose()?;
            #[cfg(feature = "sqlite")]
            if let Some(db) = &mut db {
                db.set_trace_enabled(trace_config.as_ref().is_some_and(|c| c.database));
            }
            #[cfg(feature = "sqlite")]
            let mut report = None;
            let resources = cerune_lang::runtime::RunResources {
                clock,
                files: &mut files,
                arguments: &program_arguments,
                processes: processes.as_mut().map(|(p, n)| (p, *n)),
                #[cfg(feature = "sqlite")]
                database: db.as_mut().map(|d| (d, &mut report)),
                ffi: ffi.as_mut(),
                network: network.as_mut(),
            };
            let trace;
            let mut result = if let Route::Mir(mode) = route {
                let mir = render_compilation_result(
                    cerune_lang::mir::lower(&ir).map_err(|e| e.diagnostic()),
                    &source,
                )?;
                if mode.enabled() {
                    let ssa = mode.select(ssa_for(&mir, &source)?, &source)?;
                    let (outcome, recorded) = cerune_lang::ssa_executor::run_with_resources(
                        &ssa,
                        &mut stdin,
                        &mut output,
                        resources,
                        options,
                    );
                    trace = recorded;
                    outcome.map_err(|error| {
                        if runtime_format
                            && let cerune_lang::ssa_executor::ErrorKind::Arguments(failure) =
                                error.kind()
                        {
                            return failure.record();
                        }
                        if runtime_format && let Some(failure) = error.call_failure() {
                            return failure.record();
                        }
                        if runtime_format && let Some(failure) = error.runtime_failure() {
                            return failure.record();
                        }
                        source.render(&error.diagnostic())
                    })
                } else {
                    let (outcome, recorded) = cerune_lang::mir_executor::run_with_resources(
                        &mir,
                        &mut stdin,
                        &mut output,
                        resources,
                        options,
                    );
                    trace = recorded;
                    outcome.map_err(|error| {
                        if runtime_format
                            && let cerune_lang::mir_executor::ErrorKind::Arguments(failure) =
                                error.kind()
                        {
                            return failure.record();
                        }
                        if runtime_format && let Some(failure) = error.call_failure() {
                            return failure.record();
                        }
                        if runtime_format && let Some(failure) = error.runtime_failure() {
                            return failure.record();
                        }
                        source.render(&error.diagnostic())
                    })
                }
            } else if route == Route::Hir {
                let (outcome, recorded) = cerune_lang::ir_executor::run_with_resources(
                    &ir,
                    &mut stdin,
                    &mut output,
                    resources,
                    options,
                );
                trace = recorded;
                outcome.map_err(|error| {
                    if runtime_format
                        && let cerune_lang::ir_executor::ErrorKind::Arguments(failure) =
                            error.kind()
                    {
                        return failure.record();
                    }
                    if runtime_format && let Some(failure) = error.call_failure() {
                        return failure.record();
                    }
                    if runtime_format && let Some(failure) = error.runtime_failure() {
                        return failure.record();
                    }
                    source.render(&error.diagnostic())
                })
            } else {
                let bytecode =
                    render_compilation_result(cerune_lang::bytecode::lower(&ir), &source)?;
                let (outcome, recorded) = cerune_lang::run_bytecode_with_resources(
                    &bytecode,
                    &mut stdin,
                    &mut output,
                    resources,
                    options,
                );
                trace = recorded;
                outcome.map_err(|error| {
                    if runtime_format
                        && let cerune_lang::vm::VmErrorKind::Arguments(failure) =
                            error.vm_error().kind()
                    {
                        return failure.record();
                    }
                    if runtime_format && let Some(failure) = error.vm_error().call_failure() {
                        return failure.record();
                    }
                    if runtime_format && let Some(failure) = error.runtime_failure() {
                        return failure.record();
                    }
                    source.render_execution(&error)
                })
            };

            if runtime_format && let Some(failure) = stdin.failure() {
                result = Err(failure.record());
            }
            if runtime_format && let Some(failure) = output.failure() {
                result = Err(failure.record());
            }
            if runtime_format && let Some(failure) = files.failure() {
                result = Err(failure.record());
            }
            // 出力済みの内容は再送しません。既存の停止理由もflush失敗で上書きしません。
            let flush = if output.failure().is_none() {
                output.flush().map_err(|e| {
                    if runtime_format {
                        e.record()
                    } else {
                        e.to_string()
                    }
                })
            } else {
                Ok(())
            };
            let outcome = match (result, flush) {
                (Err(error), Err(flush)) => Err(format!("{error}\n{flush}")),
                (Err(error), _) | (_, Err(error)) => Err(error),
                (Ok(()), Ok(())) => Ok(()),
            };
            if let (Some(config), Some(trace)) = (trace_config, trace)
                && let Err(error) = config.save(&ir, &trace)
            {
                use std::io::Write;
                if let Err(primary) = outcome {
                    return Err(format!("{primary}\ncerune: {error}"));
                }
                let _ = writeln!(std::io::stderr().lock(), "cerune: {error}");
            }
            outcome
        }

        "digest" => pipe_cli::digest(args),
        "--version" | "-V" | "version" => {
            println!("cerune {}", env!("CARGO_PKG_VERSION"));

            Ok(())
        }

        "--help" | "-h" | "help" => {
            print_help();
            Ok(())
        }

        other => Err(format!("unknown command `{other}`")),
    }
}

fn render_compilation_result<T>(
    result: Result<T, Diagnostic>,
    source: &Compilation,
) -> Result<T, String> {
    result.map_err(|diagnostic| source.render(&diagnostic))
}

fn native_mir_for(
    source: &Compilation,
    hir: &cerune_lang::ir::Program,
    ssa: SsaMode,
) -> Result<cerune_lang::mir::Program, String> {
    render_compilation_result(
        cerune_lang::codegen::x86_64::check_executor_calls(hir),
        source,
    )?;
    let mir = render_compilation_result(
        cerune_lang::mir::lower(hir).map_err(|e| e.diagnostic()),
        source,
    )?;
    if ssa.enabled() {
        let ssa = ssa.select(ssa_for(&mir, source)?, source)?;
        Ok(render_compilation_result(
            cerune_lang::mir::ssa::lower(&ssa).map_err(|e| e.diagnostic()),
            source,
        )?
        .program)
    } else {
        Ok(mir)
    }
}

fn ssa_for(
    mir: &cerune_lang::mir::Program,
    source: &Compilation,
) -> Result<cerune_lang::mir::ssa::Program, String> {
    render_compilation_result(
        cerune_lang::mir::ssa::construct(mir).map_err(|e| e.diagnostic()),
        source,
    )
}

fn parse_flag(args: Vec<String>, flag: &str) -> Result<(Vec<String>, bool), String> {
    let mut rest = Vec::new();
    let mut present = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == flag {
            if present {
                return Err(format!("duplicate {flag}"));
            }
            present = true;
        } else {
            let takes_value = matches!(
                arg.as_str(),
                "-o" | "--output" | "--target" | "--diagnostic-format"
            );
            rest.push(arg);
            if takes_value && let Some(value) = args.next() {
                rest.push(value);
            }
        }
    }
    Ok((rest, present))
}

fn ir_for(
    source: &Compilation,
    string_heap_limit: u64,
    array_heap_limit: u64,
) -> Result<cerune_lang::ir::Program, String> {
    let mut program = render_compilation_result(source.to_ir(), source)?;
    program.string_heap_limit = string_heap_limit;
    program.array_heap_limit = array_heap_limit;
    Ok(program)
}

fn parse_heap_limits(args: Vec<String>, command: &str) -> Result<(Vec<String>, u64, u64), String> {
    let mut rest = Vec::new();
    let mut limits = [None, None];
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let index = match arg.as_str() {
            "--string-heap-limit" => 0,
            "--array-heap-limit" => 1,
            _ => {
                rest.push(arg);
                continue;
            }
        };
        if !matches!(
            command,
            "run"
                | "run-ir"
                | "run-vm"
                | "run-mir"
                | "emit-ir"
                | "emit-mir"
                | "observe"
                | "emit-bytecode"
                | "emit-c"
                | "emit-llvm"
                | "emit-qbe"
                | "emit-wat"
                | "emit-lir"
                | "emit-asm"
                | "emit-obj"
                | "build"
        ) {
            return Err(format!("{arg} is not supported by {command}"));
        }
        if limits[index].is_some() {
            return Err(format!("duplicate {arg}"));
        }
        let text = args
            .next()
            .ok_or_else(|| format!("missing byte count after {arg}"))?;
        let value = text
            .parse::<u64>()
            .ok()
            .filter(|n| *n <= i64::MAX as u64)
            .filter(|_| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| {
                format!("{arg} expects a decimal byte count from 0 to 9223372036854775807")
            })?;
        limits[index] = Some(value);
    }
    Ok((
        rest,
        limits[0].unwrap_or(cerune_lang::ir::DEFAULT_STRING_HEAP_LIMIT),
        limits[1].unwrap_or(cerune_lang::ir::DEFAULT_ARRAY_HEAP_LIMIT),
    ))
}

fn required_path(value: Option<String>, message: &str) -> Result<PathBuf, String> {
    value.map(PathBuf::from).ok_or_else(|| message.to_owned())
}

fn read_source(path: &std::path::Path) -> Result<Compilation, String> {
    cerune_lang::modules::load(path).map_err(|error| error.render())
}

fn reject_extra(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    if let Some(extra) = args.next() {
        Err(format!("unexpected argument `{extra}`"))
    } else {
        Ok(())
    }
}

fn parse_output_option(args: &[String], usage: &str) -> Result<Option<PathBuf>, String> {
    match args {
        [] => Ok(None),

        [flag, path] if flag == "-o" || flag == "--output" => Ok(Some(PathBuf::from(path))),

        _ => Err(format!("usage: {usage}")),
    }
}

fn parse_native_options(
    args: &[String],
    route: &str,
    extension: &str,
) -> Result<(Option<PathBuf>, Option<String>, bool), String> {
    let mut output = None;
    let mut target = None;
    let mut annotate_origins = false;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if flag == "--annotate-origins"
            && matches!(route, "emit-llvm" | "emit-asm" | "emit-obj")
            && !annotate_origins
        {
            annotate_origins = true;
            continue;
        }
        match (flag.as_str(), args.next()) {
            ("-o" | "--output", Some(path)) if output.is_none() => {
                output = Some(PathBuf::from(path));
            }
            ("--target", Some(value)) if target.is_none() => {
                target = Some(value.clone());
            }
            _ => {
                return Err(if route == "observe" {
                    "usage: cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>"
                        .to_owned()
                } else {
                    format!(
                        "usage: cerune {route} <file> [--target <triple>] [-o <output.{extension}>]"
                    )
                });
            }
        }
    }
    Ok((output, target, annotate_origins))
}

fn write_or_print(output: Option<PathBuf>, content: String) -> Result<(), String> {
    match output {
        Some(path) => fs::write(&path, content)
            .map_err(|e| format!("failed to write {}: {e}", path.display())),

        None => {
            print!("{content}");
            Ok(())
        }
    }
}

fn print_help() {
    let passes = cerune_lang::mir::ssa::Pass::ALL
        .map(|pass| pass.name())
        .join(", ");
    println!(
        "Call depth: --call-depth-limit <1..128> (default 128; not a physical stack/memory guarantee)"
    );
    println!(
        "Cerune {}\n\n\
         A small experimental language with observable code generation.\n\n\
         USAGE:\n\
         Installation:\n\
           cerune doctor\n\
           cerune install <new-directory> [--without-gui] [--without-process-runtime]\n\
         Parallel computation:\n\
           cerune emit-wgsl <file> --function <name> [-o <shader.wgsl>] [--ssa --pass <name>]\n\
           cerune compute <file> --function <name> --input <columns.json> [--backend cpu|gpu|compare|simd|compare-simd] [--workers <1..64>] [--gpu-api vulkan|dx12|metal --gpu-device hardware|software] [--atol <n>] [--rtol <n>] [--ssa --pass <name>] [--observe <new-directory>]\n\
         Source and projects:\n\
           Routes for project plan, run, test and grants: hir (default), mir, ssa, vm, {passes}\n\
           cerune debug-trace <trace.jsonl> [--event <number> | --dap]\n\
           cerune lsp\n\
           cerune check <file>\n\
           cerune project plan <name> --manifest <path> [--route <route>] [--json]\n\
           cerune project grant create <name> --manifest <path> --target <app> --route <route> --allow-read <directory> --file-root <directory> --permissions-sha256 <digest> --valid-for <seconds>\n\
           cerune project grant <show|revoke> <name>\n\
           cerune project run <name> --manifest <path> --allow-read <project-directory> [--route <route>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] [--permissions-sha256 <digest> | --saved-grant <name>] [run options] [-- <arguments...>]\n\
           cerune project init <new-directory>\n\
           cerune project lsp <name> --manifest <path> --allow-read <project-directory>\n\
           cerune project graph <name> --manifest <path> --allow-read <project-directory> [--json]\n\
           cerune project fmt <relative-source> --manifest <path> --allow-read <project-directory> [--check | --write]\n\
           cerune project list --manifest <path> [--json]\n\
           cerune project test --manifest <path> --tests <path> --allow-read <project-directory> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--plan-sha256 <digest>] [--json]\n\
           cerune project test preview --manifest <path> --tests <path> [--target <name> | --target=<name>] [--case <name> | --case=<name>] [--route <route>] [--json]\n\
           cerune project matrix <plan|run> --manifest <path> --tests <path> --matrix <path> [--allow-read <project-directory> [--plan-sha256 <digest>]] [--json]\n\
           cerune project test <list|plan> --manifest <path> --tests <path> [--json]\n\
           cerune project release plan --manifest <path> --tests <path> --release <path> --target <triple> [--json]\n\
           cerune project release verify --manifest <path> --tests <path> --release <path> --target <triple> --allow-read <project-directory> --build <directory> --receipt <new-file> [--json]\n\
           cerune project release package --receipt <candidate.json> --build <directory> --archive <new-file.tar.gz> [--json]\n\
           cerune project fetch (--allow-git <https-url> | --mirror <repository> --url <https-url>) [--subdir <directory>] --rev <commit> --git <git-path> -o <new-tar>\n\
           cerune project fetch --allow-registry <https-catalog-url> --package <name> --require <range> --curl <curl-path> [--ca-file <pem>] -o <new-package>\n\
           cerune project catalog --allow-read <package-directory> -o <new-catalog> <relative-package-file>...\n\
           cerune project pack --manifest <path> --allow-read <project-directory> -o <new-file>\n\
           cerune project lock --manifest <path> --allow-read <project-directory> -o <new-file>\n\
           cerune project lock --manifest <path> --allow-read <project-directory> (--check | --diff) [--json]\n\
           cerune project check --manifest <path> --allow-read <project-directory> [--sources] [--json]\n\
           cerune project build (ir|vm) <name> --manifest <path> [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] --allow-read <project-directory> --include-sources -o <new-file> [image build options]\n\
           cerune project build native <name> --manifest <path> [--profile <name>] [--source-sha256 <digest>] [--dependency-lock-sha256 <digest>] (--plan | --allow-read <project-directory>) --target <triple> --linker <clang-path> -o <new-directory> [native build options]\n\
         Build and format:\n\
           cerune build (ir|vm) (<file> --include-sources -o <new-file> | --source-stdin --include-sources --stdout) [--call-depth-limit <1..128>]\n\
           cerune inspect-image (ir|vm) (<file>|--image-stdin) [--json]\n\
           cerune release (ir|vm) <image-file> --include-sources -o <new-directory> [--manifest <path> --target <app>]\n\
           cerune inspect-release (ir|vm) <directory> [--manifest <path> --target <app>] [--release-sha256 <digest>] [--json]\n\
           cerune run-image (ir|vm) (<file> [--allow-stdin] [--manifest <path> --target <app> --permissions-sha256 <digest> [--file-root <directory>] [--process-config <json>]]|--image-stdin) [--clock-samples-ns <0,...>] [--diagnostic-format runtime-v1] [--trace <new-file>] [--argument-count-limit <count>] [--argument-byte-limit <bytes>] [-- <arguments...>]\n\
           cerune build native <file> --target <triple> --linker <clang-path> -o <new-directory> [--process-runtime <archive>] [--db-runtime <archive>] [--tcp-runtime <archive>] [--ssa] [--include-sources]\n\
           cerune release native <build-directory> -o <new-directory>\n\
           cerune fmt <file> [--let preserve|show|hide] [--infer preserve|show|hide] [--check | --write | -o <file>]\n\
         Inspect and generate:\n\
           cerune emit-sources <file> [-o <sources.json>]\n\
           cerune emit-ir <file> [-o <output.ceir>]\n\
           cerune emit-c <file> [--with-trace] [--target <triple>] [-o <output.c>]\n\
           cerune emit-clock-runtime [--with-trace] [-o <runtime.c>]\n\
           cerune emit-trace-runtime [-o <runtime.c>]\n\
           cerune emit-llvm <file> [--with-trace] --target <triple> [--annotate-origins] [-o <output.ll>]\n\
           cerune emit-wat <file> [--with-trace] [-o <output.wat>]\n\
           cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>\n\
             --include-sources adds source text and paths (including imports), IR, bytecode and plain WAT.\n\
           cerune emit-qbe <file> [--with-trace] --target <triple> [-o <output.ssa>]\n\
           cerune emit-lir <file> [--ssa] --target <triple> [-o <output.lir.txt>]\n\
           cerune emit-asm <file> [--with-trace] [--ssa] [--reuse-registers] [--target <triple>] [--annotate-origins] [-o <output.s>]\n\
           cerune emit-obj <file> [--with-trace] [--ssa] [--reuse-registers] --target <triple> [--annotate-origins] -o <output.o>\n\
           cerune observe <file> [--ssa [--pass <name>]] [--emit <name>]... [--reuse-registers] [--lir] [--object] --target <triple> -o <new-directory>\n\
             --emit: bytecode, c, llvm, qbe, wat, asm, obj, obj-origins (repeat for distinct outputs)\n\
             choose at most one of --object, --emit obj, --emit obj-origins\n\
           cerune emit-mir <file> [--ssa] [-o <output.txt>]\n\
           cerune emit-bytecode <file> [-o <output.cebc>]\n\
         Execute:\n\
           cerune run <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--clock-samples-ns <0,...>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]\n\
           cerune run-ir <file> [--trace <new-file> [--trace-db] [--trace-tcp]] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--clock-samples-ns <0,...>] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]\n\
           cerune run-mir <file> [--ssa] [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--clock-samples-ns <0,...>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]\n\
           cerune run-vm <file> [--db-config <json>] [--tcp-config <json>] [--ffi-config <json>] [--clock-samples-ns <0,...>] [--trace <new-file> [--trace-db] [--trace-tcp]] [--trace-event-limit <count>] [--trace-byte-limit <bytes>] [--file-root <directory>] [--process-config <json>] [--diagnostic-format runtime-v1] [-- <arguments...>]\n\
           cerune digest (--stdin | --compiler)\n\
           cerune --version\n\n\
         run / run-ir / run-mir / run-vm: replace <file> with --source-stdin to read a UTF-8 program (1 MiB) with no external connections.\n\
         run / run-ir: direct Cerune IR execution; run-mir: HIR -> MIR execution; run-vm: Bytecode -> VM.\n\
         run / run-ir / run-mir / run-vm / observe / build ir / build vm / emit-* (except emit-sources and emit-wat-library): --string-heap-limit <bytes> / --array-heap-limit <bytes>\n\
         --ssa: explicit scalar SSA construction for emit-mir / run-mir / emit-lir / emit-asm / emit-obj / observe; no optimization.\n\
         --pass ssa-sccp-v1: propagate constants, resolve branches and drop unused scalar values with --ssa.\n\
         --pass ssa-licm-v1: move loop-invariant integer and boolean temporaries with --ssa.\n\
         --pass ssa-copy-elim-v1: reuse integer and boolean values with --ssa.\n\
         --pass ssa-const-fold-v1: fold local integer and boolean expressions with --ssa, including build native.\n\
         run commands / emit-llvm / emit-qbe / emit-wat / emit-lir / emit-asm / emit-obj: --argument-count-limit <count> / --argument-byte-limit <bytes>; defaults: 4096 / 1048576.\n\
         First -- separates all program arguments from Cerune options.\n\
         Default: 67108864 bytes per heap; compile-time string budget is independent.\n",
        env!("CARGO_PKG_VERSION")
    );
}
