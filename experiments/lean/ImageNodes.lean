import Std

namespace ImageNodes

-- One checked operation. Its payload may itself contain other nodes.
structure Node (α : Type) where
  id : Nat
  file : Nat
  start : Nat
  stop : Nat
  op : α

abbrev Row (α : Type) := Nat × Nat × Nat × Nat × α

def write (n : Node α) : Row α :=
  (n.id, n.file, n.start, n.stop, n.op)

def read : Row α → Node α
  | (i, f, lo, hi, op) => ⟨i, f, lo, hi, op⟩

theorem restore (xs : List (Node α)) : (xs.map write).map read = xs := by
  induction xs with
  | nil => rfl
  | cons n ns ih => simp [write, read] at ih ⊢; exact ih

-- Count only the keys and colons. Both layouts have four commas and
-- two delimiters per node. Both versions have two decimal digits.
def keys := "\"id\":\"file\":\"start\":\"end\":\"op\":".utf8ByteSize
def header := ",\"node_fields\":\"id,file,start,end,op\"".utf8ByteSize

-- shared counts everything that has the same length in both byte streams.
-- Avoid subtracting from a natural number when testing the exact limit.
theorem fits (shared count limit : Nat) :
    shared + header ≤ limit ↔
      (shared + count * keys) + 37 ≤ limit + count * 31 := by
  have hk : keys = 31 := by decide
  have hh : header = 37 := by decide
  rw [hk, hh]
  omega

end ImageNodes

#print axioms ImageNodes.restore
#print axioms ImageNodes.fits
