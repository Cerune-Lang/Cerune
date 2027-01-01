use super::*;

impl<'a> Expander<'a> {
    pub(super) fn generic_type(&self, name: &str) -> Option<&'a TypeDefinition> {
        self.declared_types
            .get(name)
            .copied()
            .filter(|d| !d.generic_parameters.is_empty())
    }

    pub(super) fn variant(
        &mut self,
        path: &mut String,
        arguments: &mut Vec<TypeRef>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some((template, variant)) = path.rsplit_once("::") else {
            return Ok(());
        };
        if arguments.is_empty() && self.generic_type(template).is_none() {
            return Ok(());
        }
        let concrete = self.instantiate_type(template, arguments, span)?;
        *path = format!("{concrete}::{variant}");
        arguments.clear();
        Ok(())
    }

    pub(super) fn instantiate_type(
        &mut self,
        name: &str,
        arguments: &mut [TypeRef],
        span: Span,
    ) -> Result<String, Diagnostic> {
        if name == TUPLE {
            return self.tuple_type(arguments, span);
        }
        let definition = self
            .generic_type(name)
            .ok_or_else(|| Diagnostic::new(format!("{name} is not a generic type"), span))?;
        if arguments.len() != definition.generic_parameters.len() {
            return Err(Diagnostic::new(
                format!(
                    "{name} requires {} type arguments",
                    definition.generic_parameters.len()
                ),
                span,
            ));
        }
        let mut descriptions = Vec::new();
        for (parameter, ty) in definition
            .generic_parameters
            .iter()
            .zip(arguments.iter_mut())
        {
            self.ty(ty)?;
            self.array_length_uses
                .extend(crate::array_lengths::resolve_type(self.source, ty)?);
            self.validate_type(ty)?;
            self.check_constraint(parameter, ty)?;
            descriptions.push(type_key(ty));
        }
        let usage = GenericUse {
            inferred: false,
            function_value: false,
            span,
            argument_spans: arguments.iter().map(|ty| ty.span).collect(),
        };
        let key = (name.to_owned(), descriptions.clone());
        if let Some(&id) = self.type_keys.get(&key) {
            let (concrete, origin) = &mut self.type_origins[id];
            origin.calls.push(usage);
            return Ok(concrete.clone());
        }
        if self.origins.len() + self.type_origins.len() >= 256 || self.active.len() >= 64 {
            return Err(Diagnostic::new(
                "generic expansion exceeds 256 instances or depth 64",
                span,
            ));
        }
        let id = self.type_origins.len();
        let kind = if definition.variants.is_some() {
            "enum"
        } else {
            "type"
        };
        let concrete = format!("${kind}_{id}_{name}");
        self.type_keys.insert(key, id);
        let mut definition = definition.clone();
        self.type_origins.push((
            concrete.clone(),
            GenericOrigin {
                template: name.to_owned(),
                parameters: definition.generic_parameters.clone(),
                definition: definition.span,
                arguments: descriptions,
                calls: vec![usage],
            },
        ));
        let substitutions = definition
            .generic_parameters
            .drain(..)
            .zip(arguments.iter())
            .map(|(p, ty)| (p.name, Argument::Type(ty.clone())))
            .collect();
        self.evidence
            .applications
            .types
            .insert(concrete.clone(), (name.to_owned(), arguments.to_vec()));
        self.types.extend(arguments.iter().cloned());
        definition.name = concrete.clone();
        let mut trace = self.active.clone();
        trace.push((name.to_owned(), span));
        self.type_pending.push_back(Pending {
            definition,
            substitutions,
            trace,
        });
        Ok(concrete)
    }
}
