//! The executable already contains concrete types and functions. Keep the
//! expansion sites alongside them so both readers can explain their names.
use super::functions::SourceRange;
use super::*;
use crate::ast::{GenericOrigin, GenericParameter, GenericUse, TypeConstraint};

mod references;
pub(super) use references::References;

pub(super) const FUNCTION_PREFIX: &str = "$generic_";
const RECORD_PREFIX: &str = "$type_";
const ENUM_PREFIX: &str = "$enum_";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Origin {
    name: String,
    template: String,
    definition: SourceRange,
    parameters: Vec<Parameter>,
    calls: Vec<Usage>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    name: String,
    span: SourceRange,
    length: bool,
    constraint: Option<(String, SourceRange)>,
    argument: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Usage {
    #[serde(
        default,
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "reference_marker"
    )]
    function_value: bool,
    inferred: bool,
    span: SourceRange,
    argument_spans: Vec<SourceRange>,
}

// The original call and type-use rows contain no marker.
fn reference_marker<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    bool::deserialize(d)?
        .then_some(true)
        .ok_or_else(|| serde::de::Error::custom("expected a function value marker"))
}

pub(super) fn encode(program: &Program) -> Result<Vec<Origin>, &'static str> {
    let types = program
        .type_definitions
        .iter()
        .map(|d| (&d.name, &d.generic_origin));
    let functions = program
        .function_definitions
        .iter()
        .map(|f| (&f.name, &f.generic_origin));
    let mut origins = Vec::new();
    for (name, origin) in types.chain(functions) {
        let Some(o) = origin else { continue };
        if o.parameters.len() != o.arguments.len() {
            return Err("wrong generic argument count");
        }
        let mut parameters = Vec::new();
        for (p, argument) in o.parameters.iter().zip(&o.arguments) {
            parameters.push(Parameter {
                name: p.name.clone(),
                span: SourceRange::encode(p.span)?,
                length: p.length,
                constraint: match p.constraint {
                    Some((kind, span)) => Some((kind.name().into(), SourceRange::encode(span)?)),
                    None => None,
                },
                argument: argument.clone(),
            });
        }
        let mut calls = Vec::new();
        for site in &o.calls {
            calls.push(Usage {
                function_value: site.function_value,
                inferred: site.inferred,
                span: SourceRange::encode(site.span)?,
                argument_spans: site
                    .argument_spans
                    .iter()
                    .copied()
                    .map(SourceRange::encode)
                    .collect::<Result<_, _>>()?,
            });
        }
        origins.push(Origin {
            name: name.clone(),
            template: o.template.clone(),
            definition: SourceRange::encode(o.definition)?,
            parameters,
            calls,
        });
    }
    Ok(origins)
}

impl SourceRange {
    fn origin_span(&self, sources: &SourceMap) -> Result<Span, &'static str> {
        if self.is_empty() {
            return Err("empty generic source range");
        }
        self.decode(self.source(sources)?)
    }
}

fn length(s: &str) -> bool {
    !s.starts_with(['+', '0']) && s.parse::<i64>().is_ok_and(|n| n > 0)
}

// type_key writes one base name inside zero or more [T] or [T; N] pairs.
// Consume the outer dimensions iteratively, including on malformed input.
fn known_type(mut s: &str, names: &HashSet<&str>) -> bool {
    let mut depth = 0;
    while let Some(inner) = s.strip_prefix('[') {
        depth += 1;
        s = inner;
    }
    let end = s.find([';', ']']).unwrap_or(s.len());
    let (name, mut rest) = s.split_at(end);
    if crate::ast::Type::from_name(name).is_none() && !names.contains(name) {
        return false;
    }
    for _ in 0..depth {
        let Some((suffix, tail)) = rest.split_once(']') else {
            return false;
        };
        if !suffix.is_empty() && !suffix.strip_prefix("; ").is_some_and(length) {
            return false;
        }
        rest = tail;
    }
    rest.is_empty()
}

impl Origin {
    pub(super) fn has_record_constraint(&self) -> bool {
        self.parameters.iter().any(|p| {
            p.constraint
                .as_ref()
                .is_some_and(|(name, _)| name == "Record")
        })
    }

