use super::*;
use crate::runtime::db::{Code, Permission, Phase};

// Copy SQLite's contiguous bytes directly into an ordinary Native string owner.
// Its reference count and live byte charge use the same list as concatenation.
pub(super) fn strings(o: &mut NativeProgram) {
    start(o, "cerune_db_string", 184, 2);
    compare(o, slot(136), 0);
    jump(o, Opcode::JumpE, ".Ldb_string_empty");
    mov(o, slot(136), r64(0));
    let max = local(o, ".Lcerune_heap_max");
    o.emit(Opcode::Cmp64, [max, r64(0)]);
    jump(o, Opcode::JumpA, ".Ldb_string_size");
    let limit = local(o, ".Lcerune_heap_limit");
    mov(o, limit, r64(10));
    let live = local(o, ".Lcerune_heap_live");
    o.emit(Opcode::Sub64, [live, r64(10)]);
    o.emit(Opcode::Cmp64, [r64(10), r64(0)]);
    jump(o, Opcode::JumpA, ".Ldb_string_limit");
    o.emit(Opcode::Add64, [imm(24), r64(0)]);
    mov(o, r64(0), slot(144));
    call(o, "malloc", &[slot(144)]);
    test(o);
    jump(o, Opcode::JumpE, ".Ldb_string_alloc");
    mov(o, r64(0), slot(144));
    let head = local(o, ".Lcerune_heap_head");
    store(o, 144, 0, head);
    store(o, 144, 8, imm(1));
    store(o, 144, 16, slot(136));
    mov(o, slot(144), r64(0));
    o.emit(Opcode::Add64, [imm(24), r64(0)]);
    mov(o, r64(0), slot(152));
    call(o, "memcpy", &[slot(152), slot(128), slot(136)]);
    let head = local(o, ".Lcerune_heap_head");
    copy(o, slot(144), head);
    mov(o, slot(136), r64(0));
    let live = local(o, ".Lcerune_heap_live");
    o.emit(Opcode::Add64, [r64(0), live]);
    mov(o, slot(144), r64(0));
    o.emit(Opcode::Add64, [imm(16), r64(0)]);
    mov(o, imm(0), r64(2));
    finish(o, 184);
    o.label(".Ldb_string_empty");
    let empty = local(o, ".Lcerune_heap_empty");
    o.emit(Opcode::Lea64, [empty, r64(0)]);
    mov(o, imm(0), r64(2));
    finish(o, 184);
    for (name, status) in [("size", 1), ("limit", 2), ("alloc", 3)] {
        o.label(&format!(".Ldb_string_{name}"));
        mov(o, imm(0), r64(0));
        mov(o, imm(status), r64(2));
        finish(o, 184);
    }

    // SQL failure labels are static strings. Reading a failure never consumes the guest string budget.
    let labels: std::collections::BTreeSet<_> = Phase::LABELS
        .iter()
        .chain(Code::LABELS)
        .chain(Permission::LABELS)
        .copied()
        .collect();
    o.push(EntryKind::Section(Section::ReadOnlyData));
    for (i, s) in labels.iter().enumerate() {
        o.push(EntryKind::Align(3));
        o.label(&format!(".Ldb_label_{i}"));
        o.push(EntryKind::Data64(s.len() as u64));
        o.push(EntryKind::Data(s.as_bytes().to_vec()));
    }
    o.push(EntryKind::Section(Section::Text));
    start(o, "cerune_db_label", 152, 2);
    compare(o, slot(136), 0);
    jump(o, Opcode::JumpNe, ".Ldb_label_search");
    let empty = local(o, ".Lcerune_heap_empty");
    o.emit(Opcode::Lea64, [empty, r64(0)]);
    finish(o, 152);
    o.label(".Ldb_label_search");
    for (i, s) in labels.iter().enumerate() {
        let next = format!(".Ldb_label_next_{i}");
        compare(o, slot(136), s.len() as i128);
        jump(o, Opcode::JumpNe, &next);
        let data = local(o, &format!(".Ldb_label_{i}"));
        o.emit(Opcode::Lea64, [data, r64(0)]);
        o.emit(Opcode::Add64, [imm(8), r64(0)]);
        mov(o, r64(0), slot(144));
        call(o, "memcmp", &[slot(128), slot(144), slot(136)]);
        o.emit(Opcode::Test32, [r32(0), r32(0)]);
        jump(o, Opcode::JumpNe, &next);
        mov(o, slot(144), r64(0));
        o.emit(Opcode::Sub64, [imm(8), r64(0)]);
        finish(o, 152);
        o.label(&next);
    }
    o.emit(Opcode::Undefined, []);
}

