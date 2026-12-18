import Std

namespace SliceWindow

-- A caller lends xs[lo .. hi]. Its callee requests [first .. last].
-- Both indices are signed, as in Cerune. Check them before converting to Nat.
def relative {α : Type} (xs : List α) (first last : Int) : Option (List α) :=
  if 0 ≤ first ∧ first ≤ last ∧ last ≤ xs.length then
    some (xs.extract first.toNat last.toNat)
  else none

-- Model the range check and absolute indices in src/ir/builder/slices.rs.
def absolute (lo hi : Nat) (first last : Int) : Option (Nat × Nat) :=
  if 0 ≤ first ∧ first ≤ last ∧ last ≤ (hi : Int) - lo then
    some (lo + first.toNat, lo + last.toNat)
  else none

-- Compare the selected row with indexing a copy of the borrowed rows.
-- The signed check precedes conversion: (-1 : Int).toNat would select row 0.
def indexed {α : Type} (xs : List α) (lo hi : Nat) (i : Int) : Option α :=
  if 0 ≤ i ∧ i < (hi : Int) - lo then xs[lo + i.toNat]? else none

theorem same_row {α : Type} (xs : List α) (lo hi : Nat) (i : Int) :
    indexed xs lo hi i =
      if i < 0 then none else (xs.extract lo hi)[i.toNat]? := by
  unfold indexed
  rw [List.extract_eq_take_drop, List.getElem?_take, List.getElem?_drop]
  split
  · rw [ite_eq_right (by omega), ite_eq_left (by omega)]
  · split
    · rfl
    · rw [ite_eq_right (by omega)]

-- The selected row may itself hold a borrowed array. Compare the requested
-- subrange with a copy, including when the parent has more elements past hi.
theorem same_elements {α : Type} (xs : List α) (lo hi : Nat) (first last : Int)
    (ordered : lo ≤ hi) (fits : hi ≤ xs.length) :
    (absolute lo hi first last).map (fun p => xs.extract p.1 p.2) =
      relative (xs.extract lo hi) first last := by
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

#print axioms SliceWindow.same_row
#print axioms SliceWindow.same_elements
#print axioms SliceWindow.range_fits
