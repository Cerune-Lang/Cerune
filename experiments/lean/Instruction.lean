import Std

-- The layout used in experiments/images/instruction.ceru.
namespace Instruction

def pack (opcode : BitVec 8) (operand : BitVec 16) : BitVec 32 :=
  (opcode.zeroExtend 32 <<< 24) ||| operand.zeroExtend 32

-- Compare the full words before narrowing. A truncation could hide excess bits.
theorem extract (opcode : BitVec 8) (operand : BitVec 16) :
    (pack opcode operand >>> 24) = opcode.zeroExtend 32 ∧
    (pack opcode operand &&& 65535) = operand.zeroExtend 32 := by
  have mask : ∀ i : Fin 32, (65535#32).getLsbD i.val = decide (i.val < 16) := by decide
  constructor
  · apply BitVec.eq_of_getLsbD_eq
    intro i hi
    have far : 16 ≤ 24 + i := by omega
    have shifted : ¬ 24 + i < 24 := by omega
    by_cases high : i < 8
    · have inside : 24 + i < 32 := by omega
      simp [pack, BitVec.zeroExtend, hi, inside, shifted, BitVec.getLsbD_of_ge operand _ far]
    · have outside : ¬ 24 + i < 32 := by omega
      simp [pack, BitVec.zeroExtend, outside, BitVec.getLsbD_of_ge opcode i (by omega)]
  · apply BitVec.eq_of_getLsbD_eq
    intro i hi
    have bit := mask ⟨i, hi⟩
    change (65535#32).getLsbD i = _ at bit
    by_cases low : i < 16
    · have below : i < 24 := by omega
      simp [pack, bit, low, below, BitVec.zeroExtend, hi]
    · simp [pack, bit, low, BitVec.zeroExtend, BitVec.getLsbD_of_ge operand _ (by omega : 16 ≤ i)]

#print axioms extract

end Instruction
