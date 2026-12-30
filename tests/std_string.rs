//! Cross-route verification for `std:string` (`byte_at`, `byte_at_i64`, `try_byte_at`, `to_bytes`)
//! across HIR, MIR, SSA, Bytecode VM, Native x86-64 (Windows/Linux LIR + Object), C, LLVM, QBE, and WAT.

use cerune_lang::{
    bytecode, codegen, ir, ir_executor, mir, mir_executor, modules, ssa_executor, vm,
};

#[path = "support/utf8_cases.rs"]
mod utf8_cases;

#[test]
fn nested_utf8_slices_keep_relative_offsets_and_own_their_text() {
    for (source, expected) in [utf8_cases::FIXED, utf8_cases::DYNAMIC] {
        let program = compile_hir(source);
        for (route, output) in run_four_executors(&program).into_iter().enumerate() {
            assert_eq!(output.unwrap(), expected, "route {route}");
        }
    }
}

#[test]
fn range_operations_match_utf8_substrings_with_no_extra_heap() {
    use std::fmt::Write;

    let source = r#"import "std:string" as s;
text: string = "A海\0🚀海";
for (mut a: i64 = -1; a <= byte_len(text) + 1; a = a + 1) {
    for (mut b: i64 = -1; b <= byte_len(text) + 1; b = b + 1) {
        print(s::valid_range(text, a, b));
        print(s::range_equals(text, a, b, ""));
        print(s::range_equals(text, a, b, "海"));
        print(s::find_in(text, a, b, "海"));
        print(s::find_in(text, a, b, ""));
    }
}"#;
    let text = "A海\0🚀海";
    let offsets = -1..=text.len() as i64 + 1;
    let mut expected = String::new();
    for a in offsets.clone() {
        for b in offsets.clone() {
            let range = text.get(a as usize..b as usize);
            writeln!(expected, "{}", range.is_some()).unwrap();
            writeln!(expected, "{}", range == Some("")).unwrap();
            writeln!(expected, "{}", range == Some("海")).unwrap();
            for needle in ["海", ""] {
                match range.and_then(|s| s.find(needle)) {
                    Some(i) => writeln!(expected, "Some{{value: {}}}", a as usize + i).unwrap(),
                    None => expected.push_str("None{}\n"),
                }
            }
        }
    }
    for (src, out) in [utf8_cases::RANGE, (source, expected.as_str())] {
        let mut program = compile_hir(src);
        program.string_heap_limit = 0;
        program.array_heap_limit = 0;
        for (route, run) in run_four_executors(&program).into_iter().enumerate() {
            assert_eq!(run.unwrap(), out, "route {route}");
        }
    }
}

#[test]
fn join_keeps_each_utf8_byte_and_charges_only_the_selected_range() {
    let (source, expected) = utf8_cases::JOIN;
    let mut program = compile_hir(source);
    for (strings, arrays, success) in [(21, 216, true), (20, 216, false), (21, 215, false)] {
        program.string_heap_limit = strings;
        program.array_heap_limit = arrays;
        for (route, result) in run_four_executors(&program).into_iter().enumerate() {
            if success {
                assert_eq!(result.unwrap(), expected, "route {route}");
            } else {
                assert!(result.is_err(), "route {route} with {strings}/{arrays}");
            }
        }
    }
}

#[test]
fn string_edits_reuse_unchanged_input_and_report_empty_needles() {
    let mut program = compile_hir(
        r#"import "std:string::edit" as edit;
print(edit::contains("", ""));
print(edit::contains("", "a"));
print(edit::contains("e\u{301}", "é"));
print(edit::trim_ascii("") == "");
print(edit::trim_ascii("\t\n\u{b}\u{c}\r ") == "");
print(edit::trim_ascii("　A\u{a0}") == "　A\u{a0}");
print(edit::replace_all("", "", ""));
print(edit::replace_all("", "a", "b"));
print(edit::replace_all("abc", "ab", "ab"));
print(edit::replace_all("海", "水", "a"));
print(edit::replace_all("海海", "海", ""));"#,
    );
    program.string_heap_limit = 0;
    program.array_heap_limit = 0;
    let expected = concat!(
        "true\nfalse\nfalse\ntrue\ntrue\ntrue\n",
        "Err{error: EmptyNeedle{}}\n",
        "Ok{value: \"\"}\nOk{value: \"abc\"}\nOk{value: \"海\"}\nOk{value: \"\"}\n",
    );
    for (route, run) in run_four_executors(&program).into_iter().enumerate() {
        assert_eq!(run.unwrap(), expected, "route {route}");
    }
}

