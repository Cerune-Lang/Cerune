use super::*;
use crate::{
    ExecutionError, bytecode,
    embedding::{HostValue, IrRoute, invoke_function},
    vm,
};
const ROUTES: [IrRoute; 7] = [
    IrRoute::Hir,
    IrRoute::Mir,
    IrRoute::Ssa,
    IrRoute::SsaConstFoldV1,
    IrRoute::SsaCopyElimV1,
    IrRoute::SsaSccpV1,
    IrRoute::SsaLicmV1,
];

fn pair(code: &str) -> (Vec<u8>, Vec<u8>, Program) {
    let mut sources = SourceMap::new();
    let id = sources.add("demo.ceru", code);
    let src = sources.get(id).unwrap();
    let ir = crate::compile_source_to_ir(src).unwrap();
    let limit = NonZeroU32::new(4).unwrap();
    (
        save_ir(&ir, src, limit).unwrap(),
        save_vm(&ir, src, limit).unwrap(),
        ir,
    )
}

fn check_saved_u8(code: &str, name: &str, expected: impl Fn(u8) -> Result<u8, &'static str>) {
    let (a, b, original) = pair(code);
    let ir = load_ir(&a[..]).unwrap();
    assert_eq!(ir.program(), &original);
    let machine = load_vm(&b[..]).unwrap();
    let mut functions = vec![machine.resolve_function(name).unwrap()];
    for mode in ROUTES {
        functions.push(ir.resolve_function(name, mode).unwrap());
    }
    for n in u8::MIN..=u8::MAX {
        let mut expected_stop = None;
        for function in &functions {
            let result = invoke_function(function, &[HostValue::U8(n)]);
            match expected(n) {
                Ok(value) => {
                    let returned = result.unwrap();
                    assert!(returned.output().is_empty());
                    assert_eq!(
                        returned.return_value(),
                        Some(&HostValue::U8(value)),
                        "{name}({n})"
                    );
                }
                Err(expression) => {
                    let error = result.unwrap_err();
                    let stop = error.runtime_failure().unwrap();
                    assert!(error.output().is_empty());
                    assert_eq!(stop.code.name(), "integer-overflow");
                    assert_eq!(
                        &code[stop.span.start()..stop.span.end()],
                        expression,
                        "{name}({n})"
                    );
                    assert_eq!(expected_stop.get_or_insert(stop), &stop);
                }
            }
        }
    }
}

#[test]
fn saved_channel_ignores_the_flag_and_low_bits_for_every_header() {
    check_saved_u8(
        include_str!("../../../../experiments/images/channel.ceru"),
        "channel",
        |header| Ok((header / 16) % 8),
    );
}

#[test]
fn saved_choose_matches_all_u8_inputs_including_the_two_overflows() {
    check_saved_u8(
        include_str!("../../../../experiments/lean/branch.ceru"),
        "choose",
        |n| {
            n.checked_add(if n < 127 { 1 } else { 2 })
                .ok_or("value + 2")
        },
    );
}

#[test]
fn saved_loops_match_every_input_and_stop_at_the_correct_addition() {
    check_saved_u8(
        include_str!("../../../../experiments/lean/loop.ceru"),
        "advance",
        |n| n.checked_add(4).ok_or("current + 1"),
    );
    check_saved_u8(
        include_str!("../../../../experiments/lean/nested_loop_control.ceru"),
        "advance",
        |n| n.checked_add(2).ok_or("current + 1"),
    );
    // Both run two increments. The for loop breaks with index 3, the while loop with 4.
    for (code, index) in [
        (
            include_str!("../../../../experiments/lean/for_control.ceru"),
            3,
        ),
        (
            include_str!("../../../../experiments/lean/loop_control.ceru"),
            4,
        ),
    ] {
        check_saved_u8(code, "advance", |n| {
            let current = n.checked_add(2).ok_or("current + 1")?;
            current.checked_add(index).ok_or("current + index")
        });
    }
    check_saved_u8(
        include_str!("../../../../experiments/lean/for_update_failure.ceru"),
        "advance",
        |n| Err(if n == 255 { "current + 1" } else { "index + 2" }),
    );
}

