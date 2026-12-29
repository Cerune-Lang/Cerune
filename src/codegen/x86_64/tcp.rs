//! Native calls into the same TCP ABI as C, LLVM and QBE.
use super::{
    failure::Reporter,
    host_call::*,
    ir::{Instruction, Module},
    machine::{EntryKind, Linkage, Opcode, Operand, Section, r8, r32, r64},
    program::{NativeProgram, address},
};
use crate::runtime::{
    FailureCode,
    net::{Operation, language::STATUS},
};

pub(super) fn used(m: &Module) -> bool {
    m.instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
        .any(|i| matches!(i, Instruction::Tcp { .. }))
}

// Imported modules include unused functions. Only require a TLS-enabled
// archive when a call from the entry point can reach a secure operation.
// Follow both branches, including recursive calls, without executing code.
pub(super) fn constructor(m: &Module) -> &'static str {
    let mut tls = false;
    let mut lease = false;
    let mut pending = vec![&m.instructions];
    let mut seen = vec![false; m.functions.len()];
    while let Some(body) = pending.pop() {
        for instruction in body {
            match instruction {
                Instruction::Tcp { operation, .. } => {
                    tls |= matches!(operation, Operation::ConnectTls | Operation::HttpsGet);
                    lease |= operation.uses_lease();
                }
                Instruction::Call { function_id, .. } if !seen[*function_id] => {
                    seen[*function_id] = true;
                    pending.push(&m.functions[*function_id].instructions);
                }
                _ => {}
            }
        }
    }
    match (tls, lease) {
        (false, false) => "cerune_tcp_v1_create",
        (true, false) => "cerune_tcp_v1_create_tls",
        (false, true) => "cerune_tcp_v1_create_lease",
        (true, true) => "cerune_tcp_v1_create_tls_lease",
    }
}

pub(super) fn append(o: &mut NativeProgram) {
    o.push(EntryKind::Section(Section::Data));
    o.push(EntryKind::Align(3));
    for name in ["cerune_tcp_context", "cerune_tcp_selected_config"] {
        o.label(name);
        o.push(EntryKind::Data64(0));
    }
    o.push(EntryKind::Section(Section::Text));
}

// These offsets are relative to the temporary stack frame at each TCP instruction.
// The first 128 bytes are reserved for outgoing C arguments and Win64 shadow space.
const NAME: i128 = 144; // {pointer, byte length}, aligned for Win64's by-reference argument
const SEND: i128 = 160; // {pointer, byte length}
const SITE: i128 = 176; // by-value copy of {node, source, start, end}
const COUNT: i128 = 208;
const CAPACITY: i128 = 216;
const OWNER: i128 = 224;
const PACKED: i128 = 232;
const RESULT: i128 = 240; // {status, requested, transferred, eof}
const CALLER: i128 = 272;
const TEMP: i128 = 288;
const TEMP2: i128 = 296;
const FRAME: i128 = 304;

fn jump(o: &mut NativeProgram, op: Opcode, label: &str) {
    let s = o.symbol(label, Linkage::Local);
    o.emit(op, [Operand::Symbol(s)]);
}
fn check(o: &mut NativeProgram) {
    mov(o, r64(0), slot(TEMP));
    call(o, "cerune_tcp_check", &[slot(TEMP), slot(CALLER)]);
}

// Linux assigns the two-word name to RDX/RCX. The send descriptor needs two
// registers and spills as a whole, leaving R9 for the receive buffer.
fn execute(o: &mut NativeProgram, op: Operation) {
    let ctx = local(o, "cerune_tcp_context");
    if linux(o) {
        copy(o, slot(SEND), slot(0));
        copy(o, slot(SEND + 8), slot(8));
        for offset in (0..32).step_by(8) {
            copy(o, slot(SITE + offset), slot(16 + offset));
        }
        copy(o, slot(CAPACITY), slot(48));
        ptr(o, RESULT, 56);
        call(
            o,
            "cerune_tcp_v1_execute",
            &[
                ctx,
                imm(op.code().into()),
                slot(NAME),
                slot(NAME + 8),
                slot(COUNT),
                if matches!(
                    op,
                    Operation::Receive | Operation::ReceiveExact | Operation::HttpsGet
                ) {
                    slot(PACKED)
                } else {
                    imm(0)
                },
            ],
        );
    } else {
        ptr(o, NAME, TEMP);
        ptr(o, SEND, TEMP2);
        ptr(o, SITE, 40);
        ptr(o, RESULT, 64);
        copy(o, slot(CAPACITY), slot(56));
        if matches!(
            op,
            Operation::Receive | Operation::ReceiveExact | Operation::HttpsGet
        ) {
            copy(o, slot(PACKED), slot(48));
        } else {
            mov(o, imm(0), slot(48));
        }
        call(
            o,
            "cerune_tcp_v1_execute",
            &[
                ctx,
                imm(op.code().into()),
                slot(TEMP),
                slot(COUNT),
                slot(TEMP2),
            ],
        );
    }
    check(o);
}