#[test]
fn string_edits_preserve_utf8_and_identify_each_allocation_on_failure() {
    let (source, expected) = utf8_cases::EDIT;
    let module = modules::from_source(source).unwrap();
    let mut program = module.to_ir().unwrap();
    program.string_heap_limit = 14;
    program.array_heap_limit = 112;
    for (route, run) in run_four_executors(&program).into_iter().enumerate() {
        assert_eq!(run.unwrap(), expected, "route {route}");
    }

    for (strings, arrays, site) in [
        (13, 112, "__cerune_string_from_utf8_bytes(bytes)"),
        (14, 111, "array_repeat::<u8>(0u8, size)"),
    ] {
        program.string_heap_limit = strings;
        program.array_heap_limit = arrays;
        let stop = ir_executor::run(&program).unwrap_err();
        let failure = stop.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), "allocation-limit-exceeded");
        assert_eq!(module.sources.slice(failure.span), Some(site));
        assert_eq!(stop.output(), "before\n");

        let mir = mir::lower(&program).unwrap();
        let ssa = mir::ssa::construct(&mir).unwrap();
        let mir_stop = mir_executor::run(&mir).unwrap_err();
        let ssa_stop = ssa_executor::run(&ssa).unwrap_err();
        let vm_stop = cerune_lang::run_bytecode(&bytecode::lower(&program).unwrap()).unwrap_err();
        for (reason, prior) in [
            (mir_stop.runtime_failure(), mir_stop.output()),
            (ssa_stop.runtime_failure(), ssa_stop.output()),
            (vm_stop.runtime_failure(), vm_stop.vm_error().output()),
        ] {
            assert_eq!(reason, Some(failure));
            assert_eq!(prior, stop.output());
        }
    }
}

#[test]
fn validating_either_parameter_form_needs_one_source_call() {
    let p = compile_hir(
        r#"
import "std:string" as s;
data: [u8] = array_copy([255u8, 65u8, 226u8, 130u8, 172u8]);
print(s::validate_utf8_offset(data));
print(s::validate_utf8_slice(borrow data[1..5]));
print(s::validate_utf8_slice(borrow data[1..4]));
"#,
    );
    let m = mir::lower(&p).unwrap();
    let ssa = mir::ssa::construct(&m).unwrap();
    let bc = bytecode::lower(&p).unwrap();
    let limit = std::num::NonZeroU32::MIN;
    let expected = "0\n-1\n1\n";
    assert_eq!(
        ir_executor::run_with_call_limit(&p, limit).unwrap(),
        expected
    );
    assert_eq!(
        mir_executor::run_with_call_limit(&m, limit).unwrap(),
        expected
    );
    assert_eq!(
        ssa_executor::run_with_call_limit(&ssa, limit).unwrap(),
        expected
    );
    assert_eq!(vm::run_with_call_limit(&bc, limit).unwrap(), expected);
}

fn compile_hir(source: &str) -> ir::Program {
    modules::from_source(source)
        .unwrap_or_else(|d| panic!("compile failed: {d:?}"))
        .to_ir()
        .unwrap_or_else(|d| panic!("hir failed: {d:?}"))
}

fn run_four_executors(program: &ir::Program) -> [Result<String, String>; 4] {
    let r_ir = ir_executor::run(program).map_err(|e| format!("{e:?}"));

    let m = mir::lower(program).expect("mir lower");
    let r_mir = mir_executor::run(&m).map_err(|e| format!("{e:?}"));

    let s = mir::ssa::construct(&m).expect("ssa construct");
    let r_ssa = ssa_executor::run(&s).map_err(|e| format!("{e:?}"));

    let bc = bytecode::lower(program).expect("bytecode lower");
    let r_vm = vm::run(&bc).map_err(|e| format!("{e:?}"));

    [r_ir, r_mir, r_ssa, r_vm]
}

