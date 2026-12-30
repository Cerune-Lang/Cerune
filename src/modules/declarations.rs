use crate::{ast, source::Span};

/// Source declaration retained before module names are flattened.
/// This is visibility metadata, not an external export decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDeclaration {
    name: String,
    resolved_name: String,
    span: Span,
    name_span: Span,
    public: bool,
    entry: bool,
    generic: bool,
    is_const: bool,
}

impl FunctionDeclaration {
    pub(super) fn new(
        f: &ast::FunctionDefinition,
        resolved_name: String,
        public: bool,
        entry: bool,
    ) -> Self {
        Self {
            name: f.name.clone(),
            resolved_name,
            span: f.span,
            name_span: f.name_span,
            public,
            entry,
            generic: !f.generic_parameters.is_empty(),
            is_const: f.is_const,
        }
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn resolved_name(&self) -> &str {
        &self.resolved_name
    }
    pub fn span(&self) -> Span {
        self.span
    }
    pub fn name_span(&self) -> Span {
        self.name_span
    }
    pub fn is_public(&self) -> bool {
        self.public
    }
    pub fn is_entry(&self) -> bool {
        self.entry
    }
    pub fn is_generic(&self) -> bool {
        self.generic
    }
    pub fn is_const(&self) -> bool {
        self.is_const
    }
}

/// The source name, the written target and the spans that refer to this declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeAliasDeclaration {
    pub definition: ast::TypeAlias,
    pub public: bool,
    /// Original applications including any module prefix and type arguments.
    pub uses: Vec<Span>,
    pub(super) qualifiers: Vec<usize>,
}

impl TypeAliasDeclaration {
    /// For each direct use, report its whole span and how many module names
    /// precede the alias. The identifier follows those names and their :: tokens.
    pub fn use_paths(&self) -> impl Iterator<Item = (Span, usize)> + '_ {
        self.uses
            .iter()
            .copied()
            .zip(self.qualifiers.iter().copied())
    }
}

pub(super) fn alias_manifest(declarations: &[TypeAliasDeclaration]) -> String {
    if declarations.is_empty() {
        return String::new();
    }
    fn position(span: Span) -> String {
        format!(
            "{{\"file\":{},\"start\":{},\"end\":{}}}",
            span.source_id().index(),
            span.start(),
            span.end()
        )
    }
    let entries = declarations
        .iter()
        .map(|d| {
            let uses = d
                .uses
                .iter()
                .copied()
                .map(position)
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"name\":{},\"public\":{},\"definition\":{},\"target\":{},\"uses\":[{}]}}",
                super::json(&d.definition.name),
                d.public,
                position(d.definition.name_span),
                position(d.definition.target.span),
                uses
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(",\"type_aliases\":[{entries}]")
}

pub(super) fn private_functions(program: &ast::Program) -> Vec<FunctionDeclaration> {
    program
        .items
        .iter()
        .filter_map(|item| match item {
            ast::Item::FunctionDefinition(f) => {
                Some(FunctionDeclaration::new(f, f.name.clone(), false, true))
            }
            _ => None,
        })
        .collect()
}
