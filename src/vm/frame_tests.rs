use std::num::NonZeroU32;

use super::{VmErrorKind, run, run_with_call_limit};
use crate::{bytecode::InstructionKind as Op, compile_to_bytecode};

#[test]
fn a_second_call_cannot_read_a_local_from_the_first_call() {
    let mut program = compile_to_bytecode(
        "fn choose(x: i64) -> i64 {
             if x > 0 {
                 saved: i64 = x;
                 return saved;
             }
             return x;
         }
         print(choose(19));
         print(choose(0));",
    )
    .unwrap();
    assert_eq!(run(&program).unwrap(), "19\n0\n");

    // 2 回目だけが通る return で、1 回目の分岐内で初期化した saved を読みます。
    let choose = &mut program.functions[0];
    let slot = choose.slots.iter().position(|s| s.name == "saved").unwrap();
    let pc = choose
        .instructions
        .iter()
        .rposition(|i| matches!(i.kind, Op::Load(_)))
        .unwrap();
    choose.instructions[pc].kind = Op::Load(slot);

    let error = run(&program).unwrap_err();
    assert_eq!(error.kind(), VmErrorKind::UninitializedSlot { slot });
    assert_eq!(error.function_id(), Some(0));
    assert_eq!(error.instruction_index(), pc);
    assert_eq!(error.output(), "19\n");
}

#[test]
fn each_call_can_initialize_the_same_slot_at_a_different_instruction() {
    let program = compile_to_bytecode(
        "fn first(x: i64) -> i64 { n: i64 = x; return n; }
         fn second(x: i64) -> i64 { print(x); n: i64 = x + 1; return n; }
         print(first(19));
         print(second(4));
         print(first(7));",
    )
    .unwrap();
    assert_eq!(run(&program).unwrap(), "19\n4\n5\n7\n");
}

#[test]
fn nested_calls_take_only_their_arguments_in_parameter_order() {
    let program = compile_to_bytecode(
        "fn seven() -> i64 { return 7; }
         fn sub(x: i64, y: i64) -> i64 { return x - y; }
         fn combine(a: i64, b: i64) -> i64 { return 100 - sub(a, sub(b, seven())); }
         print(400 - combine(30, 12));
         print(combine(5, 10));",
    )
    .unwrap();
    assert_eq!(run(&program).unwrap(), "325\n98\n");
}

#[test]
fn missing_arguments_stop_at_the_call_before_checking_depth() {
    let mut program = compile_to_bytecode(
        "fn sub(x: i64, y: i64) -> i64 { return x - y; }
         fn caller() -> i64 { print(17); return sub(9, 4); }
         print(caller());",
    )
    .unwrap();
    let limit = NonZeroU32::MIN;
    let depth = run_with_call_limit(&program, limit).unwrap_err();
    assert!(matches!(depth.kind(), VmErrorKind::CallDepth(_)));
    let id = depth.function_id().unwrap();
    let pc = depth.instruction_index();
    let code = &mut program.functions[id].instructions;
    assert!(matches!(
        code[pc].kind,
        Op::Call {
            argument_count: 2,
            ..
        }
    ));

    // 第 2 引数を積む命令を取り除くと、呼び出し命令が 1 つ前に移ります。
    assert!(matches!(code.remove(pc - 1).kind, Op::PushInteger(4, _)));
    let error = run_with_call_limit(&program, limit).unwrap_err();
    assert_eq!(error.kind(), VmErrorKind::StackUnderflow);
    assert_eq!(error.function_id(), Some(id));
    assert_eq!(error.instruction_index(), pc - 1);
    assert_eq!(error.output(), "17\n");
}

#[test]
fn only_empty_small_buffers_are_kept_for_reuse() {
    let mut spares = super::SpareFrames::default();
    let mut frame = spares.take();
    frame.initialize(8).unwrap();
    frame.slots[7] = Some(super::Value::Bool(true));
    frame.initializers[7] = Some(42);
    spares.recycle(frame);
    let mut next = spares.take();
    assert!(next.slots.capacity() >= 8);
    assert!(next.slots.is_empty() && next.initializers.is_empty() && next.stack.is_empty());
    next.initialize(128).unwrap();
    spares.recycle(next);
    assert_eq!(spares.take().slots.capacity(), 0);
}

fn buffers(stack: usize, slots: usize, initializers: usize) -> super::FrameBuffers {
    // 配列ごとに容量を指定し、確保時の余分な空きを取り除きます。
    super::FrameBuffers {
        stack: vec![super::Value::Bool(true); stack]
            .into_boxed_slice()
            .into_vec(),
        slots: vec![None; slots].into_boxed_slice().into_vec(),
        initializers: vec![None; initializers].into_boxed_slice().into_vec(),
    }
}

#[test]
fn spare_capacity_uses_the_largest_buffer_in_each_call() {
    let mut spares = super::SpareFrames::default();
    for (stack, slots, initializers) in [(65, 0, 0), (0, 65, 0), (0, 0, 65)] {
        spares.recycle(buffers(stack, slots, initializers));
        assert_eq!(spares.len, 0);
    }

    spares.recycle(buffers(64, 32, 8));
    spares.recycle(buffers(8, 64, 32));
    spares.recycle(buffers(32, 8, 64));
    assert_eq!(spares.len, 3);
    spares.recycle(buffers(1, 0, 0));
    assert_eq!(spares.len, 3);
    assert_eq!(spares.take().initializers.capacity(), 64);

    // 64 要素の組を取り出し、空いた分を 2 組で使います。
    spares.recycle(buffers(0, 32, 0));
    spares.recycle(buffers(0, 0, 32));
    spares.recycle(buffers(0, 1, 0));
    assert_eq!(spares.len, 4);
    assert_eq!(spares.take().initializers.capacity(), 32);
    assert_eq!(spares.take().slots.capacity(), 32);
    assert_eq!(spares.take().slots.capacity(), 64);
    assert_eq!(spares.take().stack.capacity(), 64);
    assert_eq!(spares.len, 0);
}