#[test]
fn std_string_byte_access_and_to_bytes_match_across_all_routes() {
    let source = r#"
import "std:string" as s;

// 1. ASCII, Japanese (3-byte UTF-8), emoji (4-byte UTF-8), combining char, embedded NUL
ascii: string = "AZ";
jp: string = "日";
emoji: string = "🚀";
comb: string = "e\u{301}";
nul: string = "A\0B";
dyn_str: string = concat("日", "A");

// u8 byte_at
print(s::byte_at(ascii, 0));
print(s::byte_at(ascii, 1));
print(s::byte_at(jp, 0));
print(s::byte_at(jp, 1));
print(s::byte_at(jp, 2));
print(s::byte_at(emoji, 0));
print(s::byte_at(emoji, 3));
print(s::byte_at(comb, 0));
print(s::byte_at(comb, 1));
print(s::byte_at(comb, 2));
print(s::byte_at(nul, 1));

// i64 byte_at_i64 (direct arithmetic without cast)
print(s::byte_at_i64(dyn_str, 0) + s::byte_at_i64(dyn_str, 3));

// try_byte_at (safe enum result on both valid and out-of-bounds indices)
print(s::try_byte_at(ascii, 0));
print(s::try_byte_at(ascii, -1));
print(s::try_byte_at(ascii, 2));

// to_bytes (empty and non-empty UTF-8)
empty_b: [u8] = s::to_bytes("");
print(array_len(empty_b));
jp_b: [u8] = s::to_bytes(jp);
print(array_len(jp_b));
print(jp_b[0]);
print(jp_b[1]);
print(jp_b[2]);
"#;

    let expected = concat!(
        "65\n",  // 'A'
        "90\n",  // 'Z'
        "230\n", // '日' byte 0 (0xE6)
        "151\n", // '日' byte 1 (0x97)
        "165\n", // '日' byte 2 (0xA5)
        "240\n", // '🚀' byte 0 (0xF0)
        "128\n", // '🚀' byte 3 (0x80)
        "101\n", // 'e'
        "204\n", // U+0301 byte 0 (0xCC)
        "129\n", // U+0301 byte 1 (0x81)
        "0\n",   // NUL
        "295\n", // 230 + 65
        "Byte{value: 65}\n",
        "OutOfBounds{}\n",
        "OutOfBounds{}\n",
        "0\n",
        "3\n",
        "230\n",
        "151\n",
        "165\n",
    );

    let program = compile_hir(source);
    let outputs = run_four_executors(&program);
    for (route_idx, res) in outputs.iter().enumerate() {
        let out = res
            .as_ref()
            .unwrap_or_else(|e| panic!("route {route_idx} failed: {e}"));
        assert_eq!(out, expected, "route {route_idx} mismatch");
    }

    // Verify all codegen backends lower and emit cleanly without error
    let m = mir::lower(&program).expect("mir lower");
    let c_out = codegen::c::emit_c(&program).expect("C emit");
    assert!(c_out.contains("cerune_string_byte_at"));

    for target in [
        codegen::llvm::Target::X86_64PcWindowsMsvc,
        codegen::llvm::Target::X86_64UnknownLinuxGnu,
    ] {
        let ll = codegen::llvm::emit_llvm_with_target(&program, Some(target)).expect("LLVM emit");
        assert!(!ll.is_empty());
    }

    for target in [
        codegen::qbe::Target::X86_64PcWindowsMsvc,
        codegen::qbe::Target::X86_64UnknownLinuxGnu,
    ] {
        let qbe = codegen::qbe::emit_qbe_with_target(&program, Some(target)).expect("QBE emit");
        assert!(!qbe.is_empty());
    }

    let wat = codegen::wat::emit_wat(&program).expect("WAT emit");
    assert!(!wat.is_empty());

    for target in [
        codegen::x86_64::Target::X86_64PcWindowsMsvc,
        codegen::x86_64::Target::X86_64UnknownLinuxGnu,
    ] {
        let lir = codegen::x86_64::lower_mir(&m, target).expect("x86_64 LIR lower");
        let asm = codegen::x86_64::emit_asm_from_lir(&lir, true).expect("x86_64 ASM emit");
        assert!(!asm.is_empty());
        let obj = codegen::x86_64::emit_object_from_lir(&lir, true).expect("x86_64 OBJ emit");
        assert!(!obj.is_empty());
    }
}

#[test]
fn std_string_byte_at_out_of_bounds_traps_on_all_four_executors() {
    for src in [
        r#"import "std:string" as s; print(s::byte_at("A", -1));"#,
        r#"import "std:string" as s; print(s::byte_at("A", 1));"#,
        r#"import "std:string" as s; print(s::byte_at_i64("A", -1));"#,
        r#"import "std:string" as s; print(s::byte_at_i64("A", 1));"#,
    ] {
        let program = compile_hir(src);
        let outputs = run_four_executors(&program);
        for (route_idx, res) in outputs.iter().enumerate() {
            assert!(
                res.is_err(),
                "expected out-of-bounds trap on route {route_idx} for `{src}`, got {res:?}"
            );
        }
    }
}