pub(super) fn emit(
    o: &mut NativeProgram,
    m: &Module,
    i: &Instruction,
    reporter: &mut Reporter,
    top: bool,
) {
    let Instruction::Tcp {
        operation,
        name_offset,
        argument_offset,
        outcome_offset,
        outcome_type,
    } = *i
    else {
        unreachable!()
    };
    let prefix = format!(".Ltcp_{}", o.program.entries.len());
    let label = |name| format!("{prefix}_{name}");
    let reading = matches!(
        operation,
        Operation::Receive | Operation::ReceiveExact | Operation::HttpsGet
    );
    o.emit(Opcode::Sub64, [imm(FRAME), r64(4)]);
    set_site(o, reporter.origin, 10);
    if !top {
        o.emit(Opcode::Test64, [r64(15), r64(15)]);
        jump(o, Opcode::JumpE, &label("site"));
        mov(o, r64(15), r64(10));
        o.label(&label("site"));
    }
    mov(o, r64(10), slot(CALLER));
    for offset in (0..32).step_by(8) {
        copy(o, address(10, None, offset), slot(SITE + offset));
    }
    mov(o, input(name_offset), r64(10));
    copy(o, address(10, None, 0), slot(NAME + 8));
    o.emit(Opcode::Add64, [imm(8), r64(10)]);
    mov(o, r64(10), slot(NAME));
    if operation == Operation::Send {
        call(o, "cerune_array_length", &[input(argument_offset.unwrap())]);
        mov(o, r64(0), slot(COUNT));
    } else if reading || matches!(operation, Operation::Transfer | Operation::Close) {
        copy(o, input(argument_offset.unwrap()), slot(COUNT));
    } else {
        mov(o, imm(0), slot(COUNT));
    }
    reserve_result(o, operation, &prefix, reporter);
    pack_bytes(o, operation, argument_offset, &prefix, reporter);
    execute(o, operation);
    if o.trace_rows.is_some() {
        o.load_external_address("cerune_tcp_v1_trace_row", 0);
        let ctx = local(o, "cerune_tcp_context");
        call(o, "cerune_trace_v1_tcp", &[ctx, r64(0)]);
    }
    if reading {
        unpack_bytes(o, &prefix);
    }
    call(o, "free", &[slot(PACKED)]);
    // The validated Outcome has five single-slot fields. Its enum discriminant
    // follows the declaration's order, including when a LIR snapshot reorders tags.
    let crate::ir::Type::Named(status_type) = m.types[outcome_type.0].fields[0].2 else {
        unreachable!()
    };
    let variants = m.types[status_type.0].variants.as_ref().unwrap();
    for (code, name) in STATUS.iter().enumerate() {
        let next = format!("{prefix}_status_after_{code}");
        compare(o, slot(RESULT), code as i128);
        jump(o, Opcode::JumpNe, &next);
        let tag = variants.iter().position(|v| v == name).unwrap();
        mov(o, imm(tag as i128), input(outcome_offset));
        jump(o, Opcode::Jump, &label("fields"));
        o.label(&next);
    }
    o.label(&label("invalid"));
    call(o, "cerune_tcp_check", &[imm(1), slot(CALLER)]);
    o.emit(Opcode::Undefined, []);
    o.label(&label("fields"));
    for (index, from) in [RESULT + 8, RESULT + 16, RESULT + 24, OWNER]
        .into_iter()
        .take(if operation.returns_ticket() { 1 } else { 4 })
        .enumerate()
    {
        copy(
            o,
            slot(from),
            input(outcome_offset - (index as isize + 1) * 8),
        );
    }
    o.emit(Opcode::Add64, [imm(FRAME), r64(4)]);
}

fn input(offset: isize) -> Operand {
    address(5, None, offset as i128)
}

