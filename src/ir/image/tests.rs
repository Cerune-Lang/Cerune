use super::*;
use crate::ir_executor;
use serde_json::Value as Json;
mod arguments;
mod arrays;
mod bindings;
mod borrowed_function_values;
mod borrowed_records;
mod branches;
mod bundled_sources;
mod capacity;
mod captured_dispatch;
mod clock;
mod compact;
mod compact_rows;
mod constant_calls;
mod constant_integer_uses;
mod constant_owners;
mod constant_records;
mod constant_text;
mod conversions;
mod data_constants;
mod defer;
mod dense;
mod display;
mod enum_arrays;
mod equality;
mod files;
mod fixed;
mod flush;
mod functions;
mod generic_function_values;
mod generics;
mod input;
mod large;
mod legacy_dispatch;
mod logical;
mod loops;
mod machine;
mod multiple_dispatch;
mod multiple_slots;
mod named_dispatch;
mod nested;
mod operators;
mod origins;
mod owned;
mod process;
mod project_ids;
mod records;
mod runtime_arithmetic;
mod runtime_attempt;
mod runtime_dispatch;
mod runtime_forward;
mod runtime_guards_ir;
mod runtime_guards_vm;
mod selection;
mod slices;
mod sources;
mod static_data;
mod strings;
mod tuples;
mod utf8;
mod variants;
mod void_dispatch;

fn load(reader: impl Read) -> Result<(Program, SourceMap, NonZeroU32), &'static str> {
    let image = load_ir(reader)?;
    Ok((
        Arc::unwrap_or_clone(image.program),
        image.sources,
        image.call_depth_limit,
    ))
}

fn save(source: &str) -> (Vec<u8>, Vec<u8>) {
    // Match the CLI's source IDs for both single-file input and bundled imports.
    let (ast, sources) = crate::modules::parse_inline_with_sources("<memory>", source).unwrap();
    let program = crate::ir::builder::build(&ast).unwrap();
    let depth = NonZeroU32::new(128).unwrap();
    let ir = save_ir_with_sources(&program, &sources, depth).unwrap();
    let vm = save_vm_with_sources(&program, &sources, depth).unwrap();
    assert_eq!(load_ir(&ir[..]).unwrap().program(), &program);
    (ir, vm)
}

fn images(code: &str) -> (Json, Json) {
    let map = SourceMap::with_anonymous("sample.ceru", code);
    let source = map.get(crate::source::SourceId::ANONYMOUS).unwrap();
    let mut program = crate::compile_source_to_ir(source).unwrap();
    // Literal payloads are part of the saved program, even with no dynamic budget.
    program.string_heap_limit = 0;
    let depth = NonZeroU32::new(3).unwrap();
    let ir = save_ir(&program, source, depth).unwrap();
    let machine = save_vm(&program, source, depth).unwrap();
    assert_eq!(load_ir(ir.as_slice()).unwrap().program(), &program);
    assert_eq!(
        crate::bytecode::format_program(load_vm(machine.as_slice()).unwrap().program()),
        crate::bytecode::format_program(&crate::bytecode::lower(&program).unwrap())
    );
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&machine).unwrap(),
    )
}

fn reject_edits(image: &Json, edits: &[(&str, Json)]) {
    for (pointer, edit) in edits {
        let mut changed = image.clone();
        *changed
            .pointer_mut(pointer)
            .unwrap_or_else(|| panic!("missing {pointer}")) = edit.clone();
        let bytes = serde_json::to_vec(&changed).unwrap();
        let rejected = if image.get("vm_format_version").is_some() {
            load_vm(bytes.as_slice()).is_err()
        } else {
            load_ir(bytes.as_slice()).is_err()
        };
        assert!(rejected, "accepted {pointer}");
    }
}

const NEXT: &str = "fn next(value: i64) -> i64 { return value + 1; }\nprint(next(41));";
const REASSIGN: &str = "mut value: i64 = 40;\nvalue = value + 2;\nprint(value);\n";
const BINDING_SUM: &str = "value: i64 = 40;\nprint(value + 2);\n";
const SUM: &str = "print(7);\nprint(40 + 2);\n";
const OVERFLOW: &str = "// 加算\r\nprint(7);\r\nprint(9223372036854775807 + 1);\r\nprint(9);\r\n";