#[test]
fn ascii_prefix_preserves_the_first_invalid_byte_and_split_characters() {
    let program = compile_hir(
        r#"
import "std:string" as s;
for (mut i: i64 = 0; i <= 17; i = i + 1) {
    mut bytes: [u8] = array_repeat::<u8>(0u8, 20);
    print(s::validate_utf8_offset(array_copy_range(bytes,0,i)));
    bytes[i] = 230u8;
    bytes[i+1] = 151u8;
    bytes[i+2] = 165u8;
    print(s::validate_utf8_offset(bytes));
    print(s::try_from_utf8(array_copy_range(bytes,0,i+2)));
    bytes[i+2] = 65u8;
    print(s::validate_utf8_offset(bytes));
}
"#,
    );
    let expected = (0..=17)
        .map(|i| format!("-1\n-1\nInvalid{{offset: {i}}}\n{i}\n"))
        .collect::<String>();
    for result in run_four_executors(&program) {
        assert_eq!(result.unwrap(), expected);
    }
}

#[test]
fn std_string_from_utf8_and_try_from_utf8_match_across_all_routes() {
    let source = r#"
import "std:string" as s;

// Round-trip valid UTF-8: empty, ASCII, 2-byte, 3-byte Japanese, 4-byte emoji, combining, NUL
samples: [string; 7] = ["", "Hello", "é", "日本語", "🚀", "e\u{301}", "A\0B"];
for (mut i: i64 = 0; i < 7; i = i + 1) {
    orig: string = samples[i];
    raw: [u8] = s::to_bytes(orig);
    restored: string = s::from_utf8(raw);
    print(restored == orig);
    match s::try_from_utf8(raw) {
        s::FromUtf8::Ok { text: t } => { print(t == orig); },
        s::FromUtf8::Invalid { offset: o } => { print(o); },
    }
}

// Strict RFC 3629 rejection via try_from_utf8
// 1. Overlong 2-byte (0xC0 0xAF)
overlong2: [u8] = array_copy([192u8, 175u8]);
print(s::try_from_utf8(overlong2));

// 2. Overlong 3-byte (0xE0 0x80 0xAF)
overlong3: [u8] = array_copy([224u8, 128u8, 175u8]);
print(s::try_from_utf8(overlong3));

// 3. UTF-16 surrogate U+D800 (0xED 0xA0 0x80)
surrogate: [u8] = array_copy([237u8, 160u8, 128u8]);
print(s::try_from_utf8(surrogate));

// 4. Out-of-range > U+10FFFF (0xF4 0x90 0x80 0x80)
too_high: [u8] = array_copy([244u8, 144u8, 128u8, 128u8]);
print(s::try_from_utf8(too_high));

// 5. Truncated 3-byte Japanese after 1-byte 'A' -> Invalid { offset: 1 }
truncated: [u8] = array_copy([65u8, 230u8, 151u8]);
print(s::try_from_utf8(truncated));

// 6. Stray continuation byte (0x80)
stray: [u8] = array_copy([128u8]);
print(s::try_from_utf8(stray));
"#;

    let expected = format!(
        "{}{}",
        "true\ntrue\n".repeat(7),
        concat!(
            "Invalid{offset: 0}\n",
            "Invalid{offset: 0}\n",
            "Invalid{offset: 0}\n",
            "Invalid{offset: 0}\n",
            "Invalid{offset: 1}\n",
            "Invalid{offset: 0}\n",
        )
    );

    let program = compile_hir(source);
    let outputs = run_four_executors(&program);
    for (route_idx, res) in outputs.iter().enumerate() {
        let out = res
            .as_ref()
            .unwrap_or_else(|e| panic!("route {route_idx} failed: {e}"));
        assert_eq!(out, &expected, "route {route_idx} mismatch");
    }

    // Verify ALL codegen backends (C, LLVM, QBE, WAT, Native x86-64 Windows/Linux)
    let m = mir::lower(&program).expect("mir lower");
    let c_out = codegen::c::emit_c(&program).expect("C emit");
    assert!(c_out.contains("cerune_string_from_utf8_bytes"));

    for target in [
        codegen::llvm::Target::X86_64PcWindowsMsvc,
        codegen::llvm::Target::X86_64UnknownLinuxGnu,
    ] {
        let ll = codegen::llvm::emit_llvm_with_target(&program, Some(target)).expect("LLVM emit");
        assert!(ll.contains("@cerune.string.from.utf8.bytes"));
    }

    for target in [
        codegen::qbe::Target::X86_64PcWindowsMsvc,
        codegen::qbe::Target::X86_64UnknownLinuxGnu,
    ] {
        let qbe = codegen::qbe::emit_qbe_with_target(&program, Some(target)).expect("QBE emit");
        assert!(qbe.contains("$cerune_string_from_utf8_bytes"));
    }

    let wat = codegen::wat::emit_wat(&program).expect("WAT emit");
    assert!(wat.contains("cerune_string_from_utf8_bytes"));

    for target in [
        codegen::x86_64::Target::X86_64PcWindowsMsvc,
        codegen::x86_64::Target::X86_64UnknownLinuxGnu,
    ] {
        let lir = codegen::x86_64::lower_mir(&m, target).expect("x86_64 LIR lower");
        let asm = codegen::x86_64::emit_asm_from_lir(&lir, true).expect("x86_64 ASM emit");
        assert!(asm.contains("cerune_string_from_utf8_bytes"));
        let obj = codegen::x86_64::emit_object_from_lir(&lir, true).expect("x86_64 OBJ emit");
        assert!(!obj.is_empty());
    }
}

