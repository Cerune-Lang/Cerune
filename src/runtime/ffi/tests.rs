use super::*;
use crate::{ir::NodeId, source::Span};
#[path = "notification_tests.rs"]
mod notification_tests;
#[path = "../../../tests/support/ffi.rs"]
mod probe;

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
    let file = probe::build(dir.path());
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

#[test]
fn both_byte_abis_preserve_progress_and_release_each_transfer_once() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let file = probe::build(dir.path());
    let owned = |name: &str, context: &str, release: &str| json!({"name":name,"abi":"cerune-owned-v1","library":file,"symbol":"copy_owned","context":context,"release":release});
    let buffer = |name: &str, context: &str| json!({"name":name,"abi":"cerune-buffer-v1","library":file,"symbol":"copy_buffer","context":context});
    let config = json!({"schema":"cerune-ffi-v1","functions":[
        buffer("borrow",""),buffer("short","partial"),buffer("bad","overread"),
        owned("owned","","release_output"),owned("limited","partial","release_output"),
        owned("double","partial","release_error"),owned("error","","release_error"),
        owned("overrun","overrun","release_output"),owned("null","missing","release_output"),
        owned("denied","","release_output"),owned("absent","","missing_release")
    ]});
    // SAFETY: all present symbols implement the header. Invalid counts do
    // not involve invalid writes. The missing release must prevent entry.
    let mut registry =
        unsafe { Registry::from_config(config.to_string().as_bytes(), |name| name != "denied") }
            .unwrap();
    for name in ["count_calls", "count_releases"] {
        bind(
            &mut registry,
            &file,
            name,
            Signature {
                parameters: vec![],
                result: Some(N::Integer(I::U64)),
            },
            true,
        );
    }
    let input = [0, 255, 13, 10];
    let mut out = [0; 4];
    let counter = |registry: &mut Registry, name: &str| {
        registry.call(name, None, &[], SITE).unwrap().unwrap()
    };
    for (name, reason) in [
        ("unknown", Error::Unregistered),
        ("denied", Error::PermissionDenied),
        ("count_calls", Error::SignatureMismatch),
        ("absent", Error::MissingSymbol),
    ] {
        let report = registry.call_bytes(name, &input, &mut out, SITE);
        assert_eq!(report.outcome, Err(reason));
        assert_eq!(report.code, None);
        assert_eq!(report.release_code, None);
    }
    assert_eq!(
        registry.call("owned", None, &[], SITE),
        Err(Error::SignatureMismatch)
    );
    assert_eq!(counter(&mut registry, "count_calls"), Scalar::U64(0));
    let mut released = 0;
    for (name, len, reason, release) in [
        ("borrow", 4, None, None),
        ("short", 2, Some(Error::CallFailed), None),
        ("bad", 0, Some(Error::InvalidResult), None),
        ("owned", 4, None, Some(0)),
        ("limited", 2, Some(Error::CallFailed), Some(0)),
        ("error", 4, Some(Error::ReleaseFailed), Some(-9)),
        ("double", 2, Some(Error::CallFailed), Some(-9)),
        ("overrun", 0, Some(Error::InvalidResult), Some(0)),
        ("null", 0, Some(Error::InvalidResult), None),
    ] {
        out.fill(42);
        let report = registry.call_bytes(name, &input, &mut out, SITE);
        assert_eq!(report.origin, SITE);
        assert_eq!(report.outcome.err(), reason, "{name}: {report:?}");
        assert_eq!(report.release_code, release);
        assert_eq!(report.copied, len);
        if len == 2 {
            assert_eq!(
                (report.processed, report.written, report.code),
                (2, 2, Some(-7))
            );
        }
        assert_eq!(out[..len as usize], input[..len as usize]);
        released += u64::from(release.is_some());
        assert_eq!(
            counter(&mut registry, "count_releases"),
            Scalar::U64(released)
        );
    }
    let empty = registry.call_bytes("owned", &[], &mut [], SITE);
    assert_eq!(empty.release_code, Some(0));
    assert_eq!(
        counter(&mut registry, "count_releases"),
        Scalar::U64(released + 1)
    );
    assert_eq!(counter(&mut registry, "count_calls"), Scalar::U64(10));
}

#[test]
fn byte_profiles_require_explicit_lifetimes_and_unique_names() {
    use serde_json::json;
    let entry = json!({"name":"bytes","library":std::env::current_dir().unwrap().join("absent"),"symbol":"read_bytes","abi":"cerune-owned-v1","release":"release_bytes"});
    let load = |functions| {
        let config = json!({"schema":"cerune-ffi-v1","functions":functions});
        // SAFETY: no code can be loaded. Every registration is denied.
        unsafe { Registry::from_config(config.to_string().as_bytes(), |_| false) }
    };
    for (key, value) in [
        ("abi", "cerune-buffer-v1"),
        ("context", "a\0b"),
        ("release", "read_bytes"),
        ("release", ""),
        ("release", "a\0"),
        ("library", "relative"),
    ] {
        let mut bad = entry.clone();
        bad[key] = json!(value);
        assert!(load(json!([bad])).is_err(), "{key}");
    }
    let mut missing = entry.clone();
    missing.as_object_mut().unwrap().remove("release");
    assert!(load(json!([missing])).is_err());
    let scalar = json!({"name":"bytes","library":entry["library"],"symbol":"size","abi":"C","parameters":[],"result":"u64"});
    assert_eq!(
        load(json!([scalar, entry])).err(),
        Some(Error::DuplicateName)
    );
}