fn compiled(text: &str) -> (Image, Program) {
    let mut map = SourceMap::new();
    let id = map.add("sum.ceru", text);
    let file = map.get(id).unwrap();
    let mut program = crate::compile_source_to_ir(file).unwrap();
    program.string_heap_limit = 31;
    program.array_heap_limit = 47;
    let image = encode(
        NodeLayout::Named,
        &program,
        super::sources::Inputs::one(file).unwrap(),
        NonZeroU32::new(3).unwrap(),
    )
    .unwrap();
    (image, program)
}

fn reload_file(case: &str, image: &Image) -> (Program, SourceMap, NonZeroU32) {
    use std::fs::File;
    let path = std::env::temp_dir().join(format!(
        "cerune-image-{case}-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    serde_json::to_writer(File::create_new(&path).unwrap(), image).unwrap();
    let restored = load(File::open(&path).unwrap());
    std::fs::remove_file(path).unwrap();
    restored.unwrap()
}

#[test]
fn saved_ir_preserves_output_stop_and_origins() {
    for (case, text, stdout) in [
        ("sum", SUM, Some("7\n42\n")),
        ("call", NEXT, Some("42\n")),
        (
            "argument-order",
            "fn first(a: i64, b: i64) -> i64 { return a; }\nfn mark(n: i64) -> i64 { print(n); return n; }\nprint(first(mark(1), mark(2)));",
            Some("1\n2\n1\n"),
        ),
        (
            "forward",
            "fn choose(x: bool) -> bool { return later(x); }\nfn later(x: bool) -> bool { return x; }\nprint(choose(true));",
            Some("true\n"),
        ),
        ("binding", BINDING_SUM, Some("42\n")),
        ("reassign", REASSIGN, Some("42\n")),
        (
            "copy_before_assignment",
            "mut flag: bool = false; saved: bool = flag; flag = true; print(saved); print(flag); flag = saved; print(flag);",
            Some("false\ntrue\nfalse\n"),
        ),
        (
            "references",
            "on: bool = true; mut a: i64 = 40; b: i64 = a; print(on); print(b + 2);",
            Some("true\n42\n"),
        ),
        ("overflow", OVERFLOW, None),
    ] {
        let (image, program) = compiled(text);
        let expected = ir_executor::run_with_call_limit(&program, image.call_depth_limit);
        let (restored, sources, limit) = reload_file(case, &image);
        assert_eq!(limit, image.call_depth_limit);
        assert_eq!(restored, program);
        let actual = ir_executor::run_with_call_limit(&restored, limit);
        assert_eq!(actual, expected);
        if let Some(stdout) = stdout {
            assert_eq!(actual.unwrap(), stdout);
        } else {
            let error = actual.unwrap_err();
            assert_eq!(error.output(), "7\n");
            let failure = error.runtime_failure().unwrap();
            assert_eq!(failure.code.name(), "integer-overflow");
            let (file, pos) = sources.resolve(failure.span).unwrap();
            assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 3, 7));
            assert_eq!(sources.slice(failure.span), Some("9223372036854775807 + 1"));
        }
    }
}

#[test]
fn execution_uses_saved_operations_even_when_the_source_text_changes() {
    let (mut image, _) = compiled(SUM);
    image.source_text = image.source_text.replace("40 + 2", "10 + 1");
    let bytes = serde_json::to_vec(&image).unwrap();
    let (program, _, limit) = load(bytes.as_slice()).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(&program, limit).unwrap(),
        "7\n42\n"
    );
}

