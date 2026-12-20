import Std

-- One row describes a field whose element type has already been resolved.
-- An ordinary field has one copy. A fixed array has one copy per entry.
namespace ImageFields

structure Field where
  copies : Nat
  items : Nat

-- Reference count: lay out each copy separately, then add its size.
def expanded : List Field → List Nat
  | [] => []
  | f :: fs => List.replicate f.copies f.items ++ expanded fs

-- src/ir/image/records.rs adds one product at a time and stops early.
def count (used : Nat) : List Field → Option Nat
  | [] => some (max 1 used)
  | f :: fs =>
    let next := used + f.copies * f.items
    if next > 4096 then none else count next fs

private theorem copies_sum (n k : Nat) :
    (List.replicate n k).sum = n * k := by
  induction n with
  | zero => simp
  | succ n ih => simp [List.replicate_succ, ih, Nat.succ_mul, Nat.add_comm]

theorem count_expanded (fs : List Field) (used : Nat) (h : used ≤ 4096) :
    count used fs =
      if used + (expanded fs).sum ≤ 4096 then some (max 1 (used + (expanded fs).sum))
      else none := by
  induction fs generalizing used with
  | nil => simp [count, expanded, h]
  | cons f fs ih =>
    simp only [count, expanded, List.sum_append, copies_sum, ← Nat.add_assoc]
    split
    · split
      · omega
      · rfl
    · exact ih _ (by omega)

-- Each factor is already checked. Even the first rejected addition fits
-- in an unsigned 32-bit word before the loader compares it with 4096.
theorem step_fits (used copies items : Nat) (u : used ≤ 4096)
    (c : copies ≤ 4096) (i : items ≤ 4096) :
    used + copies * items < 2^32 := by
  have h := Nat.mul_le_mul c i
  omega

-- A fixed dimension contains its elements inline. A dynamic dimension
-- stores a 16-byte descriptor and allocates the next row separately.
-- The dimensions below are ordered from outermost to innermost.
def leafCopies (outer : Nat) : List (Option Nat) → Nat
  | [] => outer
  | some n :: ds => leafCopies (outer * n) ds
  | none :: ds => leafCopies 1 ds

def entryWidth (bytes : Nat) : List (Option Nat) → Nat
  | [] => bytes
  | some n :: ds => n * entryWidth bytes ds
  | none :: _ => 16

theorem fixed_copies (dims : List Nat) (outer : Nat) :
    leafCopies outer (dims.map some) = outer * dims.prod := by
  induction dims generalizing outer with
  | nil => simp [leafCopies]
  | cons n ds ih => simp [leafCopies, ih, Nat.mul_assoc]

-- The item limit for a record applies inside the last allocated row.
theorem last_dynamic (previous : List (Option Nat)) (dims : List Nat) (outer : Nat) :
    leafCopies outer (previous ++ none :: dims.map some) = dims.prod := by
  induction previous generalizing outer with
  | nil => simp [leafCopies, fixed_copies]
  | cons d ds ih =>
    cases d <;> simp [leafCopies, ih]

theorem fixed_width (dims : List Nat) (bytes : Nat) :
    entryWidth bytes (dims.map some) = dims.prod * bytes := by
  induction dims with
  | nil => simp [entryWidth]
  | cons n ds ih => simp [entryWidth, ih, Nat.mul_assoc]

-- The parent array pays only for descriptors at the first dynamic dimension.
theorem first_dynamic (dims : List Nat) (rest : List (Option Nat)) (bytes : Nat) :
    entryWidth bytes (dims.map some ++ none :: rest) = dims.prod * 16 := by
  induction dims with
  | nil => simp [entryWidth]
  | cons n ds ih => simp [entryWidth, ih, Nat.mul_assoc]

end ImageFields

#print axioms ImageFields.count_expanded
#print axioms ImageFields.step_fits
#print axioms ImageFields.fixed_copies
#print axioms ImageFields.last_dynamic
#print axioms ImageFields.fixed_width
#print axioms ImageFields.first_dynamic
