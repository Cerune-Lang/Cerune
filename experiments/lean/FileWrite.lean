import Std

namespace FileWrite

-- For one call of Write::write or file_write_v1, record (transferred, progress_known).
-- A zero reply keeps the count and stops with zero-progress in the runtime.
def progress (done requested reply : Nat) : Nat × Bool :=
  if reply ≤ requested then (done + reply, true) else (done, false)

def chunk (payload : List UInt8) (done requested : Nat) : List UInt8 :=
  (payload.drop done).take requested

-- A positive valid reply advances exactly over the accepted prefix.
theorem accepted (payload : List UInt8) (done requested reply : Nat)
    (fits : done + requested ≤ payload.length) (positive : 0 < reply)
    (valid : reply ≤ requested) :
    let next := progress done requested reply
    next.2 = true ∧ done < next.1 ∧ next.1 ≤ payload.length ∧
    payload.take done ++ (chunk payload done requested).take reply = payload.take next.1 := by
  simp only [progress, valid, ↓reduceIte, chunk, List.take_take, Nat.min_eq_left valid]
  refine ⟨True.intro, ?_, ?_, ?_⟩
  · omega
  · omega
  · exact List.take_add.symm

-- On an impossible reply both hosts give the same report, even when
-- one stored none of this request and the other stored it all.
theorem unconfirmed (payload : List UInt8) (done requested reply : Nat)
    (fits : done + requested ≤ payload.length) (positive : 0 < requested)
    (invalid : requested < reply) :
    progress done requested reply = (done, false) ∧
    payload.take done ≠ payload.take done ++ chunk payload done requested := by
  constructor
  · simp [progress, Nat.not_le.mpr invalid]
  · intro equal
    have sizes := congrArg List.length equal
    simp only [chunk, List.length_append, List.length_take, List.length_drop] at sizes
    omega

end FileWrite

#print axioms FileWrite.accepted
#print axioms FileWrite.unconfirmed