#[test]
fn malformed_images_are_rejected_before_execution() {
    use serde_json::json;
    let (image, _) = compiled(OVERFLOW);
    let original = serde_json::to_value(&image).unwrap();
    for (field, invalid) in [
        ("/format_version", json!(MAX_IR_FORMAT + 1)),
        ("/semantics_version", json!(2)),
        ("/entry", json!({"function": 0})),
        ("/call_depth_limit", json!(0)),
        ("/call_depth_limit", json!(129)),
        ("/array_heap_limit", json!(u64::MAX)),
        ("/string_heap_limit", json!(u64::MAX)),
        ("/entry/top_level/0/id", json!(64)),
        (
            "/entry/top_level/1/id",
            original.pointer("/entry/top_level/0/id").unwrap().clone(),
        ),
        ("/entry/top_level/0/file", json!(2)),
        ("/entry/top_level/0/start", json!(4)),
        ("/entry/top_level/0/end", json!(0)),
        ("/entry/top_level/0/end", json!(4096)),
        ("/entry/top_level/0/op/print_i64/op", json!({"i64": "7"})),
    ] {
        let mut invalid_image = original.clone();
        *invalid_image.pointer_mut(field).unwrap() = invalid;
        assert!(
            load(&serde_json::to_vec(&invalid_image).unwrap()[..]).is_err(),
            "{field}"
        );
    }
    assert_eq!(
        load(&vec![b' '; MAX_BYTES + 1][..]).unwrap_err(),
        "image too large"
    );
}

#[test]
fn binding_references_must_match_a_preceding_declaration() {
    use serde_json::json;
    let (image, _) = compiled("flag: bool = true; value: i64 = 40; print(value + 2);");
    let original = serde_json::to_value(image).unwrap();
    let flag = original
        .pointer("/entry/top_level/0/op/bind/declaration")
        .unwrap();
    let value = original
        .pointer("/entry/top_level/1/op/bind/declaration")
        .unwrap();
    for (field, replacement, expected) in [
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/id",
            json!(63),
            "unknown binding id",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/id",
            flag["id"].clone(),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/ty",
            json!("bool"),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/name",
            json!("other"),
            "binding reference name mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read",
            flag.clone(),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/1/op/bind/value/op",
            json!({"read": value}),
            "unknown binding id",
        ),
        (
            "/entry/top_level/0/op/bind/value/op",
            json!({"read": value}),
            "unknown binding id",
        ),
        (
            "/entry/top_level/1/op/bind/value/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/1/op/bind/declaration/id",
            flag["id"].clone(),
            "duplicate binding id",
        ),
        (
            "/entry/top_level/1/op/bind/declaration/id",
            json!(64),
            "binding id exceeds image format limit",
        ),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = replacement;
        let bytes = serde_json::to_vec(&damaged).unwrap();
        assert_eq!(load(bytes.as_slice()).unwrap_err(), expected, "{field}");
    }
}

#[test]
fn version_one_accepts_its_original_print_programs() {
    // Keep these bytes independent of the current writer.
    let legacy = br#"{
        "format_version":1,"semantics_version":1,"source_name":"sum.ceru","source_text":"print(4 + 2);",
        "string_heap_limit":31,"array_heap_limit":47,"call_depth_limit":3,
        "entry":{"top_level":[{"id":0,"file":1,"start":0,"end":13,"op":{"print_i64":
            {"id":1,"file":1,"start":6,"end":11,"op":{"add_i64":[
                {"id":2,"file":1,"start":6,"end":7,"op":{"i64":4}},
                {"id":3,"file":1,"start":10,"end":11,"op":{"i64":2}}
            ]}}
        }}]}
    }"#;
    let (program, _, limit) = load(&legacy[..]).unwrap();
    assert_eq!(program, compiled("print(4 + 2);").1);
    assert_eq!(
        ir_executor::run_with_call_limit(&program, limit).unwrap(),
        "6\n"
    );
    let (mut image, _) = compiled(BINDING_SUM);
    image.format_version = 1;
    let bytes = serde_json::to_vec(&image).unwrap();
    assert_eq!(
        load(bytes.as_slice()).unwrap_err(),
        "unsupported version 1 statement"
    );
}

