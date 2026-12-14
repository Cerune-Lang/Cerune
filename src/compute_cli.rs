use super::{
    ir_for, observation_bundle, parse_output_option, parse_ssa_option, read_source,
    render_compilation_result, required_path, ssa_cli, ssa_for, write_or_print,
};
use cerune_lang::{
    codegen::compute::{Backend, Device, Kernel, Options},
    mir::{self, ssa},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path, time::Instant};

fn columns(path: &str) -> Result<Vec<Vec<Value>>, String> {
    const LIMIT: u64 = 16 << 20;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("compute input: {e}"))?;
    if bytes.len() as u64 > LIMIT {
        return Err("compute input exceeds 16 MiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| {
        format!(
            "expected JSON array of columns at line {} column {}",
            e.line(),
            e.column()
        )
    })
}
fn options<'a>(args: &'a BTreeMap<String, String>) -> Result<Options<'a>, String> {
    let get = |s: &str| args.get(s).map(String::as_str);
    let backend = get("--backend").unwrap_or("cpu");
    let backend = match backend {
        "cpu" | "simd" | "compare-simd" => {
            if get("--gpu-api").is_some() || get("--gpu-device").is_some() {
                return Err("GPU options require --backend compare or gpu".into());
            }
            match backend {
                "simd" => Backend::Simd,
                "compare-simd" => Backend::CompareSimd,
                _ => Backend::Cpu,
            }
        }
        "gpu" | "compare" => {
            let Some(api @ ("vulkan" | "dx12" | "metal")) = get("--gpu-api") else {
                return Err("expected --gpu-api vulkan|dx12|metal".into());
            };
            let software = match get("--gpu-device") {
                Some("hardware") => false,
                Some("software") => true,
                _ => return Err("expected --gpu-device hardware|software".into()),
            };
            let d = Device { api, software };
            if backend == "gpu" {
                if get("--workers").is_some() {
                    return Err("--workers requires CPU execution".into());
                }
                Backend::Gpu(d)
            } else {
                Backend::Compare(d)
            }
        }
        _ => return Err("expected --backend cpu|gpu|compare|simd|compare-simd".into()),
    };
    if !matches!(backend, Backend::Compare(_))
        && (get("--atol").is_some() || get("--rtol").is_some())
    {
        return Err("tolerances require --backend compare".into());
    }
    let tolerance = |s: &str| {
        get(s)
            .unwrap_or("0")
            .parse::<f64>()
            .map_err(|_| format!("invalid {s}"))
    };
    Ok(Options {
        backend,
        workers: get("--workers")
            .unwrap_or("1")
            .parse()
            .map_err(|_| "invalid --workers")?,
        atol: tolerance("--atol")?,
        rtol: tolerance("--rtol")?,
    })
}

pub fn run(
    command: &str,
    mut args: impl Iterator<Item = String>,
    strings: u64,
    arrays: u64,
) -> Result<(), String> {
    let input = required_path(args.next(), "missing input file")?;
    let (rest, mode) = parse_ssa_option(args.collect())?;
    let mut flags = BTreeMap::new();
    let mut args = rest.into_iter();
    let mut out = Vec::new();
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
            .ok_or_else(|| format!("missing value for {flag}"))?;
        if command == "emit-wgsl" && flag != "--function" {
            out.extend([flag, val]);
            continue;
        }
        if !matches!(
            flag.as_str(),
            "--function"
                | "--input"
                | "--backend"
                | "--workers"
                | "--gpu-api"
                | "--gpu-device"
                | "--atol"
                | "--rtol"
                | "--observe"
        ) {
            return Err(format!("unknown compute option {flag}"));
        }
        if flags.insert(flag.clone(), val).is_some() {
            return Err(format!("duplicate {flag}"));
        }
    }
    let name = flags.get("--function").ok_or("missing --function")?;
    let t = Instant::now();
    let source = read_source(&input)?;
    let hir = ir_for(&source, strings, arrays)?;
    let mir = render_compilation_result(mir::lower(&hir).map_err(|e| e.diagnostic()), &source)?;
    let program = ssa_for(&mir, &source)?;
    let kernel = Kernel::compile_with_pass(&program, name, mode.pass())?;
    let compile_ns = t.elapsed().as_nanos();
    if command == "emit-wgsl" {
        return write_or_print(
            parse_output_option(
                &out,
                "cerune emit-wgsl <file> --function <name> [-o <shader.wgsl>]",
            )?,
            kernel.wgsl().into(),
        );
    }
    let opts = options(&flags)?;
    let input = columns(
        flags
            .get("--input")
            .ok_or("missing --input <columns.json>")?,
    )?;
    let mut run = kernel.run(&input, &opts);
    run.report["compile_ns"] = json!(compile_ns);
    if let Some(path) = flags.get("--observe") {
        let err = |e: mir::Error| source.render(&e.diagnostic());
        let mut files = vec![
            ("sources.json", source.source_manifest()),
            ("program.mir.txt", mir::text::emit(&mir)),
            ("program.ssa.txt", ssa::text::emit(&program).map_err(err)?),
            (
                "program.ssa-map.txt",
                ssa::mapping::emit(&program).map_err(err)?,
            ),
            ("kernel.wgsl", kernel.wgsl().into()),
            (
                "compute.json",
                serde_json::to_string_pretty(&run.report).map_err(|e| e.to_string())? + "\n",
            ),
        ];
        if let Some(f) = kernel.optimized() {
            files.extend(ssa_cli::artifacts(f, &source)?)
        }
        if let Err(e) = observation_bundle::write_new_directory(Path::new(path), &files) {
            return Err(if let Err(stop) = run.output {
                format!("{stop}; {e}")
            } else {
                e
            });
        }
    }
    let result = run.output?;
    if matches!(opts.backend, Backend::Compare(_) | Backend::CompareSimd) {
        eprintln!("compute comparison {}", run.report["comparison"])
    }
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}
