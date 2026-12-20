import Std

namespace ObjectTables

-- ELF64 reserves row zero. A relocation names row i + 1, while
-- sh_info gives the first row outside the local symbols.
theorem elfRows (count locals i : Nat)
    (hi : i < count) (hl : locals ≤ count)
    (rows : count ≤ 4294967295) (info : locals < 4294967295) :
    (0 < i + 1 ∧ i + 1 ≤ 4294967295) ∧
    (locals + 1 ≤ count + 1 ∧ locals + 1 ≤ 4294967295) ∧
    (i < locals ↔ i + 1 < locals + 1) ∧
    (i + 1) * 24 + 24 ≤ (count + 1) * 24 := by omega

-- COFF uses 18 bytes per symbol. The following string table starts
-- with its own four-byte length, even if all names fit in the rows.
theorem coffRows (start count i strings : Nat) (hi : i < count)
    (size : start + 18 * count + 4 + strings ≤ 4294967295) :
    count ≤ 4294967295 ∧
    start + 18 * i + 18 ≤ start + 18 * count ∧
    start + 18 * count + 4 ≤ 4294967295 ∧
    4 + strings ≤ 4294967295 := by omega

-- used and strings exclude the length field. Each long name includes a NUL.
theorem longName (start count strings used n : Nat)
    (name : used + n + 1 ≤ strings)
    (size : start + 18 * count + 4 + strings ≤ 4294967295) :
    4 + used ≤ 4294967295 ∧
    start + 18 * count + (4 + used) + n < 4294967295 := by omega

end ObjectTables

#print axioms ObjectTables.elfRows
#print axioms ObjectTables.coffRows
#print axioms ObjectTables.longName
