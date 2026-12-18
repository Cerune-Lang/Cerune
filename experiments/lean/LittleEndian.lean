import Std

namespace LittleEndian

-- The range check in std:bytes.read_le runs before computing offset + width.
def accepts (size offset width : Int) : Prop :=
  1 ≤ width ∧ width ≤ 8 ∧ 0 ≤ offset ∧ offset ≤ size - width

theorem positions (size offset width : Int) (h : 0 ≤ size ∧ size < 2^63) :
    (accepts size offset width ↔
      1 ≤ width ∧ width ≤ 8 ∧ 0 ≤ offset ∧ offset + width ≤ size) ∧
    (1 ≤ width ∧ width ≤ 8 → -(2^63) ≤ size - width ∧ size - width < 2^63) ∧
    (accepts size offset width → offset + width < 2^63 ∧
      ∀ i : Int, offset < i → i ≤ offset + width → 0 ≤ i - 1 ∧ i - 1 < size) := by
  unfold accepts
  refine ⟨by omega, by omega, ?_⟩
  intro ok
  refine ⟨by omega, ?_⟩
  intro i lower upper
  omega

abbrev Word := BitVec 64

-- Emit the low byte first. The reader starts at the opposite end.
def encode : Nat → Word → List (BitVec 8)
  | 0, _ => []
  | n+1, x => x.truncate 8 :: encode n (x >>> 8)

def read : List (BitVec 8) → Word
  | [] => 0
  | b :: rest => (read rest <<< 8) ||| b.zeroExtend 64

-- Every bit within the selected width survives. Higher bits become zero.
theorem selected_bits (n : Nat) (x : Word) (i : Nat) (hi : i < 64) :
    (read (encode n x)).getLsbD i = (decide (i < n * 8) && x.getLsbD i) := by
  induction n generalizing x i with
  | zero => simp [encode, read]
  | succ n ih =>
    simp only [encode, read, BitVec.getLsbD_or, BitVec.getLsbD_shiftLeft,
      BitVec.zeroExtend, BitVec.truncate, BitVec.getLsbD_setWidth]
    by_cases low : i < 8
    · have within : i < (n + 1) * 8 := by omega
      simp [low, within, hi]
    · have pos : 8 + (i - 8) = i := by omega
      have within : i - 8 < n * 8 ↔ i < (n + 1) * 8 := by omega
      rw [ih _ _ (by omega), BitVec.getLsbD_ushiftRight, pos]
      simp [within, low, hi]

theorem roundtrip (x : Word) : read (encode 8 x) = x := by
  apply BitVec.eq_of_getLsbD_eq
  intro i hi
  rw [selected_bits 8 x i hi]
  simp [hi]

end LittleEndian

#print axioms LittleEndian.positions
#print axioms LittleEndian.selected_bits
#print axioms LittleEndian.roundtrip
