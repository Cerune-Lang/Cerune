//! SQL の引数と返却行を非公開の Wasm メモリから値単位で渡します。
use super::{
    host_values::{path, size},
    ir::Module,
    trace::WatText,
};
use crate::{
    ir::{self, Type},
    runtime::{
        FailureCode, RuntimeFailure,
        db::{Code, Permission, Phase},
    },
};
use std::fmt::Write;

pub(super) const IMPORT: &str = r#"  (import "cerune" "db_run_v1" (func $db_run_v1 (param i64 i64 i64 i64 i64 i32 funcref funcref) (result i32)))
  (import "cerune" "db_row_v1" (func $db_row_v1 (param i32 i64 i64 i64) (result i64)))
  (import "cerune" "db_outcome_v1" (func $db_outcome_v1 (param i32 i32) (result i64)))
"#;
pub(super) fn sites(out: &mut WatText) {
    let sites = out.take_db_sites();
    writeln!(
        out,
        "  (type $db_site_func (func (param i32) (result i64)))\n  (table {} funcref)",
        sites.len() + 1
    )
    .unwrap();
    out.push_str("  (elem (i32.const 1) func");
    for (index, _) in &sites {
        write!(out, " $db_site_{index}").unwrap();
    }
    out.push_str(")\n");
    for (index, site) in sites {
        writeln!(
            out,
            "  (func $db_site_{index} (type $db_site_func) (param $field i32) (result i64)"
        )
        .unwrap();
        for (field, value) in [
            site.node_id.0,
            site.span.source_id().index(),
            site.span.start(),
            site.span.end(),
        ]
        .into_iter()
        .enumerate()
        {
            writeln!(out,"    (if (i32.eq (local.get $field) (i32.const {field})) (then (return (i64.const {value}))))").unwrap();
        }
        for (i, code) in [
            FailureCode::AllocationSizeOverflow,
            FailureCode::AllocationLimitExceeded,
            FailureCode::AllocationFailed,
        ]
        .into_iter()
        .enumerate()
        {
            writeln!(
                out,
                "    (if (i32.eq (local.get $field) (i32.const {})) (then",
                4 + i
            )
            .unwrap();
            super::failure::emit(
                RuntimeFailure {
                    code,
                    node_id: site.node_id,
                    span: site.span,
                },
                "      ",
                out,
            );
            out.push_str("    ))\n");
        }
        let reason = format!(
            "cerune: db.run requires an explicit database connection node={}{} bytes={}..{}\n",
            site.node_id.0,
            site.span.source_id().record_field(),
            site.span.start(),
            site.span.end()
        );
        for b in reason.bytes() {
            writeln!(out, "    (call $write_error_byte (i32.const {b}))").unwrap();
        }
        out.push_str("    unreachable)\n");
    }
}
pub(super) fn support(m: &Module, out: &mut WatText) {
    out.push_str(include_str!("database/support.wat.inc"));
    for (kind, labels) in [
        ("phase", Phase::LABELS),
        ("reason", Code::LABELS),
        ("denied", Permission::LABELS),
    ] {
        writeln!(out,"  (func $db_{kind}_label (param $tag i64) (result i32)\n    (if (i64.eqz (local.get $tag)) (then (return (i32.const {}))))",m.string_heap_start-8).unwrap();
        for (i, label) in labels.iter().enumerate() {
            let address = m
                .strings
                .iter()
                .find(|(_, s)| s == label)
                .expect("interned label")
                .0;
            writeln!(out,"    (if (i64.eq (local.get $tag) (i64.const {})) (then (return (i32.const {address}))))",i+1).unwrap();
        }
        out.push_str("    unreachable)\n");
    }
}
pub(super) fn located(m: &Module, req: usize, ret: usize, name: &str, out: &mut WatText) {
    let element = |ty: Type| {
        let Type::DynamicArray { element } = ty else {
            unreachable!()
        };
        let Type::Named(id) = *element else {
            unreachable!()
        };
        id.0
    };
    let stmt = element(path(m, req, &["statements"]).1);
    let result = element(path(m, ret, &["results"]).1);
    let row = element(path(m, result, &["rows"]).1);
    let val = element(path(m, row, &["cells"]).1);
    let Type::Named(failure) = path(m, ret, &["failure"]).1 else {
        unreachable!()
    };
    let mut code = [
        include_str!("database/reader.wat.inc"),
        include_str!("database/rows.wat.inc"),
        include_str!("database/run.wat.inc"),
    ]
    .concat();
    for (key, id, field) in [
        ("STATEMENTS", req, "statements"),
        ("FINISH", req, "finish"),
        ("SQL", stmt, "sql"),
        ("PARAMS", stmt, "parameters"),
        ("TAG", val, "$tag"),
        ("INT", val, "$Integer$value"),
        ("REAL", val, "$Real$value"),
        ("TEXT", val, "$Text$value"),
        ("BLOB", val, "$Blob$value"),
        ("ROWS", result, "rows"),
        ("CELLS", row, "cells"),
        ("RESULTS", ret, "results"),
        ("TX", ret, "transaction"),
        ("ERR", ret, "failure"),
        ("ROLLBACK", ret, "rollback_failure"),
        ("PRESENT", failure.0, "present"),
        ("PHASE", failure.0, "phase"),
        ("REASON", failure.0, "reason"),
        ("DENIED", failure.0, "denied"),
        ("INDEX", failure.0, "statement_index"),
        ("CODE", failure.0, "sqlite_code"),
    ] {
        code = code.replace(&format!("@{key}@"), &path(m, id, &[field]).0.to_string());
    }
    for (key, id) in [("VAL", val), ("ROW", row), ("RESULT", result), ("OUT", ret)] {
        let ty = Type::Named(ir::TypeId(id));
        code = code.replace(&format!("@{key}_SIZE@"), &size(m, &ty).to_string());
        if key != "OUT" {
            code = code.replace(
                &format!("@{key}_WIDTH@"),
                &ir::element_width(&m.host_types, &ty).to_string(),
            );
        }
    }
    out.push_str(
        &code
            .replace("@NAME@", name)
            .replace("@EMPTY@", &(m.string_heap_start - 8).to_string()),
    );
}
