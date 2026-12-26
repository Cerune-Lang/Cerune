use cerune_lang::{compile_to_ir, ir, modules, types::IntegerType};
use ir::{ExprKind, StatementKind, Type};
use std::fmt::Write;

const IMPORTS: &str = r#"
import "std:num::limits" as n;
import "std:num::float::limits" as f;
import "std:math::constants" as m;
import "std:time::units" as t;
import "std:bytes::units" as b;
import "std:ascii" as a;
"#;

#[test]
fn integer_limits_and_units_have_the_declared_width_and_value() {
    use IntegerType::*;
    let mut cases = Vec::new();
    for (ty, width, signed) in [
        (I8, 8, true),
        (U8, 8, false),
        (I16, 16, true),
        (U16, 16, false),
        (I32, 32, true),
        (U32, 32, false),
        (I64, 64, true),
        (U64, 64, false),
    ] {
        let end = 1i128 << (width - i128::from(signed));
        cases.push((format!("n::{ty:?}_MIN"), ty, if signed { -end } else { 0 }));
        cases.push((format!("n::{ty:?}_MAX"), ty, end - 1));
        cases.push((format!("n::{ty:?}_BITS"), I64, width));
    }
    for (name, value) in [
        ("f::F32_BITS", 32),
        ("f::F64_BITS", 64),
        ("f::F32_MANTISSA_DIGITS", 24),
        ("f::F64_MANTISSA_DIGITS", 53),
        ("t::SECONDS_PER_MINUTE", 60),
        ("t::MINUTES_PER_HOUR", 60),
        ("t::SECONDS_PER_HOUR", 3600),
        ("t::MILLISECONDS_PER_MINUTE", 60000),
        ("t::MILLISECONDS_PER_SECOND", 1000),
        ("t::MICROSECONDS_PER_MILLISECOND", 1000),
        ("t::NANOSECONDS_PER_MICROSECOND", 1000),
        ("t::MICROSECONDS_PER_SECOND", 1_000_000),
        ("t::NANOSECONDS_PER_MILLISECOND", 1_000_000),
        ("t::NANOSECONDS_PER_SECOND", 1_000_000_000),
        ("b::BITS_PER_BYTE", 8),
        ("b::BYTES_PER_KIB", 1024),
        ("b::BYTES_PER_MIB", 1 << 20),
        ("b::BYTES_PER_GIB", 1 << 30),
    ] {
        cases.push((name.into(), I64, value));
    }
    for (name, value) in [
        ("NUL", b'\0'),
        ("LF", b'\n'),
        ("CR", b'\r'),
        ("TAB", b'\t'),
        ("SPACE", b' '),
        ("MINUS", b'-'),
        ("ZERO", b'0'),
        ("NINE", b'9'),
    ] {
        cases.push((format!("a::{name}"), U8, i128::from(value)));
    }
    let mut source = IMPORTS.to_owned();
    let mut expected = String::new();
    for (i, (name, ty, value)) in cases.into_iter().enumerate() {
        writeln!(source, "x{i}: {} = {name}; print(x{i});", ty.name()).unwrap();
        writeln!(expected, "{value}").unwrap();
    }
    let program = compile_to_ir(&source).unwrap();
    assert!(program.function_definitions.is_empty());
    assert_eq!(cerune_lang::run_vm(&source).unwrap(), expected);
}

#[test]
fn references_identify_the_definition_and_each_use_without_reading_a_clock() {
    let source = r#"import "std:time::units" as t;
print(t::SECONDS_PER_HOUR);
print(t::SECONDS_PER_HOUR);"#;
    let compilation = modules::from_source(source).unwrap();
    let sources = &compilation.sources;
    let ir = compilation.to_ir().unwrap();
    let mut references = Vec::new();
    for stmt in &ir.statements {
        let StatementKind::Print { value } = &stmt.kind else {
            panic!()
        };
        let ExprKind::Constant { id, value: literal } = &value.kind else {
            panic!()
        };
        let definition = &ir.constant_definitions[*id];
        assert!(matches!(
            sources.get(definition.span.source_id()).unwrap().kind(),
            cerune_lang::source::SourceKind::Standard {
                identifier: "std:time::units",
                version: 1
            }
        ));
        assert_eq!(
            sources.slice(definition.initializer.span),
            Some("SECONDS_PER_MINUTE * MINUTES_PER_HOUR")
        );
        assert_eq!(sources.slice(value.span), Some("t::SECONDS_PER_HOUR"));
        assert_ne!(value.span.source_id(), definition.span.source_id());
        assert!(matches!(literal.kind, ExprKind::Integer(3600)));
        references.push((*id, value.id, value.span));
    }
    assert_eq!(references.len(), 2);
    assert_eq!(references[0].0, references[1].0);
    assert_ne!(references[0].1, references[1].1);
    assert_ne!(references[0].2, references[1].2);
    let wat = cerune_lang::codegen::wat::emit_wat(&ir).unwrap();
    assert!(!wat.contains("clock_monotonic_ns_v1"));
}

#[test]
fn both_precisions_round_to_the_expected_bits() {
    use std::{f32, f64};
    let mut source = IMPORTS.to_owned();
    let mut expected = Vec::new();
    for (module, name, narrow, wide) in [
        ("m", "PI", f32::consts::PI, f64::consts::PI),
        ("m", "TAU", f32::consts::TAU, f64::consts::TAU),
        ("m", "E", f32::consts::E, f64::consts::E),
        ("m", "SQRT_2", f32::consts::SQRT_2, f64::consts::SQRT_2),
        ("f", "MIN", f32::MIN, f64::MIN),
        ("f", "MAX", f32::MAX, f64::MAX),
        ("f", "MIN_POSITIVE", f32::MIN_POSITIVE, f64::MIN_POSITIVE),
        ("f", "MIN_SUBNORMAL", f32::from_bits(1), f64::from_bits(1)),
        ("f", "EPSILON", f32::EPSILON, f64::EPSILON),
        ("f", "INFINITY", f32::INFINITY, f64::INFINITY),
        ("f", "NEG_INFINITY", f32::NEG_INFINITY, f64::NEG_INFINITY),
        ("f", "NAN", f32::NAN, f64::NAN),
    ] {
        writeln!(
            source,
            "print({module}::F32_{name});print({module}::F64_{name});"
        )
        .unwrap();
        expected.push((name, Type::F32, f64::from(narrow)));
        expected.push((name, Type::F64, wide));
    }
    let p = compile_to_ir(&source).unwrap();
    assert_eq!(p.statements.len(), expected.len());
    for (stmt, (name, ty, want)) in p.statements.iter().zip(expected) {
        let StatementKind::Print { value } = &stmt.kind else {
            panic!()
        };
        assert_eq!(value.ty, ty, "{name}");
        let ExprKind::Constant { value, .. } = &value.kind else {
            panic!()
        };
        let ExprKind::Float { text } = &value.kind else {
            panic!()
        };
        let got = text.parse::<f64>().unwrap();
        if want.is_nan() {
            assert!(got.is_nan(), "{name}");
        } else {
            assert_eq!(got.to_bits(), want.to_bits(), "{name}");
        }
    }
}
