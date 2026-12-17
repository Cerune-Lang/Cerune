import Std

namespace SliceWindow

-- A caller lends bytes[lo .. hi]. Its callee requests [first .. last].
-- Both indices are signed, as in Cerune. Check them before converting to Nat.
def relative (bytes : List UInt8) (first last : Int) : Option (List UInt8) :=
  if 0 ≤ first ∧ first ≤ last ∧ last ≤ bytes.length then
    some (bytes.extract first.toNat last.toNat)
  else none

-- Model the range check and absolute indices in src/ir/builder/slices.rs.
def absolute (lo hi : Nat) (first last : Int) : Option (Nat × Nat) :=
  if 0 ≤ first ∧ first ≤ last ∧ last ≤ (hi : Int) - lo then
    some (lo + first.toNat, lo + last.toNat)
  else none

-- The decoder receives the same sequence as a copy of the requested field.
-- A parent may have more bytes beyond hi, so checking only bytes.length would be wrong.
theorem same_bytes (bytes : List UInt8) (lo hi : Nat) (first last : Int)
    (ordered : lo ≤ hi) (fits : hi ≤ bytes.length) :
    (absolute lo hi first last).map (fun p => bytes.extract p.1 p.2) =
      relative (bytes.extract lo hi) first last := by
  unfold absolute relative
  simp only [List.extract_eq_take_drop, List.length_take, List.length_drop]
  split
  · rename_i valid
    rw [ite_eq_left (by omega)]
    simp only [Option.map_some, List.drop_take, List.take_take, List.drop_drop]
    congr 2
    omega
  · rw [ite_eq_right (by omega)]
    rfl

-- Accepted offsets and the selected length fit in a signed i64.
theorem range_fits (lo hi : Nat) (first last : Int) (a b : Nat)
    (fits : hi < 2^63) (selected : absolute lo hi first last = some (a, b)) :
    lo ≤ a ∧ a ≤ b ∧ b ≤ hi ∧ b < 2^63 ∧ (b : Int) - a = last - first := by
  unfold absolute at selected
  split at selected
  · simp only [Option.some.injEq, Prod.mk.injEq] at selected
    omega
  · contradiction

end SliceWindow

#print axioms SliceWindow.same_bytes
#print axioms SliceWindow.range_fits