fn width(f: &Fields<'_>, id: TypeId) -> i128 {
    // The validated Row, StatementResult and Value have scalar, string and array fields.
    f.types[id.0]
        .fields
        .iter()
        .map(|(_, _, t)| match t {
            Type::String | Type::DynamicArray { .. } => 16,
            _ => 8,
        })
        .sum()
}
fn alloc(o: &mut NativeProgram, f: &Fields<'_>, ty: TypeId, n: i128, dest: i128, fail: &str) {
    call(
        o,
        "cerune_array_allocate",
        &[
            slot(n),
            imm(width(f, ty)),
            imm((f.layouts[ty.0].slots * 8) as i128),
        ],
    );
    mov(o, r64(0), slot(dest));
    compare(o, r64(2), 0);
    jump(o, Opcode::JumpNe, fail);
}
fn initialized(o: &mut NativeProgram, owner: i128, n: i128) {
    let done = format!(".Ldb_initialized_{}", o.program.entries.len());
    compare(o, slot(owner), 0);
    jump(o, Opcode::JumpE, &done);
    store(o, owner, 32, slot(n));
    o.label(&done);
}
pub(super) fn append(o: &mut NativeProgram, f: &Fields<'_>) {
    const STATE: i128 = 128;
    const INDEX: i128 = 136;
    const HOST_ROWS: i128 = 144;
    const N: i128 = 152;
    const ROWS: i128 = 160;
    const I: i128 = 168;
    const ROW: i128 = 176;
    const HOST_ROW: i128 = 184;
    const COLS: i128 = 192;
    const HOST_CELLS: i128 = 200;
    const CELLS: i128 = 208;
    const J: i128 = 216;
    const CELL: i128 = 224;
    const HOST_CELL: i128 = 232;
    const TAG: i128 = 240;
    const DATA: i128 = 248;
    const LEN: i128 = 256;
    const BLOB: i128 = 264;
    const K: i128 = 272;
    const BYTE: i128 = 280;
    const WORD: i128 = 288;
    const PENDING: i128 = 296;
    const POINTER: i128 = 304;
    let name = f.name("rows");
    let fail = format!(".L{name}_failed");
    let done = format!(".L{name}_done");
    start(o, &name, 328, 4);
    alloc(o, f, f.row, N, ROWS, &fail);
    each(o, I, N, |o| {
        array_element(o, ROWS, I, ROW);
        index_address(o, HOST_ROWS, I, 16, HOST_ROW);
        load(o, HOST_ROW, 0, HOST_CELLS);
        load(o, HOST_ROW, 8, COLS);
        alloc(o, f, f.value, COLS, CELLS, &fail);
        store(o, ROW, f.offset(f.row, "cells"), slot(CELLS));
        each(o, J, COLS, |o| {
            array_element(o, CELLS, J, CELL);
            index_address(o, HOST_CELLS, J, 40, HOST_CELL);
            mov(o, slot(HOST_CELL), r64(10));
            o.emit(Opcode::Mov32, [address(10, None, 0), r32(0)]);
            mov(o, r64(0), slot(TAG));
            store(o, CELL, f.offset(f.value, "$tag"), slot(TAG));
            for (src, field) in [(8, "$Integer$value"), (16, "$Real$value")] {
                load(o, HOST_CELL, src, WORD);
                store(o, CELL, f.offset(f.value, field), slot(WORD));
            }
            symbol_address(o, ".Lcerune_heap_empty", WORD);
            store(o, CELL, f.offset(f.value, "$Text$value"), slot(WORD));
            store(o, CELL, f.offset(f.value, "$Blob$value"), imm(0));
            load(o, HOST_CELL, 24, DATA);
            load(o, HOST_CELL, 32, LEN);
            let blob = format!(".L{name}_blob");
            let next = format!(".L{name}_next_cell");
            compare(o, slot(TAG), 3);
            jump(o, Opcode::JumpNe, &blob);
            call(o, "cerune_db_string", &[slot(DATA), slot(LEN)]);
            compare(o, r64(2), 0);
            jump(o, Opcode::JumpNe, &fail);
            mov(o, r64(0), slot(WORD));
            store(o, CELL, f.offset(f.value, "$Text$value"), slot(WORD));
            jump(o, Opcode::Jump, &next);
            o.label(&blob);
            compare(o, slot(TAG), 4);
            jump(o, Opcode::JumpNe, &next);
            call(o, "cerune_array_allocate", &[slot(LEN), imm(8), imm(8)]);
            compare(o, r64(2), 0);
            jump(o, Opcode::JumpNe, &fail);
            mov(o, r64(0), slot(BLOB));
            store(o, CELL, f.offset(f.value, "$Blob$value"), slot(BLOB));
            each(o, K, LEN, |o| {
                array_element(o, BLOB, K, BYTE);
                mov(o, slot(DATA), r64(10));
                o.emit(Opcode::Add64, [slot(K), r64(10)]);
                o.emit(Opcode::ZeroExtend8To32, [address(10, None, 0), r32(0)]);
                mov(o, slot(BYTE), r64(10));
                mov(o, r64(0), address(10, None, 0));
            });
            initialized(o, BLOB, LEN);
            o.label(&next);
        });
        initialized(o, CELLS, COLS);
    });
    initialized(o, ROWS, N);
    load(o, STATE, 0, PENDING);
    index_address(o, PENDING, INDEX, 8, POINTER);
    store(o, POINTER, 0, slot(ROWS));
    mov(o, slot(INDEX), r64(0));
    o.emit(Opcode::Add64, [imm(1), r64(0)]);
    mov(o, r64(0), slot(WORD));
    store(o, STATE, 16, slot(WORD));
    load(o, STATE, 8, N);
    mov(o, slot(WORD), r64(0));
    o.emit(Opcode::Cmp64, [slot(N), r64(0)]);
    jump(o, Opcode::JumpNe, &done);
    call(o, &f.name("finish"), &[slot(STATE)]);
    compare(o, r64(2), 0);
    jump(o, Opcode::JumpNe, &fail);
    o.label(&done);
    mov(o, imm(0), r64(0));
    finish(o, 328);
    o.label(&fail);
    mov(o, r64(2), slot(WORD));
    store(o, STATE, 32, slot(WORD));
    mov(o, imm(1), r64(0));
    let returned = format!(".L{name}_return");
    compare(o, r64(2), 3);
    jump(o, Opcode::JumpNe, &returned);
    mov(o, imm(2), r64(0));
    o.label(&returned);
    finish(o, 328);

    let failed = format!(".L{name}_finish_failed");
    start(o, &f.name("finish"), 328, 1);
    load(o, STATE, 16, N);
    alloc(o, f, f.result, N, ROWS, &failed);
    load(o, STATE, 0, PENDING);
    each(o, I, N, |o| {
        array_element(o, ROWS, I, ROW);
        index_address(o, PENDING, I, 8, POINTER);
        load(o, POINTER, 0, WORD);
        store(o, ROW, f.offset(f.result, "rows"), slot(WORD));
    });
    initialized(o, ROWS, N);
    store(o, STATE, 24, slot(ROWS));
    mov(o, imm(0), r64(2));
    o.label(&failed);
    finish(o, 328);
}
