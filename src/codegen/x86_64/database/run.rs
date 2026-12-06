use super::*;
use crate::runtime::FailureCode;

pub(super) fn support(o: &mut NativeProgram, m: &Module) {
    o.push(EntryKind::Section(Section::ReadOnlyData));
    for (n, text) in [
        ("missing", "db.run requires an explicit database connection"),
        ("invalid", "invalid database operation"),
        ("size", FailureCode::AllocationSizeOverflow.name()),
        ("limit", FailureCode::AllocationLimitExceeded.name()),
        ("allocation", FailureCode::AllocationFailed.name()),
        ("runtime_format", "cerune: runtime-v1 code=%s%s"),
        ("format", "cerune: %s%s"),
    ] {
        o.label(&format!(".Ldb_{n}"));
        o.push(EntryKind::CString(text.into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (i, origin) in m
        .functions
        .iter()
        .flat_map(|f| f.instructions.iter().zip(&f.origins))
        .chain(m.instructions.iter().zip(&m.origins))
    {
        if !matches!(
            i,
            Instruction::Call { .. } | Instruction::DatabaseRun { .. }
        ) {
            continue;
        }
        if let Some(name) = site_name(*origin)
            && seen.insert(name.clone())
        {
            let Origin::Source { node_id, span } = origin else {
                unreachable!()
            };
            o.push(EntryKind::Align(3));
            o.label(&name);
            for word in [
                node_id.0,
                span.source_id().index(),
                span.start(),
                span.end(),
            ] {
                o.push(EntryKind::Data64(word as u64));
            }
            o.push(EntryKind::CString(format!(
                " node={}{} bytes={}..{}\n",
                node_id.0,
                span.source_id().record_field(),
                span.start(),
                span.end()
            )));
        }
    }
    o.push(EntryKind::Section(Section::Text));
    start(o, "cerune_db_fail", 744, 2);
    // Parameters are the status and immutable caller site. Status 4/5 are connection/ABI diagnostics.
    o.emit(Opcode::Add64, [imm(32), slot(136)]);
    symbol_address(o, ".Ldb_runtime_format", 152);
    for (code, n) in [
        (1, "size"),
        (2, "limit"),
        (3, "allocation"),
        (4, "missing"),
        (5, "invalid"),
    ] {
        let next = format!(".Ldb_failure_after_{n}");
        compare(o, slot(128), code);
        jump(o, Opcode::JumpNe, &next);
        symbol_address(o, &format!(".Ldb_{n}"), 144);
        if code >= 4 {
            symbol_address(o, ".Ldb_format", 152);
        } else if o.trace_rows.is_some() {
            call(o, "cerune_trace_v1_stop", &[slot(144), slot(136)]);
        }
        jump(o, Opcode::Jump, ".Ldb_failure_print");
        o.label(&next);
    }
    o.emit(Opcode::Undefined, []);
    o.label(".Ldb_failure_print");
    call(o, "fflush", &[imm(0)]);
    ptr(o, 192, 160);
    call(
        o,
        "snprintf",
        &[slot(160), imm(512), slot(152), slot(144), slot(136)],
    );
    o.emit(Opcode::Test32, [r32(0), r32(0)]);
    jump(o, Opcode::JumpLe, ".Ldb_failure_exit");
    compare(o, r64(0), 512);
    jump(o, Opcode::JumpB, ".Ldb_failure_count");
    mov(o, imm(511), r64(0));
    o.label(".Ldb_failure_count");
    mov(o, r64(0), slot(168));
    call(
        o,
        if linux(o) { "write" } else { "_write" },
        &[imm(2), slot(160), slot(168)],
    );
    o.label(".Ldb_failure_exit");
    call(o, "_Exit", &[imm(1)]);
    o.emit(Opcode::Undefined, []);
}

pub(super) fn append(o: &mut NativeProgram, f: &Fields<'_>) {
    let name = f.name("run");
    start(o, &name, 536, 3);
    const REQ: i128 = 128;
    const OUT: i128 = 136;
    const SITE: i128 = 144;
    const CALL: i128 = 160;
    const STATE: i128 = 224;
    const REPORT: i128 = 264;
    const CALL_PTR: i128 = 424;
    const STATE_PTR: i128 = 432;
    const WORD: i128 = 440;
    const STATUS: i128 = 448;
    for n in (STATE..STATE + 40).step_by(8) {
        mov(o, imm(0), slot(n));
    }
    let ctx = local(o, "cerune_db_context_value");
    copy(o, ctx, slot(CALL));
    compare(o, slot(CALL), 0);
    let ready = format!(".L{name}_configured");
    jump(o, Opcode::JumpNe, &ready);
    call(o, "cerune_db_fail", &[imm(4), slot(SITE)]);
    o.label(&ready);
    ptr(o, CALL, CALL_PTR);
    ptr(o, STATE, STATE_PTR);
    ptr(o, REPORT, CALL + 56);
    copy(o, slot(SITE), slot(CALL + 32));
    copy(o, slot(STATE_PTR), slot(CALL + 40));
    symbol_address(o, &f.name("rows"), CALL + 48);
    call(o, &f.name("pack"), &[slot(REQ), slot(CALL_PTR)]);
    test(o);
    let allocation = format!(".L{name}_allocation");
    jump(o, Opcode::JumpNe, &allocation);
    copy(o, slot(CALL + 16), slot(STATE + 8));
    compare(o, slot(STATE + 8), 0);
    let run = format!(".L{name}_invoke");
    jump(o, Opcode::JumpE, &run);
    call(o, "calloc", &[slot(STATE + 8), imm(8)]);
    test(o);
    jump(o, Opcode::JumpE, &allocation);
    mov(o, r64(0), slot(STATE));
    o.label(&run);
    call(o, "cerune_native_db_run", &[slot(CALL_PTR)]);
    mov(o, r64(0), slot(STATUS));
    call(o, &f.name("free_params"), &[slot(CALL_PTR)]);
    compare(o, slot(STATUS), 2);
    jump(o, Opcode::JumpE, &allocation);
    compare(o, slot(STATUS), 0);
    let converted = format!(".L{name}_converted");
    jump(o, Opcode::JumpE, &converted);
    call(o, "cerune_db_fail", &[imm(5), slot(SITE)]);
    o.label(&allocation);
    call(o, "cerune_db_fail", &[imm(3), slot(SITE)]);
    o.label(&converted);
    let failed = format!(".L{name}_guest_failed");
    compare(o, slot(STATE + 32), 0);
    jump(o, Opcode::JumpNe, &failed);
    let outcome = format!(".L{name}_outcome");
    mov(o, slot(STATE + 16), r64(0));
    o.emit(Opcode::Cmp64, [slot(STATE + 8), r64(0)]);
    jump(o, Opcode::JumpE, &outcome);
    call(o, &f.name("finish"), &[slot(STATE_PTR)]);
    mov(o, r64(2), slot(STATE + 32));
    compare(o, r64(2), 0);
    jump(o, Opcode::JumpE, &outcome);
    o.label(&failed);
    call(o, "cerune_db_fail", &[slot(STATE + 32), slot(SITE)]);
    o.label(&outcome);
    call(o, "free", &[slot(STATE)]);
    o.emit(Opcode::Mov32, [slot(REPORT), r32(0)]);
    mov(o, r64(0), slot(WORD));
    store(o, OUT, f.offset(f.outcome, "transaction"), slot(WORD));
    store(o, OUT, f.offset(f.outcome, "results"), slot(STATE + 24));
    for (n, src) in [("failure", REPORT + 8), ("rollback_failure", REPORT + 80)] {
        let base = f.offset(f.outcome, n);
        o.emit(Opcode::Mov32, [slot(src), r32(0)]);
        mov(o, r64(0), slot(WORD));
        store(o, OUT, base + f.offset(f.failure, "present"), slot(WORD));
        for (field, off) in [("phase", 8), ("reason", 24), ("denied", 40)] {
            call(
                o,
                "cerune_db_label",
                &[slot(src + off), slot(src + off + 8)],
            );
            mov(o, r64(0), slot(WORD));
            store(o, OUT, base + f.offset(f.failure, field), slot(WORD));
        }
        for (field, off) in [("statement_index", 56), ("sqlite_code", 64)] {
            store(o, OUT, base + f.offset(f.failure, field), slot(src + off));
        }
    }
    finish(o, 536);
}
