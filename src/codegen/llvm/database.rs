use super::{
    Target,
    emit::type_name,
    ir::{Instruction, Module, Origin, Type},
    process::data,
};
use std::fmt::Write;

pub(super) fn site_name(origin: Origin) -> String {
    match origin {
        Origin::Synthetic => "null".into(),
        Origin::Source { node_id, span } => {
            format!("@cerune.db.site.{}.{}", span.source_id().index(), node_id.0)
        }
    }
}
fn field<'a>(m: &'a Module, id: usize, name: &str) -> (usize, &'a Type) {
    let d = m.type_definitions.iter().find(|d| d.id == id).unwrap();
    let index = d.field_names.iter().position(|n| n == name).unwrap();
    (index, &d.fields[index])
}
fn named(t: &Type) -> usize {
    let Type::Named(n) = t else { unreachable!() };
    *n
}
fn element(t: &Type) -> usize {
    let Type::DynamicArray { element } = t else {
        unreachable!()
    };
    named(element)
}
pub(super) fn support(m: &Module, with_trace: bool, out: &mut String) {
    if m.database_element_widths.is_empty() {
        return;
    }
    out.push_str(include_str!("database/runtime.ll"));
    let windows = m.target == Some(Target::X86_64PcWindowsMsvc);
    let mut types = std::collections::BTreeSet::new();
    let mut sites = std::collections::BTreeSet::new();
    for item in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        match item.instruction {
            Instruction::DatabaseRun {
                request_type,
                outcome_type,
                ..
            } => {
                types.insert((request_type, outcome_type));
            }
            Instruction::Call { .. } => {}
            _ => continue,
        }
        let Origin::Source { node_id, span } = item.origin else {
            continue;
        };
        let site = site_name(item.origin);
        if sites.insert(site.clone()) {
            let text = format!("{site}.text");
            data(
                out,
                &text,
                &format!(
                    " node={}{} bytes={}..{}\n",
                    node_id.0,
                    span.source_id().record_field(),
                    span.start(),
                    span.end()
                ),
            );
            writeln!(out,"{site} = private constant %cerune.db.site {{ %cerune.db.origin {{ i64 {}, i64 {}, i64 {}, i64 {} }}, ptr {}, ptr {text} }}",node_id.0,span.source_id().index(),span.start(),span.end(),super::failure::table_name(item.origin)).unwrap();
        }
    }
    data(out, "@cerune.db.invalid.config", "invalid-db-config");
    data(
        out,
        "@cerune.db.missing",
        "db.run requires an explicit database connection",
    );
    data(out, "@cerune.db.contract", "invalid database operation");
    data(out, "@cerune.db.format", "cerune: %s%s");
    if !out.contains("declare ptr @calloc(") {
        out.push_str("declare ptr @calloc(i64,i64)\n");
    }
    out.push_str(if windows {
        "declare i32 @cerune_db_v1_open(ptr,ptr)\n"
    } else {
        "declare i32 @cerune_db_v1_open(ptr,i64,ptr)\n"
    });
    let trace = if with_trace {
        out.push_str("declare i32 @cerune_db_v1_trace_rows(ptr,ptr,ptr)\ndeclare void @cerune_trace_v1_database(ptr,ptr)\n");
        "  call void @cerune_trace_v1_database(ptr %db, ptr @cerune_db_v1_trace_rows)\n"
    } else {
        ""
    };
    let origin = if windows {
        "ptr"
    } else {
        "ptr byval(%cerune.db.origin) align 8"
    };
    writeln!(
        out,
        "declare i32 @cerune_db_v1_run(ptr,ptr,i64,i32,{origin},ptr,ptr,ptr)"
    )
    .unwrap();
    out.push_str(&include_str!("database/connect.ll").replace("@OPEN@",if windows {"_wfopen"}else{"fopen"})
        .replace("@OPEN_DB@",if windows {"%json = alloca %cerune.string\n  %begin = insertvalue %cerune.string poison, ptr %bytes, 0\n  %span = insertvalue %cerune.string %begin, i64 %size, 1\n  store %cerune.string %span, ptr %json\n  %status = call i32 @cerune_db_v1_open(ptr %json, ptr @cerune.db.context)"}else{"%status = call i32 @cerune_db_v1_open(ptr %bytes, i64 %size, ptr @cerune.db.context)"}));
    out.push_str(&include_str!("database/fail.ll").replace(
        "@WRITE@",
        if windows {
            "call i32 @_write(i32 2, ptr %text, i32 %count)"
        } else {
            "%wide = zext i32 %count to i64\n  call i64 @write(i32 2, ptr %text, i64 %wide)"
        },
    ));
    for (req, ret) in types {
        let result = element(field(m, ret, "results").1);
        let row = element(field(m, result, "rows").1);
        let val = element(field(m, row, "cells").1);
        let stmt = element(field(m, req, "statements").1);
        let failure = named(field(m, ret, "failure").1);
        let mut body = [
            include_str!("database/parameters.ll"),
            include_str!("database/rows.ll"),
            include_str!("database/run.ll"),
        ]
        .concat();
        for (token, id) in [
            ("REQ", req),
            ("RET", ret),
            ("RESULT", result),
            ("ROW", row),
            ("VAL", val),
            ("STMT", stmt),
            ("FAILURE", failure),
        ] {
            body = body.replace(&format!("@{token}@"), &type_name(&Type::Named(id), m));
            if let Some(w) = m.database_element_widths.get(&id) {
                body = body.replace(&format!("@{token}_WIDTH@"), &w.to_string())
            }
        }
        // Named fields from the standard module supply each aggregate index in the artifact.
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
            ("TX", ret, "transaction"),
            ("RESULTS", ret, "results"),
            ("ERR", ret, "failure"),
            ("ROLLBACK", ret, "rollback_failure"),
            ("PRESENT", failure, "present"),
            ("PHASE", failure, "phase"),
            ("REASON", failure, "reason"),
            ("DENIED", failure, "denied"),
            ("INDEX", failure, "statement_index"),
            ("CODE", failure, "sqlite_code"),
        ] {
            body = body.replace(&format!("@{token}@"), &field(m, id, name).0.to_string());
        }
        out.push_str(
            &body
                .replace("@ID@", &format!("{req}.{ret}"))
                .replace("@ORIGIN_ARG@", origin)
                .replace("@TRACE@", trace),
        );
    }
}
