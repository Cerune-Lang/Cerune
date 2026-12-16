namespace CeruneProof

open Lean Elab Term in
scoped elab "ceru8% " n:num : term => do
  if n.getNat ≥ 256 then
    throwErrorAt n "Cerune u8 literal out of range (0..255)"
  elabTerm (← `((⟨$n, by decide⟩ : Fin 256))) none

theorem literal_success : generated (ceru8% 254).val = .ok 255 :=
  increment_exact (ceru8% 254) (by decide)

theorem literal_overflow :
    generated (ceru8% 255).val = .error (.integerOverflow rootOrigin) :=
  overflow_detected

example : ceru8% 0 = (⟨0, by decide⟩ : Fin 256) := rfl
example : ceru8% 254 = (⟨254, by decide⟩ : Fin 256) := rfl
example : ceru8% 255 = (⟨255, by decide⟩ : Fin 256) := rfl

/--
@ +1:14...17
error: Cerune u8 literal out of range (0..255)
-/
#guard_msgs (positions := true) in
#check ceru8% 256

#print axioms literal_success
#print axioms literal_overflow

end CeruneProof
