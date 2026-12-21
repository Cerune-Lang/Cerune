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

-- Model Element.fixed_items followed by the field multiplier in records::validate.
-- A dynamic field contributes one descriptor per fixed outer index. The inner
-- row is checked separately by leafCopies, even if the field is never read.
def inlineItems (outer items : Nat) : List (Option Nat) → Nat
  | [] => outer * items
  | some n :: ds => inlineItems (outer * n) items ds
  | none :: _ => outer

theorem descriptor_count (prefixDims : List Nat) (rest : List (Option Nat))
    (outer items : Nat) :
    inlineItems outer items (prefixDims.map some ++ none :: rest) = outer * prefixDims.prod := by
  induction prefixDims generalizing outer with
  | nil => simp [inlineItems]
  | cons n ds ih => simp [inlineItems, ih, Nat.mul_assoc]

-- One flag per field in declaration order. A nested value is handled by
-- its own manager, so the parent visits its field only once.
def managedFrom (start : Nat) : List Bool → List Nat
  | [] => []
  | b :: bs => (if b then [start] else []) ++ managedFrom (start + 1) bs

private theorem visits_from (bs : List Bool) (start i : Nat) :
    (managedFrom start bs).count i =
      if start ≤ i ∧ bs[i - start]? = some true then 1 else 0 := by
  induction bs generalizing start with
  | nil => simp [managedFrom]
  | cons b bs ih =>
    rw [managedFrom, List.count_append, ih]
    rcases Nat.lt_trichotomy i start with h | h | h
    · have h₁ : ¬start ≤ i := by omega
      have h₂ : ¬start + 1 ≤ i := by omega
      cases b <;> simp [h₁, h₂, Ne.symm (Nat.ne_of_lt h)]
    · subst i
      have later : ¬start + 1 ≤ start := by omega
      cases b <;> simp [later]
    · have diff : i - start = (i - (start + 1)) + 1 := by omega
      have h₁ : start + 1 ≤ i := by omega
      cases b <;> simp [diff, h₁, Nat.le_of_lt h, Nat.ne_of_lt h]

-- Model the sequence compared by Layout.check_visits in both loaders.
theorem visits_once (bs : List Bool) (i : Nat) :
    let retain := managedFrom 0 bs
    let release := retain.reverse
    let expected := if bs[i]? = some true then 1 else 0
    retain.count i = expected ∧ release.count i = expected := by
  simp [visits_from]

-- Each checked branch compares the same source tag with its own index.
-- Collect the writes in declaration order, including any repeated writes.
def dispatch (tag : Nat) (write : Nat → α) : Nat → List α
  | 0 => []
  | n + 1 => dispatch tag write n ++ (if tag = n then [write n] else [])

theorem dispatch_count (tag : Nat) (write : Nat → α) (size : Nat) :
    dispatch tag write size = if tag < size then [write tag] else [] := by
  induction size with
  | zero => simp [dispatch]
  | succ n ih =>
    rcases Nat.lt_trichotomy tag n with h | h | h
    · simp [dispatch, ih, h, Nat.ne_of_lt h, Nat.lt_succ_of_lt h]
    · subst tag
      simp [dispatch, ih]
    · have outside : ¬ tag < n + 1 := by omega
      simp [dispatch, ih, outside, Nat.not_lt_of_ge (Nat.le_of_lt h), Ne.symm (Nat.ne_of_lt h)]

-- For each field that needs ownership management, record the variant it
-- belongs to. Count transfers on the stack, which visits fields in reverse.
theorem copy_transfers (fields : List Nat) (tag size i : Nat) (valid : tag < size) :
    let transfer := fun t => (managedFrom 0 (fields.map (· == t))).reverse
    let writes := dispatch tag transfer size
    writes.length = 1 ∧
      writes.flatten.count i = if fields[i]? = some tag then 1 else 0 := by
  simp only [dispatch_count, valid, ite_true]
  simp [visits_from, List.getElem?_map]

end ImageFields

#print axioms ImageFields.count_expanded
#print axioms ImageFields.step_fits
#print axioms ImageFields.fixed_copies
#print axioms ImageFields.last_dynamic
#print axioms ImageFields.fixed_width
#print axioms ImageFields.first_dynamic
#print axioms ImageFields.descriptor_count
#print axioms ImageFields.visits_once
#print axioms ImageFields.dispatch_count
#print axioms ImageFields.copy_transfers
