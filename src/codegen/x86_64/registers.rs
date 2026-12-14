//! Same-width scalar reloads immediately following a store to the same slot.
//! A label, call or any intervening LIR instruction breaks the pair.
use super::{NativeProgram, ir::Instruction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarRegister {
    Rax,
    Xmm0F32,
    Xmm0F64,
}

/// Indices into NativeProgram::origins(), including the zero-byte marker for the load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReusedLoad {
    pub store_origin: usize,
    pub load_origin: usize,
    pub offset: isize,
    pub register: ScalarRegister,
}

fn reused_pair(store: &Instruction, load: &Instruction) -> Option<(isize, ScalarRegister)> {
    use Instruction::*;
    let (written, read, register) = match (store, load) {
        (StoreI64ToStack(a), LoadI64FromStack(b) | LoadI64ScratchToRax(b)) => {
            (a, b, ScalarRegister::Rax)
        }
        // Scalar LIR observes only the low 32 or 64 bits of XMM0. Packed operations
        // would need their own rules for the upper bits cleared by a memory load.
        (StoreF32ToStack(a), LoadF32FromStack(b) | LoadF32ScratchToXmm0(b)) => {
            (a, b, ScalarRegister::Xmm0F32)
        }
        (StoreF64ToStack(a), LoadF64FromStack(b) | LoadF64ScratchToXmm0(b)) => {
            (a, b, ScalarRegister::Xmm0F64)
        }
        _ => return None,
    };
    (written == read).then_some((*written, register))
}

impl NativeProgram {
    /// None for the original instruction selection. Both forms keep all LIR origins.
    pub fn reused_loads(&self) -> Option<&[ReusedLoad]> {
        self.reuse.as_deref()
    }

    /// Called after source markers and labels, before emitting any operation for this load.
    pub(super) fn reuse_load(&mut self, instructions: &[Instruction], index: usize) -> bool {
        let Some(previous) = index.checked_sub(1) else {
            return false;
        };
        let load_origin = self.origins().len() - 1;
        let Some(reuse) = &mut self.reuse else {
            return false;
        };
        let Some((offset, register)) = reused_pair(&instructions[previous], &instructions[index])
        else {
            return false;
        };
        reuse.push(ReusedLoad {
            store_origin: load_origin - 1,
            load_origin,
            offset,
            register,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Instruction::*;

    #[test]
    fn only_matching_scalar_slots_and_widths_can_forward() {
        for (store, read, scratch, register) in [
            (
                StoreI64ToStack(-8),
                LoadI64FromStack(-8),
                LoadI64ScratchToRax(-8),
                ScalarRegister::Rax,
            ),
            (
                StoreF32ToStack(-8),
                LoadF32FromStack(-8),
                LoadF32ScratchToXmm0(-8),
                ScalarRegister::Xmm0F32,
            ),
            (
                StoreF64ToStack(-8),
                LoadF64FromStack(-8),
                LoadF64ScratchToXmm0(-8),
                ScalarRegister::Xmm0F64,
            ),
        ] {
            for load in [read, scratch] {
                assert_eq!(reused_pair(&store, &load), Some((-8, register)));
                for other in [
                    StoreI64ToStack(-16),
                    StoreF32ToStack(-16),
                    StoreF64ToStack(-16),
                    MoveRaxToRcx,
                    StoreI64ToPointer(-8),
                ] {
                    assert_eq!(reused_pair(&other, &load), None);
                }
            }
        }
        assert_eq!(
            reused_pair(&StoreF64ToStack(-8), &LoadF32FromStack(-8)),
            None
        );
        assert_eq!(
            reused_pair(&StoreF32ToStack(-8), &LoadF64FromStack(-8)),
            None
        );
        assert_eq!(
            reused_pair(&StoreI64ToStack(-8), &LoadF64FromStack(-8)),
            None
        );
    }
}
