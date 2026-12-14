#[path = "compute/simd.rs"]
mod simd;

use cerune_lang::{
    codegen::compute::{Backend, Device, Kernel, Options},
    compile_to_ir,
    mir::{self, ssa},
};
use serde_json::{Value, json};
use std::{fs, process::Command};
fn program(s: &str) -> ssa::Program {
    ssa::construct(&mir::lower(&compile_to_ir(s).unwrap()).unwrap()).unwrap()
}
fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cerune"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn wrapping_compute_keeps_the_low_bits_at_each_operation() {
    for (ty, inputs, expected) in [
        (
            "u8",
            json!([[255, 129, 0], [2, 128, 1]]),
            json!([255, 129, 1]),
        ),
        (
            "i8",
            json!([[-128, 127, -2], [-1, 1, 65]]),
            json!([-127, -128, 127]),
        ),
        ("u32", json!([[4294967295u32], [4294967295u32]]), json!([2])),
    ] {
        let p = program(&format!(
            "fn sample(a:{ty},b:{ty})->{ty}{{return wrapping_add(wrapping_mul(a,b),1{ty});}}"
        ));
        let k = Kernel::compile(&p, "sample", true).unwrap();
        assert!(k.wgsl().contains("bitcast<u32>"));
        let columns: Vec<Vec<Value>> = serde_json::from_value(inputs).unwrap();
        let result = k.run(&columns, &Options::default());
        assert_eq!(json!(result.output.unwrap()), expected);
    }
}

#[test]
fn copies_can_be_removed_before_wgsl_emission_and_cpu_comparison() {
    let p = program("fn sample(x:i32)->i32 { y:i32=x; z:i32=y; return z+1; }");
    let k = Kernel::compile_with_pass(&p, "sample", Some(ssa::Pass::CopyElim)).unwrap();
    assert!(k.optimized().unwrap().record()["removed"].as_u64().unwrap() > 0);
    assert_eq!(k.manifest()["pass"], ssa::copy::PASS);
    let result = k.run(&[vec![json!(11), json!(-8)]], &Options::default());
    assert_eq!(json!(result.output.unwrap()), json!([12, -7]));
    assert_eq!(result.report["copy_check"]["exact"], 2);
}

