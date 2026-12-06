use super::ir::Module;
use crate::ir::{Type, TypeDefinition};

pub(super) fn definition(m: &Module, id: usize) -> &TypeDefinition {
    m.type_definitions.iter().find(|d| d.id.0 == id).unwrap()
}
pub(super) fn size(m: &Module, ty: &Type) -> usize {
    match ty {
        Type::Named(id) => definition(m, id.0)
            .fields
            .iter()
            .map(|f| size(m, &f.ty))
            .sum(),
        Type::Array { element, length } => size(m, element) * length,
        _ => 8,
    }
}
pub(super) fn path(m: &Module, id: usize, names: &[&str]) -> (usize, Type) {
    let mut offset = 0;
    let mut ty = Type::Named(crate::ir::TypeId(id));
    for name in names {
        let Type::Named(id) = ty else { unreachable!() };
        let d = definition(m, id.0);
        let f = d.fields.iter().find(|f| f.name == *name).unwrap();
        offset += d
            .fields
            .iter()
            .take_while(|p| p.name != *name)
            .map(|f| size(m, &f.ty))
            .sum::<usize>();
        ty = f.ty.clone();
    }
    (offset, ty)
}