#[test]
fn load_and_call_the_same_f64_function_on_every_host_path() {
    let (a, b, _) = pair("fn add(lhs: f64, rhs: f64) -> f64 { return lhs + rhs; }");
    assert!(load_ir(&b[..]).is_err());
    assert!(load_vm(&a[..]).is_err());
    let ir = load_ir(&a[..]).unwrap();
    let bytecode = load_vm(&b[..]).unwrap();
    let mut paths = vec![bytecode.resolve_function("add").unwrap()];
    for mode in ROUTES {
        paths.push(ir.resolve_function("add", mode).unwrap());
    }
    for path in paths {
        for (x, y) in [
            (0.1, 0.2),
            (-0.0, -0.0),
            (1., -1.),
            (f64::from_bits(1), 0.0),
        ] {
            let r = invoke_function(&path, &[HostValue::F64(x), HostValue::F64(y)]).unwrap();
            let Some(HostValue::F64(sum)) = r.return_value() else {
                panic!("expected f64")
            };
            assert_eq!(sum.to_bits(), (x + y).to_bits());
        }
    }
}

#[test]
fn reload_branches_loops_and_both_kinds_of_call() {
    for (src, out) in [
        (
            "fn f(x:bool)->i64 {if x {return 5;}else{return 7;}}print(f(false));print(f(true));",
            "7\n5\n",
        ),
        (
            "fn display(a:i64)->void{print(a);} fn main()->void {mut n:i64=0;while n<3 {x:i64=n+1;display(x);n=x;}return;}",
            "1\n2\n3\n",
        ),
        ("mut n:i64=1; if false {n=5;}else{n=4;}print(n);", "4\n"),
        ("fn main()->void{}", ""),
        ("print(0.25 + 0.25);", "0.5\n"),
    ] {
        let (a, b, orig) = pair(src);
        let ir = load_ir(&a[..]).unwrap();
        let m = load_vm(&b[..]).unwrap();
        assert_eq!(ir.program(), &orig);
        assert_eq!(
            bytecode::format_program(m.program()),
            bytecode::format_program(&bytecode::lower(&orig).unwrap())
        );
        assert_eq!(
            ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
            out
        );
        assert_eq!(
            vm::run_with_call_limit(m.program(), m.call_depth_limit()).unwrap(),
            out
        );
    }
}

#[test]
fn the_two_images_stop_at_the_same_position_without_executing_source() {
    for code in [
        "fn add(n:i64)->i64{return n+1;} print(9);print(add(9223372036854775807));",
        "fn recurse(n:i64)->i64{return recurse(n);}print(9);print(recurse(1));",
    ] {
        let (a, b, _) = pair(code);
        let ir = load_ir(&a[..]).unwrap();
        let m = load_vm(&b[..]).unwrap();
        let err =
            ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap_err();
        let other = vm::run_with_call_limit(m.program(), m.call_depth_limit()).unwrap_err();
        assert_eq!(other.output(), "9\n");
        assert_eq!(err.output(), other.output());
        assert_eq!(err.call_failure(), other.call_failure());
        let failure = ExecutionError::from_vm_error(m.program(), other);
        assert_eq!(err.runtime_failure(), failure.runtime_failure());
        assert!(err.runtime_failure().is_some() || err.call_failure().is_some());
    }
    let (_, b, _) = pair("print(40 + 2);");
    let mut wire: serde_json::Value = serde_json::from_slice(&b).unwrap();
    wire["source_text"] = "print(10 + 1);".into();
    let m = load_vm(&serde_json::to_vec(&wire).unwrap()[..]).unwrap();
    assert_eq!(vm::run(m.program()).unwrap(), "42\n");
}