#[test]
fn kernel_uses_scalar_columns_and_preserves_provenance() {
    let src = include_str!("../examples/compute/cells.ceru");
    let p = program(src);
    for (name, input, expected) in [
        (
            "channel",
            include_str!("../examples/compute/channel.json"),
            json!([160, 120, 140, 255]),
        ),
        (
            "exposure",
            include_str!("../examples/compute/exposure.json"),
            json!([19, -59, 2147483647]),
        ),
        (
            "heat",
            include_str!("../examples/compute/heat.json"),
            json!([4., 8., 4.]),
        ),
    ] {
        let k = Kernel::compile(&p, name, true).unwrap();
        assert!(k.wgsl().contains("lane >= n"));
        assert!(k.wgsl().contains("@workgroup_size(64)"));
        let cols: Vec<Vec<Value>> = serde_json::from_str(input).unwrap();
        let result = k.run(
            &cols,
            &Options {
                workers: 3,
                ..Options::default()
            },
        );
        assert_eq!(json!(result.output.unwrap()), expected);
        assert_eq!(result.report["fold_check"]["exact"], cols[0].len());
        for m in result.report["instructions"].as_array().unwrap() {
            let line = m["wgsl_line"].as_u64().unwrap() as usize;
            assert!(k.wgsl().lines().nth(line - 2).unwrap().contains("// MIR"));
        }
    }
}
#[test]
fn smallest_failure_position_survives_partitions_and_repeated_calls() {
    let src = "fn f(x:i32,y:i32)->u8{return u8(x/y);} print(9);";
    let p = program(src);
    let k = Kernel::compile(&p, "f", false).unwrap();
    let mut cols = vec![vec![json!(22); 130], vec![json!(2); 130]];
    cols[0][63] = json!(-10);
    cols[1][64] = json!(0);
    cols[1][129] = json!(0);
    for workers in [1, 2, 3, 8] {
        let stop = k.run(
            &cols,
            &Options {
                workers,
                ..Options::default()
            },
        );
        assert!(
            stop.output
                .unwrap_err()
                .starts_with("lane 63: integer-conversion-out-of-range")
        );
        assert_eq!(stop.report["failures_total"], 3);
        let origin = &stop.report["stop"]["fault"]["origin"];
        assert_eq!(origin["start"], src.find("u8(x/y)").unwrap());
        assert_eq!(origin["end"], src.find("u8(x/y)").unwrap() + 7);
        assert_eq!(
            k.run(&[vec![], vec![]], &Options::default())
                .output
                .unwrap(),
            vec![] as Vec<Value>
        );
    }
}
#[test]
fn unsupported_shapes_operations_and_types_fail_before_dispatch() {
    for s in [
        "fn f(x:i64)->i64{return x;}",
        "fn f(x:f64)->f64{return x;}",
        "fn f(x:i32)->i32{print(x);return x;}",
        "fn f(x:i32)->i32{mut y:i32=x;while(y>0){y=y-1;}return y;}",
        "fn g(x:u32)->u32{return x;} fn f(x:u32)->u32{return g(x);}",
        "fn f(a:[u8;2])->u8{return a[0];}",
    ] {
        assert!(Kernel::compile(&program(s), "f", false).is_err(), "{s}");
    }
    let p = program("fn f(a:i8,b:u8)->i8{return a+i8(b);}");
    let k = Kernel::compile(&p, "f", false).unwrap();
    let opts = Options::default();
    for input in [
        json!([]),
        json!([[1], [2, 3]]),
        json!([[128], [1]]),
        json!([[1], [-1]]),
        json!([[true], [0]]),
        json!([[0.25], [0]]),
    ] {
        let columns: Vec<Vec<Value>> = serde_json::from_value(input).unwrap();
        assert!(k.run(&columns, &opts).output.is_err());
    }
    let ok = [vec![json!(1)], vec![json!(1)]];
    for workers in [0, 65] {
        assert!(k.run(&ok, &Options { workers, ..opts }).output.is_err());
    }
    assert!(
        k.run(
            &ok,
            &Options {
                rtol: f64::NAN,
                ..opts
            }
        )
        .output
        .is_err()
    );
    let gpu = Options {
        backend: Backend::Gpu(Device {
            api: "unknown",
            software: false,
        }),
        ..opts
    };
    assert!(k.run(&ok, &gpu).output.unwrap_err().contains("GPU"));
}

#[test]
fn f32_validates_intermediate_results_even_if_discarded() {
    let p = program("fn f(x:f32)->f32{y:f32=x*x;return x;}");
    let k = Kernel::compile(&p, "f", false).unwrap();
    for x in [1e30, 1e-20, 1e-40] {
        let r = k.run(&[vec![json!(x)]], &Options::default());
        assert!(r.output.is_err(), "{x}");
    }
}

