//! Integer and pointer arguments used by generated host runtime calls.
use super::ir::{Instruction, Module, Origin};
use super::machine::{EntryKind, Linkage, Opcode, Operand, Section, r32, r64};
use super::program::{NativeProgram, address};
pub(super) fn linux(o: &NativeProgram) -> bool {
    o.program.target == sashimi_assembler::Target::X86_64UnknownLinuxGnu
}
pub(super) fn slot(n: i128) -> Operand {
    address(4, None, n)
}
pub(super) fn imm(n: i128) -> Operand {
    Operand::Immediate(n)
}
pub(super) fn mov(o: &mut NativeProgram, a: Operand, b: Operand) {
    o.emit(Opcode::Mov64, [a, b]);
}
pub(super) fn copy(o: &mut NativeProgram, a: Operand, b: Operand) {
    mov(o, a, r64(0));
    mov(o, r64(0), b);
}
pub(super) fn ptr(o: &mut NativeProgram, n: i128, d: i128) {
    o.emit(Opcode::Lea64, [slot(n), r64(0)]);
    mov(o, r64(0), slot(d));
}
pub(super) fn local(o: &mut NativeProgram, n: &str) -> Operand {
    Operand::RipRelative(o.symbol(n, Linkage::Local))
}
pub(super) fn compare(o: &mut NativeProgram, a: Operand, n: i128) {
    o.emit(Opcode::Cmp64, [imm(n), a]);
}
pub(super) fn test(o: &mut NativeProgram) {
    o.emit(Opcode::Test64, [r64(0), r64(0)]);
}
pub(super) fn call(o: &mut NativeProgram, n: &str, args: &[Operand]) {
    let regs: &[u8] = if linux(o) {
        &[7, 6, 2, 1, 8, 9]
    } else {
        &[1, 2, 8, 9]
    };
    for (i, a) in args.iter().enumerate() {
        if i < regs.len() {
            mov(o, a.clone(), r64(regs[i]));
        } else {
            copy(
                o,
                a.clone(),
                slot((if linux(o) { 0 } else { 32 }) + 8 * (i - regs.len()) as i128),
            );
        }
    }
    if linux(o) {
        o.emit(Opcode::Xor32, [r32(0), r32(0)]);
    }
    let s = o.symbol(
        n,
        if n.starts_with("cerune_process_v1_")
            || n.starts_with("cerune_db_v1_")
            || n.starts_with("cerune_tcp_v1_")
            || n.starts_with("cerune_trace_v1_")
            || n == "cerune_clock_v1_read"
            || !n.starts_with("cerune_")
        {
            Linkage::External
        } else {
            Linkage::Local
        },
    );
    o.emit(Opcode::Call, [Operand::Symbol(s)]);
}
pub(super) fn start(o: &mut NativeProgram, n: &str, frame: i128, args: usize) {
    assert!(frame < 4096 && frame % 16 == 8);
    o.label(n);
    o.emit(Opcode::Sub64, [imm(frame), r64(4)]);
    let regs: &[u8] = if linux(o) {
        &[7, 6, 2, 1, 8, 9]
    } else {
        &[1, 2, 8, 9]
    };
    for (i, r) in regs.iter().take(args).enumerate() {
        mov(o, r64(*r), slot(128 + 8 * i as i128));
    }
}
pub(super) fn finish(o: &mut NativeProgram, n: i128) {
    o.emit(Opcode::Add64, [imm(n), r64(4)]);
    o.emit(Opcode::Ret, []);
}

// SQLite and TCP both read four origin words followed by the diagnostic text.
fn site_name(origin: Origin) -> Option<String> {
    let Origin::Source { node_id, span } = origin else {
        return None;
    };
    Some(format!(
        ".Lhost_site_{}_{}_{}_{}",
        span.source_id().index(),
        node_id.0,
        span.start(),
        span.end()
    ))
}

pub(super) fn set_site(o: &mut NativeProgram, origin: Origin, register: u8) {
    if let Some(site) = site_name(origin) {
        let data = local(o, &site);
        o.emit(Opcode::Lea64, [data, r64(register)]);
    } else {
        mov(o, imm(0), r64(register));
    }
}

pub(super) fn append_sites(o: &mut NativeProgram, m: &Module) {
    o.push(EntryKind::Section(Section::ReadOnlyData));
    let mut seen = std::collections::BTreeSet::new();
    for (i, origin) in m.instructions.iter().zip(&m.origins).chain(
        m.functions
            .iter()
            .flat_map(|f| f.instructions.iter().zip(&f.origins)),
    ) {
        if !matches!(
            i,
            Instruction::MonotonicNs
                | Instruction::Tcp { .. }
                | Instruction::DatabaseRun { .. }
                | Instruction::Call { .. }
        ) {
            continue;
        }
        if let Some(site) = site_name(*origin)
            && seen.insert(site.clone())
        {
            let Origin::Source { node_id, span } = origin else {
                unreachable!()
            };
            o.push(EntryKind::Align(3));
            o.label(&site);
            for n in [
                node_id.0,
                span.source_id().index(),
                span.start(),
                span.end(),
            ] {
                o.push(EntryKind::Data64(n as u64));
            }
            o.push(EntryKind::CString(format!(
                " node={}{} bytes={}..{}\n",
                node_id.0,
                span.source_id().record_field(),
                span.start(),
                span.end()
            )));
        }
    }
    o.push(EntryKind::Section(Section::Text));
}