#[test]
fn small_calls_can_fill_all_spares_and_leave_no_values_behind() {
    let mut spares = super::SpareFrames::default();
    for n in 1..=super::MAX_SPARE_FRAMES + 1 {
        spares.recycle(buffers(n, 1, 1));
    }
    assert_eq!(spares.len, super::MAX_SPARE_FRAMES);
    for n in (1..=super::MAX_SPARE_FRAMES).rev() {
        let next = spares.take();
        assert!(next.stack.is_empty());
        assert_eq!(next.stack.capacity(), n);
    }
    assert_eq!(spares.take().stack.capacity(), 0);
}

#[test]
fn missing_slot_reports_the_first_argument_without_a_destination() {
    let mut program =
        compile_to_bytecode("fn id(x:i64)->i64 {return x;} print(3); print(id(9));").unwrap();
    program.functions[0].slots.clear();
    let error = run(&program).unwrap_err();
    assert_eq!(error.kind(), VmErrorKind::InvalidSlot { slot: 0 });
    assert_eq!(error.function_id(), Some(0));
    assert_eq!(error.instruction_index(), 0);
    assert_eq!(error.output(), "3\n");
}

fn failure_releasing_the_only_call_slot(program: &super::BytecodeProgram) -> super::VmError {
    let mut stdin = super::input::unconfigured();
    let mut files = super::files::unconfigured();
    let args = super::Arguments::unconfigured();
    let mut input = super::ExecutionInput::new(
        &mut stdin,
        &mut files,
        None,
        &args,
        Some(NonZeroU32::MIN),
        (),
    );
    let error =
        super::execute_program(program, &mut super::Capture::default(), &mut input).unwrap_err();
    assert!(input.enter(0, None).unwrap());
    error
}

#[test]
fn rejected_external_call_releases_the_call_depth() {
    let mut program =
        compile_to_bytecode(r#"extern "C" fn id(n:i64)->i64; print(1); print(id(2));"#).unwrap();
    let pc = program
        .instructions
        .iter()
        .position(|i| matches!(i.kind, Op::Call { .. }))
        .unwrap();
    program.instructions[pc].origin = super::InstructionOrigin::Synthetic;

    let error = failure_releasing_the_only_call_slot(&program);
    assert_eq!(
        error.kind(),
        VmErrorKind::Foreign(crate::runtime::ffi::Error::InvalidRegistration)
    );
    assert_eq!(error.instruction_index(), pc);
    assert_eq!(error.output(), "1\n");
}

#[test]
fn rejecting_the_middle_argument_releases_the_callee_depth() {
    let mut program = compile_to_bytecode(
        "fn sub(a: i64, b: i64, c: i64) -> i64 { return a - b - c; }
         print(17); print(100 - sub(8, 3, 1));",
    )
    .unwrap();
    assert_eq!(
        run_with_call_limit(&program, NonZeroU32::MIN).unwrap(),
        "17\n96\n"
    );

    program.functions[0].slots[1].ty = super::Type::Bool;
    let error = failure_releasing_the_only_call_slot(&program);
    assert_eq!(
        error.kind(),
        VmErrorKind::TypeMismatch {
            expected: super::Type::Bool,
            actual: super::Type::Integer(super::IntegerType::I64),
        }
    );
    assert_eq!(error.function_id(), Some(0));
    assert_eq!(error.instruction_index(), 0);
    assert_eq!(error.output(), "17\n");
}

#[test]
fn repeated_nested_array_returns_reuse_the_heap_after_printing() {
    let source = "fn make(n: i64) -> [i64] { return array_copy([n]); }
         fn relay(n: i64) -> [i64] { return make(n); }
         print(17); print(relay(42)); print(relay(7));";
    let mut program = compile_to_bytecode(source).unwrap();
    let two = NonZeroU32::new(2).unwrap();
    program.array_heap_limit = 8;
    assert_eq!(
        run_with_call_limit(&program, two).unwrap(),
        "17\n[42]\n[7]\n"
    );

    let depth = run_with_call_limit(&program, NonZeroU32::MIN).unwrap_err();
    let calls = depth.call_failure().unwrap();
    assert_eq!(calls.active().len(), 1);
    assert_eq!(
        program.functions[calls.active()[0].function.0].name,
        "relay"
    );
    let span = calls.attempted().origin.unwrap().span;
    assert_eq!(&source[span.start()..span.end()], "make(n)");
    assert_eq!(depth.output(), "17\n");

    program.array_heap_limit = 7;
    let heap = run_with_call_limit(&program, two).unwrap_err();
    assert_eq!(heap.kind(), VmErrorKind::AllocationLimitExceeded);
    let function = &program.functions[heap.function_id().unwrap()];
    let super::InstructionOrigin::Source { span, .. } =
        function.instructions[heap.instruction_index()].origin
    else {
        panic!("expected the allocation site");
    };
    assert_eq!(&source[span.start()..span.end()], "array_copy([n])");
    assert_eq!(heap.output(), "17\n");
}