#[test]
fn reject_invalid_control_flow_origins_types_and_slots() {
    use serde_json::json;
    let (_, b, _) = pair("mut n:i64=1; if true {n=3;} print(n);");
    let wire: serde_json::Value = serde_json::from_slice(&b).unwrap();
    let base = "/entry/instructions";
    // i64, store, true, jump-if-false, i64, assign, load, print, halt.
    for (field, value) in [
        ("/vm_format_version", json!(MAX_VM_FORMAT + 1)),
        ("/semantics_version", json!(2)),
        ("/call_depth_limit", json!(0)),
        ("/entry/slots/0/mutable", json!(false)),
        ("/entry/instructions/0/origin/1/start", json!(900)),
        ("/entry/instructions/0/origin/1/file", json!(4)),
        ("/entry/instructions/0/origin/0", json!(64)),
        ("/entry/instructions/1/op/store", json!(87)),
        ("/entry/instructions/2/op", json!({"i64":1})),
        ("/entry/instructions/3/if_condition", json!(57)),
        ("/entry/instructions/3/op/jump_if_false", json!(99)),
        ("/entry/instructions/3/op/jump_if_false", json!(5)),
        ("/entry/instructions/3/op/jump_if_false", json!(7)),
        ("/entry/instructions/6/op/load", json!(2)),
        ("/entry/instructions/7/op/print", json!("bool")),
        ("/entry/instructions/8/op", json!({"return":false})),
    ] {
        let mut bad = wire.clone();
        *bad.pointer_mut(field).unwrap() = value;
        assert!(
            load_vm(&serde_json::to_vec(&bad).unwrap()[..]).is_err(),
            "{field}"
        );
    }
    let mut bad = wire.clone();
    // Reorder the conditional before the initialization. The false arm
    // then reaches the final load with the right stack but no initialized n.
    let instructions = bad.pointer_mut(base).unwrap().as_array_mut().unwrap();
    instructions[..4].rotate_left(2);
    assert!(load_vm(&serde_json::to_vec(&bad).unwrap()[..]).is_err());
    let (_, b, _) = pair("fn next(n:i64)->i64{return n+1;}print(next(3));");
    let wire: serde_json::Value = serde_json::from_slice(&b).unwrap();
    for (field, value) in [
        ("/functions/0/parameter_count", json!(2)),
        ("/functions/0/result", json!("bool")),
        ("/entry/instructions/1/op/call/function", json!(92)),
        ("/entry/instructions/1/op/call/arguments", json!(0)),
        ("/functions/0/body/instructions/2/op/add", json!("bool")),
        ("/functions/0/body/instructions/3/op/return", json!(false)),
    ] {
        let mut bad = wire.clone();
        *bad.pointer_mut(field).unwrap() = value;
        assert!(
            load_vm(&serde_json::to_vec(&bad).unwrap()[..]).is_err(),
            "{field}"
        );
    }
}

#[test]
fn host_entry_counts_as_the_first_frame_after_loading() {
    let src = "fn a(x:f64)->f64 { print(1); return b(x); }
               fn b(x:f64)->f64 { print(2); return c(x); }
               fn c(x:f64)->f64 { print(3); return d(x); }
               fn d(x:f64)->f64 { print(4); return end(x); }
               fn end(x:f64)->f64 { print(5); return x; }";
    let (wire_ir, wire_vm, _) = pair(src);
    let ir = load_ir(wire_ir.as_slice()).unwrap();
    let vm = load_vm(wire_vm.as_slice()).unwrap();
    let mut functions = vec![(
        vm.resolve_function("a").unwrap(),
        vm.resolve_function("b").unwrap(),
    )];
    for mode in ROUTES {
        functions.push((
            ir.resolve_function("a", mode).unwrap(),
            ir.resolve_function("b", mode).unwrap(),
        ));
    }
    let mut expected = None;
    let args = &[HostValue::F64(2.5)];
    for (a, b) in functions {
        assert_eq!(a.call_depth_limit(), Some(ir.call_depth_limit()));
        for _ in 0..2 {
            let err = invoke_function(&a, args).unwrap_err();
            assert_eq!(err.output(), "1\n2\n3\n4\n");
            let failure = err.call_failure().unwrap();
            assert_eq!(failure.limit().get(), 4);
            assert_eq!(failure.active().len(), 4);
            assert!(failure.active()[0].origin.is_none());
            let span = failure.attempted().origin.unwrap().span;
            assert_eq!(&src[span.start()..span.end()], "end(x)");
            assert_eq!(expected.get_or_insert_with(|| failure.clone()), failure);
            let ok = invoke_function(&b, args).unwrap();
            assert_eq!(ok.output(), "2\n3\n4\n5\n");
            assert_eq!(ok.return_value(), Some(&HostValue::F64(2.5)));
        }
    }
}