#[test]
fn std_string_from_utf8_traps_on_invalid_utf8_on_all_four_executors() {
    for src in [
        r#"import "std:string" as s; print(s::from_utf8(array_copy([192u8, 175u8])));"#,
        r#"import "std:string" as s; print(s::from_utf8(array_copy([237u8, 160u8, 128u8])));"#,
        r#"import "std:string" as s; print(s::from_utf8(array_copy([244u8, 144u8, 128u8, 128u8])));"#,
        r#"import "std:string" as s; print(s::from_utf8(array_copy([65u8, 230u8, 151u8])));"#,
    ] {
        let program = compile_hir(src);
        let outputs = run_four_executors(&program);
        for (route_idx, res) in outputs.iter().enumerate() {
            assert!(
                res.is_err(),
                "expected invalid UTF-8 trap on route {route_idx} for `{src}`, got {res:?}"
            );
        }
    }
}

#[test]
fn else_if_syntax_works_across_all_four_executors() {
    let source = r#"
fn classify(x: i64) -> i64 {
    if x < 0 {
        return -1;
    } else if x == 0 {
        return 0;
    } else {
        return 1;
    }
}
print(classify(-5));
print(classify(0));
print(classify(7));
"#;
    let program = compile_hir(source);
    let outputs = run_four_executors(&program);
    for (route_idx, res) in outputs.iter().enumerate() {
        assert_eq!(res.as_deref(), Ok("-1\n0\n1\n"), "route {route_idx}");
    }
}

#[test]
fn string_index_reports_the_subscript_and_preserves_output_on_all_executors() {
    for (text, index) in [
        ("", "0"),
        ("桜", "3"),
        ("X", "-1"),
        ("X", "9223372036854775807"),
    ] {
        let src = format!(
            r#"fn text() -> string {{ print("text"); return "{text}"; }}
            fn offset() -> i64 {{ print("offset"); return {index}; }}
            print(text()[offset()]); print("after");"#
        );
        let program = compile_hir(&src);
        let direct = ir_executor::run(&program).unwrap_err();
        let failure = direct.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), "integer-conversion-out-of-range");
        assert_eq!(
            &src[failure.span.start()..failure.span.end()],
            "text()[offset()]"
        );
        assert_eq!(direct.output(), "text\noffset\n");
        let mir = mir::lower(&program).unwrap();
        let mir_error = mir_executor::run(&mir).unwrap_err();
        let ssa_error = ssa_executor::run(&mir::ssa::construct(&mir).unwrap()).unwrap_err();
        let vm_error = cerune_lang::run_bytecode(&bytecode::lower(&program).unwrap()).unwrap_err();
        for (origin, output) in [
            (mir_error.runtime_failure(), mir_error.output()),
            (ssa_error.runtime_failure(), ssa_error.output()),
            (vm_error.runtime_failure(), vm_error.vm_error().output()),
        ] {
            assert_eq!(origin, Some(failure));
            assert_eq!(output, direct.output());
        }
    }
}

#[test]
fn string_index_has_a_byte_result_and_keeps_string_contents_immutable() {
    let source = r#"const LAST: u8 = "桜"[2];
        mut text: string = "e\u{301}";
        copy: string = text;
        text = "é";
        labels: [string; 2] = [text, copy];
        print(LAST); print(labels[0][1]); print(labels[1][1]);
        print(false && ""[0] == 0u8);"#;
    let program = compile_hir(source);
    assert!(ir::text::emit(&program).contains("i64->u8[string-index]"));
    for out in run_four_executors(&program) {
        assert_eq!(out.unwrap(), "156\n169\n204\nfalse\n");
    }
    for (source, expected) in [
        (r#"print("abc"[0u64]);"#, "string index must be i64"),
        (
            r#"mut text: string = "abc"; text[0] = 65u8;"#,
            "cannot index assignment target of type string",
        ),
    ] {
        let error = cerune_lang::compile_to_ir(source).unwrap_err();
        assert!(error.message().contains(expected), "{error:?}");
    }
}
