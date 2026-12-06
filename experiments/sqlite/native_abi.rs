//! Generate the Native SQLite call sequence for an explicitly selected x86-64 ABI.
use sashimi_assembler::{
    Target,
    program::{self, EntryKind, Linkage, Program, Provenance},
    typed::{Instruction, Memory, Opcode, Operand, Register, Width},
};
use std::{error::Error, fs, path::PathBuf};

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
fn label(p: &mut Program, name: &str) {
    let symbol = p.declare(name, Linkage::Global);
    p.push(EntryKind::Label(symbol), Provenance::synthetic());
}
fn call(p: &mut Program, name: &str) {
    let callee = p.declare(name, Linkage::External);
    emit(p, Opcode::Call, [Operand::Symbol(callee)]);
}

fn build(target: Target) -> Program {
    let windows = target == Target::X86_64PcWindowsMsvc;
    let mut p = Program::new(target);
    p.push(
        EntryKind::Section(program::Section::Text),
        Provenance::synthetic(),
    );
    label(&mut p, "cerune_native_db_open");
    // Incoming arguments: JSON data, byte length, context destination.
    // 56 bytes align the stack, provide Win64 home space, and hold an aligned Bytes copy.
    emit(&mut p, Opcode::Sub64, [Operand::Immediate(56), reg(4)]);
    if windows {
        mov(&mut p, reg(1), mem(4, 32));
        mov(&mut p, reg(2), mem(4, 40));
        emit(&mut p, Opcode::Lea64, [mem(4, 32), reg(1)]);
        mov(&mut p, reg(8), reg(2));
    }
    call(&mut p, "cerune_db_v1_open");
    emit(&mut p, Opcode::Add64, [Operand::Immediate(56), reg(4)]);
    emit(&mut p, Opcode::Ret, []);

    label(&mut p, "cerune_native_db_run");
    // The eight input words are context, statements, count, finish, &site, user, callback and out.
    // The runtime takes the 32-byte site by value on both targets.
    emit(&mut p, Opcode::Sub64, [Operand::Immediate(104), reg(4)]);
    mov(&mut p, if windows { reg(1) } else { reg(7) }, reg(10));
    mov(&mut p, mem(10, 32), reg(11));
    let site = if windows { 64 } else { 0 };
    for i in (0..32).step_by(8) {
        copy(&mut p, mem(11, i), mem(4, site + i));
    }
    let registers = if windows { [1, 2, 8, 9] } else { [7, 6, 2, 1] };
    for (i, r) in registers.into_iter().enumerate() {
        mov(&mut p, mem(10, i as i32 * 8), reg(r));
    }
    if windows {
        // Parameter five points to the caller's 16-byte-aligned copy.
        emit(&mut p, Opcode::Lea64, [mem(4, 64), reg(0)]);
        mov(&mut p, reg(0), mem(4, 32));
        for i in (40..64).step_by(8) {
            copy(&mut p, mem(10, i), mem(4, i));
        }
    } else {
        // The memory-class site consumes no integer register. user and callback take R8/R9.
        mov(&mut p, mem(10, 40), reg(8));
        mov(&mut p, mem(10, 48), reg(9));
        copy(&mut p, mem(10, 56), mem(4, 32));
    }
    call(&mut p, "cerune_db_v1_run");
    emit(&mut p, Opcode::Add64, [Operand::Immediate(104), reg(4)]);
    emit(&mut p, Opcode::Ret, []);
    p
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [target, output] = args.as_slice() else {
        return Err("usage: sqlite_native_abi <target-triple> <new-directory>".into());
    };
    let p = build(match target.to_str() {
        Some("x86_64-pc-windows-msvc") => Target::X86_64PcWindowsMsvc,
        Some("x86_64-unknown-linux-gnu") => Target::X86_64UnknownLinuxGnu,
        _ => return Err("unsupported SQLite probe target".into()),
    });
    let object = program::assemble_program(&p)?;
    let asm = program::render_asm(&p)?;
    assert_eq!(object, program::assemble_program(&p)?);
    let output = PathBuf::from(output);
    fs::create_dir(&output)?;
    fs::write(output.join("calls.s"), asm)?;
    fs::write(output.join("calls.o"), object.object)?;
    Ok(())
}
