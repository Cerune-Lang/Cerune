//! Adapt scalar arguments and returns without changing the function's LIR slots.
use super::super::{
    abi::{Arguments, integer_argument_register},
    ir::ArgumentLocation,
    machine::*,
    program::{NativeProgram, address, xmm},
};
use super::Export;
use crate::ir::Type;
use Opcode::*;
use Operand::Immediate as imm;

const NULL_OUT: &str = ".Lcerune_library_null_result";

pub(super) fn null_output_message(o: &mut NativeProgram) {
    o.label(NULL_OUT);
    o.push(EntryKind::CString(
        "cerune: Native result pointer is null\n".into(),
    ));
}

// Each failure path is terminal for this invocation. Restore the caller's
// frame even if the failing operation still has temporary slots in use.
pub(in crate::codegen::x86_64) fn return_error(o: &mut NativeProgram, label: &str) {
    let message = o.symbol(label, Linkage::Local);
    o.emit(Lea64, [Operand::RipRelative(message), r64(0)]);
    o.emit(Mov64, [r64(5), r64(4)]);
    o.emit(Pop, [r64(5)]);
    o.emit(Ret, []);
}

impl Export {
    pub(in crate::codegen::x86_64) fn save_result_pointer(&self, o: &mut NativeProgram) {
        // A final pointer parameter leaves every ordinary argument in place.
        let mut args = Arguments::new(super::Target::X86_64UnknownLinuxGnu);
        for p in &self.parameters {
            args.next(matches!(p, Type::F32 | Type::F64));
        }
        let src = match args.next(false) {
            ArgumentLocation::Register(i) => r64(integer_argument_register(
                i,
                super::Target::X86_64UnknownLinuxGnu,
            )),
            ArgumentLocation::Stack(offset) => address(5, None, (offset + 16) as i128),
        };
        o.emit(Mov64, [src, r64(11)]);
        o.emit(Test64, [r64(11), r64(11)]);
        let ok = format!(".Lcerune_result_{}", self.function_id.0);
        let label = o.symbol(&ok, Linkage::Local);
        o.emit(JumpNe, [Operand::Symbol(label)]);
        return_error(o, NULL_OUT);
        o.label(&ok);
        // The checked entry reserves an extra 16 bytes below all LIR slots.
        o.emit(Mov64, [r64(11), memory(4, None, 0)]);
    }

    pub(in crate::codegen::x86_64) fn store_result(&self, o: &mut NativeProgram) {
        o.emit(Mov64, [memory(4, None, 0), r64(11)]);
        let dst = memory(11, None, 0);
        match &self.result {
            Type::F32 => o.emit(Movss, [xmm(0), dst]),
            Type::F64 => o.emit(Movsd, [xmm(0), dst]),
            Type::Bool => o.emit(Mov8, [r8(0), dst]),
            Type::Integer(t) => match t.bit_width() {
                8 => o.emit(Mov8, [r8(0), dst]),
                16 => {
                    // Two little-endian byte stores avoid touching the next element.
                    o.emit(Mov8, [r8(0), dst]);
                    o.emit(ShiftRight64, [imm(8), r64(0)]);
                    o.emit(Mov8, [r8(0), memory(11, None, 1)]);
                }
                32 => o.emit(Mov32, [r32(0), dst]),
                64 => o.emit(Mov64, [r64(0), dst]),
                _ => unreachable!(),
            },
            _ => unreachable!("validated scalar result"),
        }
        o.emit(Xor32, [r32(0), r32(0)]);
    }

    pub(in crate::codegen::x86_64) fn normalize_parameter(
        &self,
        index: usize,
        offset: isize,
        o: &mut NativeProgram,
    ) {
        // The caller only promises the low bits for narrow C integer types.
        let (width, signed) = match &self.parameters[index] {
            Type::Bool => (1, false),
            Type::Integer(t) if t.bit_width() < 64 => (t.bit_width(), t.is_signed()),
            _ => return,
        };
        let slot = address(5, None, offset as i128);
        let shift = imm(i128::from(64 - width));
        o.emit(Mov64, [slot.clone(), r64(0)]);
        o.emit(ShiftLeft64, [shift.clone(), r64(0)]);
        o.emit(
            if signed {
                ShiftArithmeticRight64
            } else {
                ShiftRight64
            },
            [shift, r64(0)],
        );
        o.emit(Mov64, [r64(0), slot]);
    }
}
