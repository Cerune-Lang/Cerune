namespace CeruneProof
set_option maxRecDepth 32768 in
set_option maxHeartbeats 8000000 in
theorem fold_preserves_ssa : ∀ (x : Fin 256),
  evalSsa beforeFold ssaFuel x.val = evalSsa ssaReference ssaFuel x.val := by decide

def foldedExpected (x : Nat) : Result :=
  if x < 128 then .ok (x + 20) else .error (.integerOverflow foldFailureOrigin)

set_option maxRecDepth 32768 in
set_option maxHeartbeats 8000000 in
theorem folded_result : ∀ (x : Fin 256),
  evalSsa ssaReference ssaFuel x.val = .completed (foldedExpected x.val) := by decide

theorem before_fold_completed (x : Fin 256) :
    evalSsa beforeFold ssaFuel x.val = .completed (foldedExpected x.val) :=
  (fold_preserves_ssa x).trans (folded_result x)

#print axioms fold_preserves_ssa
#print axioms folded_result
#print axioms before_fold_completed
end CeruneProof
