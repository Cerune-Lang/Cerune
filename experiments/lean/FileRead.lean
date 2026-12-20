import Std

namespace FileRead

-- src/codegen/x86_64/files.rs reads into a reusable buffer until the limit.
-- At the limit it asks for one more byte in a separate probe slot.
def request (limit done : Nat) : Nat :=
  if done = limit then 1 else min (limit - done) 4096

def accepts (limit done count : Nat) : Prop :=
  0 < count ∧ count ≤ request limit done ∧ done + count ≤ limit

theorem buffer_fits (limit done : Nat) (valid : done < limit) :
    0 < request limit done ∧ request limit done ≤ min limit 4096 ∧
    done + request limit done ≤ limit := by
  unfold request
  split <;> omega

theorem probe (limit count : Nat) :
    request limit limit = 1 ∧ ¬accepts limit limit count := by
  constructor
  · simp [request]
  · intro h
    unfold accepts at h
    omega

-- Byte i of this response belongs in slot done+i, below the first element.
-- The loop must read a byte in the scratch buffer and write a reserved slot.
theorem slot_fits (limit done count i : Nat)
    (ok : accepts limit done count) (inChunk : i < count) :
    i < min limit 4096 ∧ done ≤ done + i ∧ done + i < limit := by
  unfold accepts request at ok
  split at ok <;> omega

-- The emitter has count in RAX and done+count in TRANSFER. Its scaled
-- x86-64 address uses the wrapping difference, then steps down by 8 per byte.
def address (first count total i : BitVec 64) : BitVec 64 :=
  first + (count - total) * 8 - i * 8

theorem same_address (first done count i : BitVec 64) :
    address first count (done + count) i = first - (done + i) * 8 := by
  unfold address
  grind

end FileRead

#print axioms FileRead.buffer_fits
#print axioms FileRead.probe
#print axioms FileRead.slot_fits
#print axioms FileRead.same_address
