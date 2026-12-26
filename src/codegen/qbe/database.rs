//! QBEにSQLの引数、呼出し位置、返却行の書込み先を残します。
use super::{
    Target,
    ir::{FailureOrigin, Instruction, Module},
};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn site(origin: FailureOrigin) -> String {
    format!(
        "cerune_db_site_{}_{}",
        origin.span.source_id().index(),
        origin.node.0
    )
}
pub(super) fn support(m: &Module, with_trace: bool, out: &mut String) {
    if m.database_element_widths.is_empty() {
        return;
    }
    let mut types = BTreeSet::new();
    let mut sites = BTreeSet::new();
    let target = m.target.unwrap();
    let tables = target.address_table_section();
    for i in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        let origin = match i {
            Instruction::DatabaseRun {
                request_type,
                outcome_type,
                origin,
                ..
            } => {
                types.insert((*request_type, *outcome_type));
                *origin
            }
            Instruction::Call { origin, .. } => *origin,
            _ => continue,
        };
        let name = site(origin);
        if sites.insert(name.clone()) {
            writeln!(
                out,
                "{tables} data ${name} = align 8 {{ l {}, l {}, l {}, l {}, l ${}, l {} }}",
                origin.node.0,
                origin.span.source_id().index(),
                origin.span.start(),
                origin.span.end(),
                super::failure::symbol(origin),
                super::failure::suffix(origin).len()
            )
            .unwrap();
        }
    }
    for (name, value) in [
        ("invalid_config", "invalid-db-config"),
        ("missing", "db.run requires an explicit database connection"),
        ("contract", "invalid database operation"),
        ("format", "cerune: %s%s"),
    ] {
        super::process::data(m, out, &format!("cerune_db_{name}"), value);
    }
    let windows = m.target == Some(Target::X86_64PcWindowsMsvc);
    out.push_str(
        &include_str!("database/runtime.ssa")
            .replace("@OPEN@", if windows { "_wfopen" } else { "fopen" })
            .replace("@ARRAY_LIMIT@", &m.array_heap_limit.unwrap().to_string())
            .replace("@STRING_LIMIT@", &m.string_heap_limit.unwrap().to_string()),
    );
    emit_labels(out, target);
    for (req, ret) in types {
        emit_run(m, out, req, ret, with_trace);
    }
}
fn emit_labels(out: &mut String, target: Target) {
    use crate::runtime::db::{Code, Permission, Phase};
    let section = target.read_only_section();
    let labels = Phase::LABELS
        .iter()
        .chain(Code::LABELS)
        .chain(Permission::LABELS)
        .collect::<Vec<_>>();
    for (i, label) in labels.iter().enumerate() {
        writeln!(
            out,
            "section \"{section}\" data $cerune_db_label_{i} = align 8 {{ l {}, b \"{label}\" }}",
            label.len()
        )
        .unwrap();
    }
    write!(
        out,
        "{} data $cerune_db_labels = align 8 {{ ",
        target.address_table_section()
    )
    .unwrap();
    for i in 0..labels.len() {
        if i > 0 {
            out.push_str(", ");
        }
        write!(out, "l $cerune_db_label_{i}").unwrap();
    }
    out.push_str(" }\n");
    out.push_str(&include_str!("database/label.ssa").replace("@COUNT@", &labels.len().to_string()));
}
fn emit_run(m: &Module, out: &mut String, req: usize, ret: usize, with_trace: bool) {
    let field = |id: usize, name: &str| {
        m.type_definitions[id]
            .fields
            .iter()
            .find(|f| f.name == name)
            .unwrap()
    };
    let stmt = field(req, "statements").named_element.unwrap();
    let result = field(ret, "results").named_element.unwrap();
    let row = field(result, "rows").named_element.unwrap();
    let val = field(row, "cells").named_element.unwrap();
    let failure = field(ret, "failure").named.unwrap();
    let mut code = [
        include_str!("database/parameters.ssa"),
        include_str!("database/rows.ssa"),
        include_str!("database/run.ssa"),
    ]
    .concat();
    for (token, id, name) in [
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
        ("PRESENT", failure, "present"),
        ("PHASE", failure, "phase"),
        ("REASON", failure, "reason"),
        ("DENIED", failure, "denied"),
        ("INDEX", failure, "statement_index"),
        ("CODE", failure, "sqlite_code"),
    ] {
        code = code.replace(&format!("@{token}@"), &field(id, name).offset.to_string());
    }
    for (token, id) in [
        ("STMT", stmt),
        ("VAL", val),
        ("ROW", row),
        ("RESULT", result),
    ] {
        code = code.replace(
            &format!("@{token}_SIZE@"),
            &m.type_definitions[id].size.to_string(),
        );
        if let Some(width) = m.database_element_widths.get(&id) {
            code = code.replace(&format!("@{token}_WIDTH@"), &width.to_string());
        }
    }
    let trace = if with_trace {
        "  call $cerune_trace_v1_database(l %db, l $cerune_db_v1_trace_rows)\n"
    } else {
        ""
    };
    out.push_str(
        &code
            .replace("@ID@", &format!("{req}_{ret}"))
            .replace("@TRACE@", trace),
    );
}