#[test]
fn loaded_hosts_check_types_before_entering_and_observe_the_same_stop() {
    use crate::embedding::{FunctionInvocationError, HostType};
    use crate::types::IntegerType;
    let src = "fn next(enabled:bool,n:i64)->i64 { print(enabled); if enabled { return n + 1; } else { return n; } }
               fn below(n:i64)->bool { return n < 2; } print(9);";
    let (a, b, _) = pair(src);
    let ir = load_ir(&a[..]).unwrap();
    let bytecode = load_vm(&b[..]).unwrap();
    let resolve = |name: &str| {
        let mut paths = vec![bytecode.resolve_function(name).unwrap()];
        for mode in ROUTES {
            paths.push(ir.resolve_function(name, mode).unwrap());
        }
        paths
    };
    let i64_ty = HostType::Integer(IntegerType::I64);
    let mut stop = None;
    for f in resolve("next") {
        assert_eq!(f.parameter_types(), &[HostType::Bool, i64_ty]);
        assert_eq!(f.return_type(), Some(i64_ty));
        let call = |enabled, n| invoke_function(&f, &[HostValue::Bool(enabled), n]);
        let bad = call(false, HostValue::U64(1)).unwrap_err();
        assert_eq!(
            bad,
            FunctionInvocationError::InvalidArgumentType {
                index: 1,
                expected: i64_ty,
                actual: HostType::Integer(IntegerType::U64)
            }
        );
        assert_eq!(bad.output(), "");
        assert!(bad.call_failure().is_none() && bad.runtime_failure().is_none());
        let max = HostValue::I64(i64::MAX);
        let over = call(true, max).unwrap_err();
        assert_eq!(over.output(), "true\n");
        let failure = over.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), "integer-overflow");
        assert_eq!(failure.span.start(), src.find("n + 1").unwrap());
        assert_eq!(stop.get_or_insert(failure), &failure);
        let next = call(false, max).unwrap();
        assert_eq!(next.return_value(), Some(&max));
        assert_eq!(next.output(), "false\n");
    }
    for f in resolve("below") {
        for n in [i64::MIN, 1, 2, i64::MAX] {
            let result = invoke_function(&f, &[HostValue::I64(n)]).unwrap();
            assert_eq!(result.return_value(), Some(&HostValue::Bool(n < 2)));
            assert!(result.output().is_empty());
        }
    }
}

#[test]
fn reload_every_integer_width_and_check_each_endpoint_and_overflow() {
    use crate::embedding::HostType;
    for ty in IntegerType::ALL {
        let t = ty.name();
        let (low, high) = (ty.minimum(), ty.maximum());
        let program = format!(
            "fn step(x:{t}) -> {t} {{ print(x < {high}{t}); return x + 1{t}; }}
             print({low}{t}); print({high}{t}); print(step(0{t}));"
        );
        let (a, b, orig) = pair(&program);
        let ir = load_ir(&a[..]).unwrap();
        let vm = load_vm(&b[..]).unwrap();
        assert_eq!(ir.program(), &orig);
        let expected = format!("{low}\n{high}\ntrue\n1\n");
        assert_eq!(
            ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap(),
            expected
        );
        assert_eq!(
            crate::vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap(),
            expected
        );
        let max = match ty {
            IntegerType::I8 => HostValue::I8(i8::MAX),
            IntegerType::I16 => HostValue::I16(i16::MAX),
            IntegerType::I32 => HostValue::I32(i32::MAX),
            IntegerType::I64 => HostValue::I64(i64::MAX),
            IntegerType::U8 => HostValue::U8(u8::MAX),
            IntegerType::U16 => HostValue::U16(u16::MAX),
            IntegerType::U32 => HostValue::U32(u32::MAX),
            IntegerType::U64 => HostValue::U64(u64::MAX),
        };
        let mut same = None;
        for f in std::iter::once(vm.resolve_function("step").unwrap())
            .chain(ROUTES.map(|route| ir.resolve_function("step", route).unwrap()))
        {
            assert_eq!(f.parameter_types(), &[HostType::Integer(ty)]);
            assert_eq!(f.return_type(), Some(HostType::Integer(ty)));
            let stop = invoke_function(&f, &[max]).unwrap_err();
            assert_eq!(stop.output(), "false\n");
            let reason = stop.runtime_failure().unwrap();
            assert_eq!(reason.code.name(), "integer-overflow");
            assert_eq!(reason.span.start(), program.find("x + 1").unwrap());
            assert_eq!(same.get_or_insert(reason), &reason);
        }
    }
}