fn reserve_result(
    o: &mut NativeProgram,
    operation: Operation,
    prefix: &str,
    reporter: &mut Reporter,
) {
    ptr(o, CAPACITY, TEMP);
    let ctx = local(o, "cerune_tcp_context");
    if linux(o) {
        call(
            o,
            "cerune_tcp_v1_capacity",
            &[
                ctx,
                imm(operation.code().into()),
                slot(NAME),
                slot(NAME + 8),
                slot(COUNT),
                slot(TEMP),
            ],
        );
    } else {
        ptr(o, NAME, TEMP2);
        call(
            o,
            "cerune_tcp_v1_capacity",
            &[
                ctx,
                imm(operation.code().into()),
                slot(TEMP2),
                slot(COUNT),
                slot(TEMP),
            ],
        );
    }
    check(o);
    call(
        o,
        "cerune_array_allocate",
        &[slot(CAPACITY), imm(8), imm(8)],
    );
    mov(o, r64(0), slot(OWNER));
    for (code, failure) in [
        (1, FailureCode::AllocationSizeOverflow),
        (2, FailureCode::AllocationLimitExceeded),
        (3, FailureCode::AllocationFailed),
    ] {
        let next = format!("{prefix}_after_{code}");
        compare(o, r64(2), code);
        jump(o, Opcode::JumpNe, &next);
        reporter.emit(failure, o);
        o.label(&next);
    }
}

// Pack descending Native byte slots before sending. A receive reserves its packed buffer before socket I/O.
fn pack_bytes(
    o: &mut NativeProgram,
    operation: Operation,
    argument_offset: Option<isize>,
    prefix: &str,
    reporter: &mut Reporter,
) {
    let reading = matches!(
        operation,
        Operation::Receive | Operation::ReceiveExact | Operation::HttpsGet
    );
    let label = |name| format!("{prefix}_{name}");
    mov(o, imm(0), slot(SEND));
    mov(o, imm(0), slot(SEND + 8));
    mov(o, imm(0), slot(PACKED));
    if reading || operation == Operation::Send {
        let len = if reading { CAPACITY } else { COUNT };
        compare(o, slot(len), 0);
        jump(o, Opcode::JumpE, &label("ready"));
        call(o, "malloc", &[slot(len)]);
        test(o);
        jump(o, Opcode::JumpNe, &label("allocated"));
        reporter.emit(FailureCode::AllocationFailed, o);
        o.label(&label("allocated"));
        mov(o, r64(0), slot(PACKED));
        if operation == Operation::Send {
            mov(o, r64(0), slot(SEND));
            copy(o, slot(COUNT), slot(SEND + 8));
            mov(o, input(argument_offset.unwrap()), r64(10));
            mov(o, address(10, None, 0), r64(10));
            mov(o, slot(PACKED), r64(11));
            mov(o, slot(COUNT), r64(1));
            o.label(&label("pack"));
            mov(o, address(10, None, 0), r64(0));
            o.emit(Opcode::Mov8, [r8(0), address(11, None, 0)]);
            o.emit(Opcode::Sub64, [imm(8), r64(10)]);
            o.emit(Opcode::Add64, [imm(1), r64(11)]);
            o.emit(Opcode::Sub64, [imm(1), r64(1)]);
            jump(o, Opcode::JumpNe, &label("pack"));
        }
        o.label(&label("ready"));
    }
}

fn unpack_bytes(o: &mut NativeProgram, prefix: &str) {
    let label = |name| format!("{prefix}_{name}");
    mov(o, slot(RESULT + 16), r64(0));
    o.emit(Opcode::Cmp64, [slot(CAPACITY), r64(0)]);
    jump(o, Opcode::JumpA, &label("invalid"));
    compare(o, slot(OWNER), 0);
    jump(o, Opcode::JumpE, &label("copied"));
    mov(o, slot(OWNER), r64(11));
    mov(o, r64(0), address(11, None, 8));
    mov(o, r64(0), address(11, None, 32));
    test(o);
    jump(o, Opcode::JumpE, &label("copied"));
    mov(o, address(11, None, 0), r64(11));
    mov(o, slot(PACKED), r64(10));
    mov(o, r64(0), r64(1));
    o.label(&label("unpack"));
    o.emit(Opcode::ZeroExtend8To32, [address(10, None, 0), r32(0)]);
    mov(o, r64(0), address(11, None, 0));
    o.emit(Opcode::Sub64, [imm(8), r64(11)]);
    o.emit(Opcode::Add64, [imm(1), r64(10)]);
    o.emit(Opcode::Sub64, [imm(1), r64(1)]);
    jump(o, Opcode::JumpNe, &label("unpack"));
    o.label(&label("copied"));
}
