import Std

-- Model the arithmetic checks that protect an i64 result before a store.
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

-- A signed 64 × 64 product fits in 128 bits. Test both limits before
-- interpreting the low 64 bits as the result of imul.
def mulFlag (x y : Word) : Bool :=
  let product := x.signExtend 128 * y.signExtend 128
  ((BitVec.intMax 64).signExtend 128).slt product ||
    product.slt ((BitVec.intMin 64).signExtend 128)

theorem mul_correct (x y : Word) :
    onNoOverflow (x * y) (mulFlag x y) = checked (x.toInt * y.toInt) := by
  have flag : mulFlag x y = x.smulOverflow y := by
    rw [BitVec.smulOverflow_eq]
    rfl
  rw [flag]
  change _ = if x.smulOverflow y then none else some (x.toInt * y.toInt)
  by_cases h : x.smulOverflow y
  · simp [onNoOverflow, h]
  · rw [← BitVec.toInt_mul_of_not_smulOverflow h]
    simp [onNoOverflow, h]

private theorem fits (x : Word) : checked x.toInt = some x.toInt := by
  have lo : -(2 ^ 63 : Int) ≤ x.toInt := BitVec.le_toInt x
  have hi : x.toInt < (2 ^ 63 : Int) := BitVec.toInt_lt
  simp [checked]
  exact ⟨hi, lo⟩

def negFlag (x : Word) : Bool := x == BitVec.intMin 64

theorem neg_correct (x : Word) :
    onNoOverflow (-x) (negFlag x) = checked (-x.toInt) := by
  by_cases h : x = BitVec.intMin 64
  · subst x
    decide
  · rw [← BitVec.toInt_neg_of_ne_intMin h, fits]
    simp [onNoOverflow, negFlag, h]

inductive Division where
  | byZero
  | overflow
  | value (n : Int)
  deriving DecidableEq

-- The specification uses truncation toward zero, including negative quotients.
def quotient (n d : Int) : Division :=
  if d = 0 then .byZero
  else match checked (n.tdiv d) with
    | some v => .value v
    | none => .overflow

def guardedDivide (x y : Word) : Division :=
  if y = 0#64 then .byZero
  else if x = BitVec.intMin 64 ∧ y = -1#64 then .overflow
  else .value (x.sdiv y).toInt

theorem div_correct (x y : Word) :
    guardedDivide x y = quotient x.toInt y.toInt := by
  by_cases zero : y = 0#64
  · subst y
    simp [guardedDivide, quotient]
  have nz : y.toInt ≠ 0 := fun h => zero (BitVec.toInt_inj.mp (h.trans BitVec.toInt_zero.symm))
  by_cases bad : x = BitVec.intMin 64 ∧ y = -1#64
  · rcases bad with ⟨rfl, rfl⟩
    decide
  have safe : x ≠ BitVec.intMin 64 ∨ y ≠ -1#64 := by
    by_cases h : x = BitVec.intMin 64
    · exact .inr fun hy => bad ⟨h, hy⟩
    · exact .inl h
  simp only [guardedDivide, zero, bad, quotient, nz, ite_false]
  rw [← BitVec.toInt_sdiv_of_ne_or_ne x y safe, fits]

end CheckedI64

#print axioms CheckedI64.add_correct
#print axioms CheckedI64.sub_correct
#print axioms CheckedI64.mul_correct
#print axioms CheckedI64.neg_correct
#print axioms CheckedI64.div_correct