#[test]
fn f32_image_rounds_at_f32_and_preserves_negative_zero() {
    let (a, b, _) = pair("fn add(x:f32,y:f32)->f32{return x+y;}print(-0.5f32 < 0.25f32);");
    let ir = load_ir(&a[..]).unwrap();
    let vm = load_vm(&b[..]).unwrap();
    for f in std::iter::once(vm.resolve_function("add").unwrap())
        .chain(ROUTES.map(|route| ir.resolve_function("add", route).unwrap()))
    {
        for (x, y) in [
            (16777216.0f32, 1.0f32),
            (-0.0, -0.0),
            (f32::from_bits(1), 0.0),
        ] {
            let result = invoke_function(&f, &[HostValue::F32(x), HostValue::F32(y)]).unwrap();
            let Some(HostValue::F32(z)) = result.return_value() else {
                panic!("missing f32")
            };
            assert_eq!(z.to_bits(), (x + y).to_bits());
        }
    }
}

#[test]
fn old_images_keep_their_versions_and_new_operations_cannot_claim_them() {
    use serde_json::{Value, json};
    let (a, b, _) = pair("print(1.0 + 2.0);");
    assert_eq!(
        serde_json::from_slice::<Value>(&a).unwrap()["format_version"],
        6
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&b).unwrap()["vm_format_version"],
        1
    );

    let (a, b, _) = pair("print(255u8);print(1.25f32);");
    let reject = |bytes: &[u8], vm: bool, patches: &[(&str, Value)]| {
        let original = serde_json::from_slice::<Value>(bytes).unwrap();
        for (field, patch) in patches {
            let mut invalid = original.clone();
            *invalid
                .pointer_mut(field)
                .unwrap_or_else(|| panic!("missing field {field}")) = patch.clone();
            let bytes = serde_json::to_vec(&invalid).unwrap();
            let bad = if vm {
                load_vm(bytes.as_slice()).is_err()
            } else {
                load_ir(bytes.as_slice()).is_err()
            };
            assert!(bad, "accepted change at {field}");
        }
    };
    reject(
        &a,
        false,
        &[
            ("/format_version", json!(6)),
            (
                "/entry/top_level/0/op/print_number/value/op/integer/value",
                json!(-1),
            ),
            (
                "/entry/top_level/0/op/print_number/value/op/integer/value",
                json!(256),
            ),
            ("/entry/top_level/0/op/print_number/ty", json!("u16")),
            (
                "/entry/top_level/1/op/print_number/value/op/f32",
                json!("1e39"),
            ),
        ],
    );
    reject(
        &b,
        true,
        &[
            ("/vm_format_version", json!(1)),
            ("/entry/instructions/0/op/integer/value", json!(256)),
            ("/entry/instructions/0/op/integer/ty", json!("f32")),
            ("/entry/instructions/1/op/print", json!("u16")),
            (
                "/entry/instructions/2/op/f32_bits",
                json!(f32::NAN.to_bits()),
            ),
        ],
    );
    let (a, b, _) = pair("fn f(x:u32)->bool{return true;}print(false);");
    reject(&a, false, &[("/format_version", json!(6))]);
    reject(&b, true, &[("/vm_format_version", json!(1))]);
}