#[test]
fn cli_records_reproducible_code_without_input_values_or_running_main() {
    let tmp = std::env::temp_dir().join(format!("cerune-compute-test-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let obs = tmp.join("run");
    let path = obs.to_str().unwrap();
    let src = "examples/compute/cells.ceru";
    let args = [
        "compute",
        src,
        "--function",
        "exposure",
        "--input",
        "examples/compute/exposure.json",
        "--ssa",
        "--pass",
        ssa::fold::PASS,
    ];
    let plain = cli(&args);
    assert!(plain.status.success());
    assert_eq!(
        String::from_utf8(plain.stdout.clone()).unwrap().trim(),
        "[19,-59,2147483647]"
    );
    let mut with = args.to_vec();
    with.extend(["--observe", path]);
    let logged = cli(&with);
    assert_eq!(plain.stdout, logged.stdout);
    assert!(logged.status.success());
    let record = fs::read_to_string(obs.join("compute.json")).unwrap();
    assert!(!record.contains("2147483647"));
    let mut emit = vec!["emit-wgsl", src, "--function", "exposure"];
    emit.extend_from_slice(&args[6..]);
    assert_eq!(
        cli(&emit).stdout,
        fs::read(obs.join("kernel.wgsl")).unwrap()
    );
    assert!(obs.join("program.fold.json").is_file());
    assert!(obs.join("program.ssa.txt").is_file());
    assert!(!cli(&with).status.success());
    for extra in [
        vec!["--workers", "0"],
        vec!["--function", "heat"],
        vec!["--gpu-device", "hardware"],
        vec!["--backend", "compare"],
        vec!["--atol", "0.1"],
    ] {
        let mut options = args.to_vec();
        options.extend(extra);
        assert!(!cli(&options).status.success());
    }
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn computed_constants_reach_wgsl_and_match_the_original_cpu_kernel() {
    let p = program(
        "fn sample(x:i32)->i32{mut v:i32=0; if x>0 {v=3*2;} else {v=6;} if v==6 {return x+v;} return 1/0;}",
    );
    let k = Kernel::compile_with_pass(&p, "sample", Some(ssa::Pass::Sccp)).unwrap();
    assert_eq!(k.manifest()["pass"], ssa::sccp::PASS);
    assert_eq!(
        k.optimized().unwrap().record()["functions"][0]["decisions"][0]["taken"],
        true
    );
    let r = k.run(&[vec![json!(11), json!(-8)]], &Options::default());
    assert_eq!(json!(r.output.unwrap()), json!([17, -2]));
    assert_eq!(r.report["sccp_check"]["exact"], 2);
}

#[test]
fn only_valid_gpu_requests_can_prepare_a_pipeline() {
    let p = program("fn f(x:i32)->i32{return x+1;}");
    let kernel = Kernel::compile(&p, "f", false).unwrap();
    let error = |backend, workers| {
        kernel
            .prepare_gpu(Options {
                backend,
                workers,
                ..Options::default()
            })
            .err()
            .expect("invalid request")
    };
    assert!(error(Backend::Cpu, 1).contains("requires gpu"));
    let gpu = Backend::Gpu(Device {
        api: "invalid",
        software: false,
    });
    assert!(error(gpu, 2).contains("workers"));
    if cfg!(feature = "gpu") {
        assert!(error(gpu, 1).contains("GPU setup:"));
    } else {
        assert!(error(gpu, 1).contains("GPU unavailable"));
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "set CERUNE_TEST_GPU_API and CERUNE_TEST_GPU_DEVICE for an explicit adapter"]
fn reuse_gpu_for_changed_columns_after_stops_and_input_errors() {
    let api = std::env::var("CERUNE_TEST_GPU_API").unwrap();
    let software = match std::env::var("CERUNE_TEST_GPU_DEVICE").unwrap().as_str() {
        "hardware" => false,
        "software" => true,
        _ => panic!("set CERUNE_TEST_GPU_DEVICE to hardware or software"),
    };
    let p = program("fn f(x:i32)->i32{return x+1;}");
    let kernel = Kernel::compile(&p, "f", false).unwrap();
    let device = Device {
        api: &api,
        software,
    };
    for backend in [Backend::Compare(device), Backend::Gpu(device)] {
        let mut batch = kernel
            .prepare_gpu(Options {
                backend,
                ..Options::default()
            })
            .unwrap();
        let first = batch.run(&[vec![json!(1)]]);
        assert_eq!(first.output.unwrap(), vec![json!(2)]);
        let id = &first.report["device"];
        assert!(id["shader_sha256"].is_string());
        let mut bad = vec![json!(1); 129];
        for index in [1, 64, 128] {
            bad[index] = json!(i32::MAX);
        }
        let failed = batch.run(&[bad.clone()]);
        let cpu = kernel.run(&[bad], &Options::default());
        assert_eq!(failed.output, cpu.output);
        assert_eq!(failed.report["stop"], cpu.report["stop"]);
        assert_eq!(failed.report["failures_total"], 3);
        assert!(batch.run(&[vec![json!(false)]]).output.is_err());
        for n in [0, 65, 3, 64] {
            let next = batch.run(&[vec![json!(-9); n]]);
            assert_eq!(next.output.unwrap(), vec![json!(-8); n]);
            assert_eq!(&next.report["device"], id);
            assert_eq!(next.report["prepared_setup_ns"], json!(batch.setup_ns()));
            assert_eq!(next.report["setup_ns"], 0);
            assert!(next.report.get("stop").is_none() && next.report.get("error").is_none());
            assert_eq!(next.report.get("compute_ns").is_some(), n > 0);
            if matches!(backend, Backend::Compare(_)) {
                assert_eq!(next.report["comparison"]["exact"], n);
            }
        }
    }
}
