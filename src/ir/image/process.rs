//! Resolve the nominal types of the bundled synchronous process wrapper.
use crate::{
    ir::{TypeDefinition, TypeId},
    source::{SourceKind, SourceMap},
};

pub(super) fn has_wrapper(sources: &SourceMap) -> bool {
    sources.files().any(|file| {
        matches!(
            file.kind(),
            SourceKind::Standard {
                identifier: "std:process::run",
                ..
            }
        )
    })
}

#[derive(Clone, Copy)]
pub(super) struct Types {
    pub request: usize,
    pub outcome: usize,
}

impl Types {
    pub(super) fn restore(
        definitions: &[TypeDefinition],
        sources: &SourceMap,
    ) -> Result<Self, &'static str> {
        let module = sources
            .files()
            .find(|file| {
                matches!(
                    file.kind(),
                    SourceKind::Standard {
                        identifier: "std:process",
                        ..
                    }
                )
            })
            .ok_or("missing std:process types")?
            .id();
        let resolve = |name: &str| {
            let qualified = crate::modules::qualified_name(module, name);
            definitions
                .iter()
                .find(|d| d.span.source_id() == module && d.name == qualified)
                .map(|d| d.id.0)
                .ok_or("missing process type")
        };
        let request = resolve("Request")?;
        let outcome = resolve("Outcome")?;
        crate::runtime::process::language_values::validate_layouts(
            definitions,
            TypeId(request),
            TypeId(outcome),
        )
        .map_err(|_| "invalid process record layout")?;
        // A matching field layout alone does not identify a bundled type.
        for def in definitions.iter().filter(|d| d.span.source_id() == module) {
            for field in &def.fields {
                if let crate::ir::Type::Named(id) = field.ty
                    && definitions
                        .get(id.0)
                        .is_none_or(|d| d.span.source_id() != module)
                {
                    return Err("foreign type in process record");
                }
            }
        }
        Ok(Self { request, outcome })
    }
}
