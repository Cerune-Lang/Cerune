use super::*;
use crate::{ir::NodeId, source::Span};
use std::process::Command;

const SITE: Origin = Origin {
    node_id: NodeId(82),
    span: Span::new(15, 26),
};

fn bind(
    registry: &mut Registry,
    file: &std::path::Path,
    name: &str,
    signature: Signature,
    allowed: bool,
) {
    let binding = Binding {
        name: name.into(),
        library: file.to_owned(),
        symbol: name.into(),
        signature,
    };
    // SAFETY: the test supplies the C prototypes from probe.c.
    unsafe { registry.register(binding, allowed) }.unwrap();
}

#[test]
fn rejected_requests_never_load_a_library() {
    let mut registry = Registry::default();
    let path = std::env::current_dir().unwrap().join("absent-library");
    let sig = Signature {
        parameters: vec![N::F32],
        result: Some(N::F32),
    };
    bind(&mut registry, &path, "denied", sig.clone(), false);
    bind(&mut registry, &path, "echo_f32", sig.clone(), true);
    for (name, error) in [
        ("unknown", Error::Unregistered),
        ("denied", Error::PermissionDenied),
        ("echo_f32", Error::SignatureMismatch),
    ] {
        assert_eq!(
            registry.call(name, None, &[Scalar::F64(1.0)], SITE),
            Err(error)
        );
        let report = registry.last_report().unwrap();
        assert_eq!(report.outcome, Err(error));
        assert_eq!(report.origin, SITE);
        assert!(registry.libraries.is_empty());
    }
    assert_eq!(
        registry.call("echo_f32", Some(&sig), &[Scalar::F32(1.0)], SITE),
        Err(Error::LoadFailed)
    );
}

#[test]
fn typed_and_dynamic_calls_use_the_same_c_symbols_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir
        .path()
        .join(format!("probe.{}", std::env::consts::DLL_EXTENSION));
    let compiler = std::env::var_os("CERUNE_TEST_CC")
        .unwrap_or_else(|| if cfg!(windows) { "clang" } else { "cc" }.into());
    let mut build = Command::new(&compiler);
    build.current_dir(dir.path());
    if !cfg!(windows) {
        build.arg("-fPIC");
    }
    let output = build
        .arg(if cfg!(target_os = "macos") {
            "-dynamiclib"
        } else {
            "-shared"
        })
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/ffi/probe.c"
        ))
        .arg("-o")
        .arg(&file)
        .output();
    let output = output.unwrap_or_else(|e| panic!("C test compiler {compiler:?}: {e}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut registry = Registry::default();
    let count = Signature {
        parameters: vec![],
        result: Some(N::Integer(I::U64)),
    };
    bind(&mut registry, &file, "count_calls", count.clone(), true);
    bind(
        &mut registry,
        &file,
        "mark",
        Signature {
            parameters: vec![],
            result: None,
        },
        true,
    );
    bind(&mut registry, &file, "absent", count.clone(), true);
    let args = [
        Scalar::I8(-1),
        Scalar::U16(4),
        Scalar::I32(-2),
        Scalar::U64(6),
        Scalar::F32(0.25),
        Scalar::F64(0.5),
    ];
    let signature = Signature {
        parameters: args.iter().map(Scalar::kind).collect(),
        result: Some(N::F64),
    };
    bind(&mut registry, &file, "mixed", signature.clone(), true);
    let calls = |r: &mut Registry| {
        r.call("count_calls", Some(&count), &[], SITE)
            .unwrap()
            .unwrap()
    };
    assert_eq!(
        registry.call("mixed", None, &args[..5], SITE),
        Err(Error::SignatureMismatch)
    );
    let mut wrong = signature.clone();
    wrong.result = Some(N::F32);
    assert_eq!(
        registry.call("mixed", Some(&wrong), &args, SITE),
        Err(Error::SignatureMismatch)
    );
    assert_eq!(
        registry.call("absent", None, &[], SITE),
        Err(Error::MissingSymbol)
    );
    assert_eq!(calls(&mut registry), Scalar::U64(0));
    for (index, declaration) in [Some(&signature), None].into_iter().enumerate() {
        assert_eq!(
            registry.call("mixed", declaration, &args, SITE),
            Ok(Some(Scalar::F64(7.75)))
        );
        let report = registry.last_report().unwrap();
        assert_eq!(report.origin, SITE);
        assert_eq!(report.argument_count, 6);
        assert_eq!(Some(report), registry.last_report());
        assert_eq!(calls(&mut registry), Scalar::U64(index as u64 + 1));
    }
    assert_eq!(registry.call("mark", None, &[], SITE), Ok(None));
    for value in [
        Scalar::I8(i8::MIN),
        Scalar::U8(u8::MAX),
        Scalar::I16(i16::MIN),
        Scalar::U16(u16::MAX),
        Scalar::I32(i32::MIN),
        Scalar::U32(u32::MAX),
        Scalar::I64(i64::MIN),
        Scalar::U64(u64::MAX),
        Scalar::F32(-0.0),
        Scalar::F64(f64::INFINITY),
    ] {
        let name = format!("echo_{}", value.kind().name());
        let sig = Signature {
            parameters: vec![value.kind()],
            result: Some(value.kind()),
        };
        bind(&mut registry, &file, &name, sig, true);
        let echoed = registry.call(&name, None, &[value], SITE).unwrap().unwrap();
        assert_eq!(echoed, value);
        if let Scalar::F32(zero) = echoed {
            assert_eq!(zero.to_bits(), (-0.0f32).to_bits());
        }
    }
    assert_eq!(calls(&mut registry), Scalar::U64(13));
    assert_eq!(registry.libraries.len(), 1);
}

#[test]
fn configuration_is_explicit_and_rejects_ambiguous_or_unsupported_entries() {
    use serde_json::json;
    let entry = json!({
        "name":"echo", "library":std::env::current_dir().unwrap().join("absent-library"),
        "symbol":"echo_u32", "abi":"C", "parameters":["u32"], "result":"u32"
    });
    let load = |entries: serde_json::Value| {
        let config = json!({"schema":"cerune-ffi-v1","functions":entries});
        // SAFETY: no test library exists here; this host denies every name.
        unsafe { Registry::from_config(config.to_string().as_bytes(), |_| false) }
    };
    let mut registry = load(json!([entry])).unwrap();
    assert_eq!(
        registry.call("echo", None, &[Scalar::U32(7)], SITE),
        Err(Error::PermissionDenied)
    );
    assert!(registry.libraries.is_empty());
    assert_eq!(
        load(json!([entry, entry])).err(),
        Some(Error::DuplicateName)
    );
    for (key, value) in [
        ("symbol", json!("nul\0name")),
        ("library", json!("relative.so")),
        (
            "library",
            json!(std::env::current_dir().unwrap().join("bad\0library")),
        ),
        ("abi", json!("stdcall")),
        ("parameters", json!(["void"])),
        ("parameters", json!(vec!["i64"; MAX_PARAMETERS + 1])),
        ("result", json!("pointer")),
        ("unknown", json!(true)),
    ] {
        let mut bad = entry.clone();
        bad[key] = value;
        assert!(load(json!([bad])).is_err(), "{key}");
    }
}
