import Std

-- Model the decision immediately after addq or subq, before a store.
namespace CheckedI64

abbrev Word := BitVec 64

def checked (n : Int) : Option Int :=
  if n ≥ 2 ^ 63 || n < -(2 ^ 63) then none else some n

def onNoOverflow (v : Word) (overflow : Bool) : Option Int :=
  if !overflow then some v.toInt else none

def addFlag (x y : Word) : Bool :=
  x.msb == y.msb && !((x + y).msb == x.msb)

def subFlag (x y : Word) : Bool :=
  (!x.msb && y.msb && (x - y).msb) || (x.msb && !y.msb && !(x - y).msb)

theorem add_correct (x y : Word) :
    onNoOverflow (x + y) (addFlag x y) = checked (x.toInt + y.toInt) := by
  have flag : addFlag x y = x.saddOverflow y := (BitVec.saddOverflow_eq x y).symm
  rw [flag]
  change _ = if x.saddOverflow y then none else some (x.toInt + y.toInt)
  by_cases h : x.saddOverflow y
  · simp [onNoOverflow, h]
  · rw [← BitVec.toInt_add_of_not_saddOverflow h]
    simp [onNoOverflow, h]

theorem sub_correct (x y : Word) :
    onNoOverflow (x - y) (subFlag x y) = checked (x.toInt - y.toInt) := by
  have flag : subFlag x y = x.ssubOverflow y := (BitVec.ssubOverflow_eq x y).symm
  rw [flag]
  change _ = if x.ssubOverflow y then none else some (x.toInt - y.toInt)
  by_cases h : x.ssubOverflow y
  · simp [onNoOverflow, h]
  · rw [← BitVec.toInt_sub_of_not_ssubOverflow h]
    simp [onNoOverflow, h]

end CheckedI64

#print axioms CheckedI64.add_correct
#print axioms CheckedI64.sub_correct
