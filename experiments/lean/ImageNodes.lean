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

-- IR 42 keeps the ID, name and type in every read. Only the JSON
-- key syntax moves out of the row and into the node_fields declaration.
def readKeys := "\"id\":\"name\":\"ty\":".utf8ByteSize
def readHeader := ";read=id,name,ty".utf8ByteSize

theorem read_fits (same reads limit : Nat) :
    same + readHeader ≤ limit ↔
      same + reads * readKeys + 16 ≤ limit + reads * 17 := by
  have hk : readKeys = 17 := by decide
  have hh : readHeader = 16 := by decide
  rw [hk, hh]
  omega

-- Given the class of the next file, checking its size against the
-- remaining space is equivalent to checking both resulting totals.
theorem source_step (user bundled next limit : Nat) (standard : Bool)
    (hu : user ≤ limit) (hb : bundled ≤ limit) :
    next ≤ limit - (if standard then bundled else user) ↔
      user + (if standard then 0 else next) ≤ limit ∧
      bundled + (if standard then next else 0) ≤ limit := by
  cases standard <;> simp <;> omega

-- IR 43 flattens the declaration into the binding row. The previous
-- representation omitted a false borrowed flag, including its comma.
def bindKeys := "\"declaration\":{\"id\":\"name\":\"ty\":}\"mutable\":\"value\":".utf8ByteSize
def borrowKey := "\"borrowed\":".utf8ByteSize
def falseField := "false,".utf8ByteSize
def bindHeader := ";bind=id,name,ty,borrowed,mutable,value".utf8ByteSize

theorem bind_fits (same owned borrowed limit : Nat) :
    same + owned * falseField + bindHeader ≤ limit ↔
      same + (owned + borrowed) * bindKeys + borrowed * borrowKey + 39
        ≤ limit + owned * 45 + borrowed * 62 := by
  have hk : bindKeys = 51 := by decide
  have hb : borrowKey = 11 := by decide
  have hf : falseField = 6 := by decide
  have hh : bindHeader = 39 := by decide
  rw [hk, hb, hf, hh]
  omega

end ImageNodes

#print axioms ImageNodes.restore
#print axioms ImageNodes.fits
#print axioms ImageNodes.read_fits
#print axioms ImageNodes.source_step
#print axioms ImageNodes.bind_fits