    fn decode(
        self,
        sources: &SourceMap,
        types: &HashSet<&str>,
        definition: Span,
    ) -> Result<GenericOrigin, &'static str> {
        validate_name(&self.template)?;
        if self.definition.origin_span(sources)? != definition
            || self.parameters.is_empty()
            || self.calls.is_empty()
        {
            return Err("invalid generic definition");
        }
        let mut parameters = Vec::new();
        let mut arguments = Vec::new();
        let mut seen = HashSet::new();
        for p in self.parameters {
            validate_name(&p.name)?;
            if !seen.insert(p.name.clone()) || !self.definition.contains(&p.span) {
                return Err("invalid generic parameter");
            }
            let constraint = if let Some((kind, at)) = p.constraint {
                let kind = match kind.as_str() {
                    "Integer" => TypeConstraint::Integer,
                    "Number" => TypeConstraint::Number,
                    "Float" => TypeConstraint::Float,
                    "Record" => TypeConstraint::Record,
                    _ => return Err("unknown generic constraint"),
                };
                if p.length
                    || !self.definition.contains(&at)
                    || (kind != TypeConstraint::Record
                        && !crate::ast::Type::from_name(&p.argument)
                            .is_some_and(|ty| kind.accepts(ty)))
                {
                    return Err("invalid constrained argument");
                }
                Some((kind, at.origin_span(sources)?))
            } else {
                None
            };
            if p.length && !length(&p.argument) || !p.length && !known_type(&p.argument, types) {
                return Err("invalid generic argument");
            }
            parameters.push(GenericParameter {
                name: p.name,
                span: p.span.origin_span(sources)?,
                length: p.length,
                constraint,
            });
            arguments.push(p.argument);
        }
        let mut calls = Vec::new();
        for usage in self.calls {
            // One expression can infer both T and N. A substituted type can
            // also come from another file, outside the constructor name.
            if usage.argument_spans.len() != arguments.len() {
                return Err("wrong number of generic argument sites");
            }
            calls.push(GenericUse {
                function_value: usage.function_value,
                span: usage.span.origin_span(sources)?,
                inferred: usage.inferred,
                argument_spans: usage
                    .argument_spans
                    .iter()
                    .map(|s| s.origin_span(sources))
                    .collect::<Result<_, _>>()?,
            });
        }
        Ok(GenericOrigin {
            template: self.template,
            definition,
            parameters,
            arguments,
            calls,
        })
    }
}

pub(super) fn restore<'a>(
    origins: Vec<Origin>,
    enabled: bool,
    sources: &SourceMap,
    types: &'a [crate::ir::TypeDefinition],
    functions: impl Iterator<Item = (&'a str, Span, bool)>,
) -> Result<HashMap<String, GenericOrigin>, &'static str> {
    if enabled == origins.is_empty() || origins.len() > 256 {
        return Err("invalid generic origin table");
    }
    let names = types.iter().map(|d| d.name.as_str()).collect();
    let records = types.iter().map(|d| {
        let prefix = if d.variants.is_some() {
            ENUM_PREFIX
        } else {
            RECORD_PREFIX
        };
        (d.name.as_str(), d.span, Some(prefix))
    });
    let functions =
        functions.map(|(name, span, helper)| (name, span, (!helper).then_some(FUNCTION_PREFIX)));
    // Require one row per specialization, in declaration order. The same
    // prefixes are reserved even if a file claims to use an older format.
    let mut table = origins.into_iter();
    let mut references = references::SourceReferences::default();
    let mut declarations = borrows::Declarations::default();
    let mut result = HashMap::new();
    for (name, span, prefix) in records.chain(functions) {
        if ![RECORD_PREFIX, ENUM_PREFIX, FUNCTION_PREFIX]
            .iter()
            .any(|p| name.starts_with(p))
        {
            continue;
        }
        let origin = table.next().ok_or("missing generic origin")?;
        let prefix = prefix.ok_or("unexpected generic helper")?;
        let index = name
            .strip_prefix(prefix)
            .and_then(|suffix| suffix.split_once('_'))
            .and_then(|(id, _)| id.parse::<u8>().ok())
            .ok_or("invalid specialization number")?;
        if origin.name != name || name != format!("{prefix}{index}_{}", origin.template) {
            return Err("generic origin does not match declaration");
        }
        let decoded = origin.decode(sources, &names, span)?;
        declarations.constraints(sources, &decoded)?;
        for (i, (p, argument)) in decoded
            .parameters
            .iter()
            .zip(&decoded.arguments)
            .enumerate()
        {
            if let Some((TypeConstraint::Record, _)) = p.constraint {
                let def = types
                    .iter()
                    .find(|d| d.name == *argument)
                    .ok_or("expected a record type argument")?;
                declarations.record(sources, def)?;
                if prefix == FUNCTION_PREFIX {
                    for site in decoded.calls.iter().filter(|site| !site.inferred) {
                        declarations.record_argument(sources, site.argument_spans[i], def.span)?;
                    }
                }
            }
        }
        if decoded.calls.iter().any(|site| site.function_value) {
            references.check(&decoded, sources, &names)?;
        }
        if result.insert(name.to_owned(), decoded).is_some() {
            return Err("duplicate generic declaration");
        }
    }
    if table.next().is_some() {
        return Err("unused generic origin");
    }
    Ok(result)
}
