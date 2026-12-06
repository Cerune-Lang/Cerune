use super::*;

// The request and its strings stay live during the call. Only the descriptor
// arrays and compact BLOB buffers belong to the generated SQLite caller.
pub(super) fn append(o: &mut NativeProgram, f: &Fields<'_>) {
    let name = f.name("pack");
    let alloc_error = format!(".L{name}_allocation");
    start(o, &name, 296, 2);
    // Arguments: request, native call. Temporary slots hold owners, indices and ABI record pointers.
    const REQUEST: i128 = 128;
    const CALL: i128 = 136;
    const BATCH: i128 = 144;
    const N: i128 = 152;
    const SQL: i128 = 160;
    const I: i128 = 168;
    const STMT: i128 = 176;
    const ABI_STMT: i128 = 184;
    const PARAMS: i128 = 192;
    const COUNT: i128 = 200;
    const CELLS: i128 = 208;
    const J: i128 = 216;
    const VAL: i128 = 224;
    const CELL: i128 = 232;
    const WORD: i128 = 240;
    const LEN: i128 = 248;
    const BYTES: i128 = 256;
    const K: i128 = 264;
    const B: i128 = 272;
    load(o, REQUEST, f.offset(f.request, "statements"), BATCH);
    load(o, REQUEST, f.offset(f.request, "finish"), WORD);
    store(o, CALL, 24, slot(WORD));
    call(o, "cerune_array_length", &[slot(BATCH)]);
    mov(o, r64(0), slot(N));
    store(o, CALL, 16, slot(N));
    let allocate = |o: &mut NativeProgram, n: i128, stride: i128, dest: i128| {
        let done = format!(".Ldb_alloc_done_{}", o.program.entries.len());
        mov(o, imm(0), slot(dest));
        compare(o, slot(n), 0);
        jump(o, Opcode::JumpE, &done);
        call(o, "calloc", &[slot(n), imm(stride)]);
        test(o);
        jump(o, Opcode::JumpE, &alloc_error);
        mov(o, r64(0), slot(dest));
        o.label(&done);
    };
    allocate(o, N, 32, SQL);
    store(o, CALL, 8, slot(SQL));
    each(o, I, N, |o| {
        array_element(o, BATCH, I, STMT);
        index_address(o, SQL, I, 32, ABI_STMT);
        load(o, STMT, f.offset(f.statement, "sql"), WORD);
        load(o, WORD, 0, LEN);
        o.emit(Opcode::Add64, [imm(8), slot(WORD)]);
        store(o, ABI_STMT, 0, slot(WORD));
        store(o, ABI_STMT, 8, slot(LEN));
        load(o, STMT, f.offset(f.statement, "parameters"), PARAMS);
        call(o, "cerune_array_length", &[slot(PARAMS)]);
        mov(o, r64(0), slot(COUNT));
        allocate(o, COUNT, 40, CELLS);
        store(o, ABI_STMT, 16, slot(CELLS));
        store(o, ABI_STMT, 24, slot(COUNT));
        each(o, J, COUNT, |o| {
            array_element(o, PARAMS, J, VAL);
            index_address(o, CELLS, J, 40, CELL);
            load(o, VAL, f.offset(f.value, "$tag"), WORD);
            store(o, CELL, 0, slot(WORD));
            for (tag, field, offset) in [
                (1, "$Integer$value", 8),
                (2, "$Real$value", 16),
                (3, "$Text$value", 24),
                (4, "$Blob$value", 24),
            ] {
                let next = format!(".L{name}_after_{tag}");
                compare(o, slot(WORD), tag);
                jump(o, Opcode::JumpNe, &next);
                load(o, VAL, f.offset(f.value, field), B);
                if tag < 3 {
                    store(o, CELL, offset, slot(B));
                } else if tag == 3 {
                    load(o, B, 0, LEN);
                    o.emit(Opcode::Add64, [imm(8), slot(B)]);
                    store(o, CELL, 24, slot(B));
                    store(o, CELL, 32, slot(LEN));
                } else {
                    call(o, "cerune_array_length", &[slot(B)]);
                    mov(o, r64(0), slot(LEN));
                    allocate(o, LEN, 1, BYTES);
                    store(o, CELL, 24, slot(BYTES));
                    store(o, CELL, 32, slot(LEN));
                    each(o, K, LEN, |o| {
                        array_element(o, B, K, VAL);
                        mov(o, slot(VAL), r64(10));
                        mov(o, address(10, None, 0), r64(0));
                        mov(o, slot(BYTES), r64(10));
                        o.emit(Opcode::Add64, [slot(K), r64(10)]);
                        o.emit(Opcode::Mov8, [r8(0), address(10, None, 0)]);
                    });
                }
                o.label(&next);
            }
        });
    });
    mov(o, imm(0), r64(0));
    finish(o, 296);
    o.label(&alloc_error);
    mov(o, imm(3), r64(0));
    finish(o, 296);

    start(o, &f.name("free_params"), 296, 1);
    load(o, REQUEST, 8, SQL);
    load(o, REQUEST, 16, N);
    each(o, I, N, |o| {
        index_address(o, SQL, I, 32, ABI_STMT);
        load(o, ABI_STMT, 16, CELLS);
        load(o, ABI_STMT, 24, COUNT);
        each(o, J, COUNT, |o| {
            index_address(o, CELLS, J, 40, CELL);
            load(o, CELL, 0, WORD);
            compare(o, slot(WORD), 4);
            let next = format!(".L{name}_free_next");
            jump(o, Opcode::JumpNe, &next);
            load(o, CELL, 24, BYTES);
            call(o, "free", &[slot(BYTES)]);
            o.label(&next);
        });
        call(o, "free", &[slot(CELLS)]);
    });
    call(o, "free", &[slot(SQL)]);
    finish(o, 296);
}