#[test]
fn validate_assignment_against_the_declaration_and_format_version() {
    use serde_json::json;
    let (image, _) = compiled(REASSIGN);
    let original = serde_json::to_value(image).unwrap();
    for (field, replacement, reason) in [
        (
            "/entry/top_level/0/op/bind/mutable",
            json!(false),
            "assignment to immutable binding",
        ),
        (
            "/entry/top_level/1/op/assign/target/id",
            json!(63),
            "unknown binding id",
        ),
        (
            "/entry/top_level/1/op/assign/target/name",
            json!("other"),
            "binding reference name mismatch",
        ),
        (
            "/entry/top_level/1/op/assign/target/ty",
            json!("bool"),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/1/op/assign/value/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        ("/format_version", json!(2), "assignment requires format 3"),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = replacement;
        let bytes = serde_json::to_vec(&damaged).unwrap();
        assert_eq!(load(bytes.as_slice()).unwrap_err(), reason, "{field}");
    }
    let (mut older, expected) = compiled(BINDING_SUM);
    older.format_version = 2;
    let bytes = serde_json::to_vec(&older).unwrap();
    assert_eq!(load(bytes.as_slice()).unwrap().0, expected);
}

#[test]
fn failing_assignment_stops_at_the_rhs_and_keeps_prior_output() {
    let (image, original) =
        compiled("mut n: i64 = 9223372036854775807;\nprint(n);\nn = n + 1;\nprint(0);");
    let bytes = serde_json::to_vec(&image).unwrap();
    let (restored, sources, limit) = load(bytes.as_slice()).unwrap();
    let stop = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert_eq!(
        stop,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
    assert_eq!(stop.output(), "9223372036854775807\n");
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "integer-overflow");
    let (file, pos) = sources.resolve(failure.span).unwrap();
    assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 3, 5));
    assert_eq!(sources.slice(failure.span), Some("n + 1"));
}

#[test]
fn old_versions_and_loop_scopes() {
    let code = r#"fn sum(count:i64)->i64{
        mut i:i64=0;
        mut value:i64=0;
        while i<count { item:i64=i+1; value=value+item; i=i+1; }
        return value;
    }
    fn show(n:i64)->void{print(sum(n));return;}
    fn main()->void{show(0);show(10);}"#;
    let (image, original) = compiled(code);
    let bytes = serde_json::to_vec(&image).unwrap();
    let loaded = load_ir(&bytes[..]).unwrap();
    assert_eq!(loaded.program(), &original);
    assert_eq!(
        ir_executor::run_with_call_limit(loaded.program(), loaded.call_depth_limit()).unwrap(),
        "0\n55\n"
    );
    assert_eq!(
        save_ir(
            &original,
            loaded.sources().files().next().unwrap(),
            loaded.call_depth_limit()
        )
        .unwrap(),
        bytes
    );
    let mut edited = serde_json::to_value(image).unwrap();
    edited["format_version"] = 5.into();
    assert!(load_ir(&serde_json::to_vec(&edited).unwrap()[..]).is_err());
    edited["format_version"] = 6.into();
    let body = &mut edited["functions"][0]["body"];
    let local = body[2]["op"]["while"]["body"][0]["op"]["bind"]["declaration"].clone();
    assert!(!local.is_null());
    body[3]["op"]["return"]["op"]["read"] = local;
    assert_eq!(
        load_ir(&serde_json::to_vec(&edited).unwrap()[..]).unwrap_err(),
        "unknown binding id"
    );

    let (mut previous, p) =
        compiled("fn choose(v:bool)->i64{if v{return 1;}else{return 2;}}print(choose(true));");
    previous.format_version = 5;
    assert_eq!(
        load_ir(&serde_json::to_vec(&previous).unwrap()[..])
            .unwrap()
            .program(),
        &p
    );
}

#[test]
fn imported_numbers_are_checked_before_execution() {
    let (image, program) = compiled("print(1.25 + 0.25);");
    let (loaded, _, _) = reload_file("float", &image);
    assert_eq!(loaded, program);
    assert_eq!(
        ir_executor::run(&loaded).unwrap(),
        ir_executor::run(&program).unwrap()
    );
    let mut edited = serde_json::to_value(image).unwrap();
    for bad in ["NaN", "inf", "-1", "1e9999", ""] {
        edited["entry"]["top_level"][0]["op"]["print_f64"]["op"]["add_f64"][0]["op"]["f64"] =
            bad.into();
        assert_eq!(
            load_ir(&serde_json::to_vec(&edited).unwrap()[..]).unwrap_err(),
            "invalid f64 literal"
        );
    }
}
