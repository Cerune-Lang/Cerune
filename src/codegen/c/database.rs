use super::{
    emit::c_type,
    ir::{Module, Origin, Type},
    lower::storage_field_name,
};
use std::fmt::Write;

pub(super) fn element_widths(
    program: &crate::ir::Program,
) -> std::collections::BTreeMap<usize, u64> {
    use crate::ir::{self, Type};
    let mut widths = std::collections::BTreeMap::new();
    program.visit_database_runs(|e| {
        let mut ty = &e.ty;
        for name in ["results", "rows", "cells"] {
            let Type::Named(owner) = ty else {
                unreachable!()
            };
            let field = program.type_definitions[owner.0]
                .fields
                .iter()
                .find(|f| f.name == name)
                .expect("standard database declaration");
            let Type::DynamicArray { element } = &field.ty else {
                unreachable!()
            };
            let Type::Named(id) = **element else {
                unreachable!()
            };
            widths
                .entry(id.0)
                .or_insert_with(|| ir::element_width(&program.type_definitions, element));
            ty = element;
        }
    });
    widths
}

pub(super) fn site(origin: Origin, out: &mut String) {
    write!(
        out,
        "&(cerune_db_site){{{{{}, {}, {}, {}}}, ",
        origin.node_id.0,
        origin.span.source_id().index(),
        origin.span.start(),
        origin.span.end()
    )
    .unwrap();
    super::failure::literal(origin, out);
    out.push('}');
}
fn field<'a>(m: &'a Module, id: usize, name: &str) -> &'a Type {
    &m.type_definitions
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .fields
        .iter()
        .find(|f| f.name == storage_field_name(name))
        .unwrap()
        .ty
}
fn named(t: &Type) -> usize {
    let Type::Named(id) = t else { unreachable!() };
    *id
}
fn elements(t: &Type) -> &Type {
    let Type::DynamicArray { element } = t else {
        unreachable!()
    };
    element
}
pub(super) fn support(m: &Module, types: &[(usize, usize)]) -> String {
    let guard = match m.process_target.expect("db.run requires a target") {
        super::Target::X86_64PcWindowsMsvc => "!defined(_WIN32) || !defined(_M_X64)",
        super::Target::X86_64UnknownLinuxGnu => "!defined(__linux__) || !defined(__x86_64__)",
    };
    let mut s = format!("\n#if {guard}\n#error Cerune_database_runtime_target_mismatch\n#endif\n");
    s.push_str(include_str!("../../runtime/db/abi/cerune_db_v1.h"));
    s.push_str("\ntypedef struct {cerune_db_origin_v1 numeric; const char *text;} cerune_db_site;\nstatic cerune_db_context_v1 *cerune_database;\n");
    for &(req, out) in types {
        let stmt = elements(field(m, req, "statements"));
        let result = elements(field(m, out, "results"));
        let row = elements(field(m, named(result), "rows"));
        let value = elements(field(m, named(row), "cells"));
        let failure = field(m, out, "failure");
        let mut body = include_str!("database/run.c.inc").to_owned();
        for (token, t) in [
            ("REQ", &Type::Named(req)),
            ("OUT", &Type::Named(out)),
            ("STMT", stmt),
            ("RESULT", result),
            ("ROW", row),
            ("VALUE", value),
            ("FAILURE", failure),
        ] {
            body = body.replace(&format!("@{token}@"), &c_type(t, m));
            if let Some(width) = m.database_element_widths.get(&named(t)) {
                body = body.replace(&format!("@{token}_WIDTH@"), &width.to_string());
            }
        }
        for (token, name) in [
            ("TAG", "$tag"),
            ("INT", "$Integer$value"),
            ("REAL", "$Real$value"),
            ("TEXT", "$Text$value"),
            ("BLOB", "$Blob$value"),
        ] {
            body = body.replace(&format!("@{token}@"), &storage_field_name(name));
        }
        s.push_str(&body.replace("@ID@", &format!("{req}_{out}")));
    }
    s
}
