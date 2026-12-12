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
