use sashimi_assembler::{
    Target,
    program::{self, EntryKind, Linkage, Program, Provenance},
    typed::{Instruction, Memory, Opcode, Operand, Register, Width},
};
fn reg(n: u8) -> Operand {
    Register::gpr(n, Width::Qword).unwrap().into()
}
fn mem(base: u8, offset: i32) -> Operand {
    Memory::new(Register::gpr(base, Width::Qword).unwrap(), None, offset)
        .unwrap()
        .into()
}
fn emit(p: &mut Program, op: Opcode, args: impl Into<Vec<Operand>>) {
    p.push(
        EntryKind::Instruction(Instruction::new(op, args)),
        Provenance::synthetic(),
    );
}
fn mov(p: &mut Program, from: Operand, to: Operand) {
    emit(p, Opcode::Mov64, [from, to]);
}
fn copy(p: &mut Program, from: Operand, to: Operand) {
    mov(p, from, reg(0));
    mov(p, reg(0), to);
}
fn label(p: &mut Program, name: &str, linkage: Linkage) {
    let symbol = p.declare(name, linkage);
    p.push(EntryKind::Label(symbol), Provenance::synthetic());
}
fn call(p: &mut Program, name: &str) {
    let callee = p.declare(name, Linkage::External);
    emit(p, Opcode::Call, [Operand::Symbol(callee)]);
}

pub fn append(p: &mut Program, linkage: Linkage) {
    let windows = p.target == Target::X86_64PcWindowsMsvc;
    p.push(
        EntryKind::Section(program::Section::Text),
        Provenance::synthetic(),
    );
    label(p, "cerune_native_db_open", linkage);
    // Incoming arguments: JSON data, byte length, context destination.
    // 56 bytes align the stack, provide Win64 home space, and hold an aligned Bytes copy.
    emit(p, Opcode::Sub64, [Operand::Immediate(56), reg(4)]);
    if windows {
        mov(p, reg(1), mem(4, 32));
        mov(p, reg(2), mem(4, 40));
        emit(p, Opcode::Lea64, [mem(4, 32), reg(1)]);
        mov(p, reg(8), reg(2));
    }
    call(p, "cerune_db_v1_open");
    emit(p, Opcode::Add64, [Operand::Immediate(56), reg(4)]);
    emit(p, Opcode::Ret, []);

    label(p, "cerune_native_db_run", linkage);
    // The eight input words are context, statements, count, finish, &site, user, callback and out.
    // The runtime takes the 32-byte site by value on both targets.
    emit(p, Opcode::Sub64, [Operand::Immediate(104), reg(4)]);
    mov(p, if windows { reg(1) } else { reg(7) }, reg(10));
    mov(p, mem(10, 32), reg(11));
    let site = if windows { 64 } else { 0 };
    for i in (0..32).step_by(8) {
        copy(p, mem(11, i), mem(4, site + i));
    }
    let registers = if windows { [1, 2, 8, 9] } else { [7, 6, 2, 1] };
    for (i, r) in registers.into_iter().enumerate() {
        mov(p, mem(10, i as i32 * 8), reg(r));
    }
    if windows {
        // Parameter five points to the caller's 16-byte-aligned copy.
        emit(p, Opcode::Lea64, [mem(4, 64), reg(0)]);
        mov(p, reg(0), mem(4, 32));
        for i in (40..64).step_by(8) {
            copy(p, mem(10, i), mem(4, i));
        }
    } else {
        // The memory-class site consumes no integer register. user and callback take R8/R9.
        mov(p, mem(10, 40), reg(8));
        mov(p, mem(10, 48), reg(9));
        copy(p, mem(10, 56), mem(4, 32));
    }
    call(p, "cerune_db_v1_run");
    emit(p, Opcode::Add64, [Operand::Immediate(104), reg(4)]);
    emit(p, Opcode::Ret, []);
}
