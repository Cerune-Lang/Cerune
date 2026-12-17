import Std

-- Bit positions follow Initialized in src/ir/image/machine/verify.rs.
namespace ImageSlots

abbrev Slot := Fin 256
abbrev Word := Fin 4
abbrev State := Word → BitVec 64

def word (i : Slot) : Word := ⟨i.val / 64, by omega⟩
def bit (i : Slot) : Nat := i.val % 64

def read (s : State) (i : Slot) : Bool := (s (word i)).getLsbD (bit i)

def insert (s : State) (i : Slot) : State := fun w =>
  if w = word i then s w ||| ((1 : BitVec 64) <<< bit i) else s w

def join (s t : State) : State := fun w => s w &&& t w

theorem read_empty (i : Slot) : read (fun _ => 0) i = false := by
  simp [read]

theorem read_insert (s : State) (i j : Slot) :
    read (insert s i) j = (read s j || decide (i = j)) := by
  by_cases h : word j = word i
  · have same : j.val / 64 = i.val / 64 := congrArg Fin.val h
    have bound : bit j < 64 := Nat.mod_lt _ (by decide)
    simp only [read, insert, h, ↓reduceIte, BitVec.getLsbD_or, BitVec.getLsbD_shiftLeft,
      decide_eq_true bound, Bool.true_and]
    by_cases less : bit j < bit i
    · have ne : i ≠ j := by intro e; subst i; exact Nat.lt_irrefl _ less
      simp [less, ne]
    · have iff_eq : bit j - bit i = 0 ↔ i = j := by
        rw [Fin.ext_iff]
        unfold bit at *
        omega
      simp [less, iff_eq]
  · have ne : i ≠ j := by intro e; subst i; exact h rfl
    simp [read, insert, h, ne]

theorem read_join (s t : State) (i : Slot) :
    read (join s t) i = (read s i && read t i) := by
  simp [read, join]

end ImageSlots

#print axioms ImageSlots.read_empty
#print axioms ImageSlots.read_insert
#print axioms ImageSlots.read_join
