//! Record and field ids are indices into declaration order. Constructors
//! keep the evaluation order instead, including the optional base copy.
use super::*;
use crate::ir::{FieldDefinition, FieldId, FieldValue, FieldValueOrigin, TypeDefinition, TypeId};
use functions::SourceRange;

// IR 21 and VM 16 readers reject larger declaration tables.
const LEGACY_RECORDS: usize = 64;
const LEGACY_FIELDS: usize = 64;
const MAX_DEPTH: usize = 8;
mod display;
mod variants;
pub(super) use display::{Part, check_display};
pub(super) use variants::{Fact, Input, tag_test};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    name: String,
    span: SourceRange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) variants: Option<Vec<String>>,
    fields: Vec<Field>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    name: String,
    span: SourceRange,
    ty: ValueType,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Initializer {
    field: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    generated: bool,
    span: SourceRange,
    value: Node<Value>,
}

pub(super) fn encode(program: &Program) -> Result<Vec<Record>, &'static str> {
    let mut records = Vec::new();
    for def in &program.type_definitions {
        if def.generic_origin.is_some() {
            return Err("expected a non-generic type");
        }
        let mut fields = Vec::new();
        for f in &def.fields {
            if f.default.is_some() {
                return Err("field defaults are not supported in images");
            }
            fields.push(Field {
                name: f.name.clone(),
                span: SourceRange::encode(f.span)?,
                ty: ValueType::from_ir(&f.ty)?,
            });
        }
        records.push(Record {
            name: def.name.clone(),
            span: SourceRange::encode(def.span)?,
            variants: def.variants.clone(),
            fields,
        });
    }
    Ok(records)
}

// Ownership lowering may inline temporaries at the call site or create
// a helper. In both cases require an immutable, checked initializer.
pub(super) fn temporary(name: &str) -> bool {
    name.starts_with("$owned") || name.starts_with("$read")
}

impl Record {
    pub(super) fn field(&self, id: usize) -> Result<ValueType, &'static str> {
        self.fields.get(id).map(|f| f.ty).ok_or("unknown field id")
    }
}

pub(super) fn get(records: &[Record], id: usize) -> Result<&Record, &'static str> {
    records.get(id).ok_or("unknown record id")
}

impl ValueType {
    pub(super) fn check_record(self, records: &[Record]) -> Result<(), &'static str> {
        if let Self::Record { record } = self {
            get(records, record)?;
        }
        Ok(())
    }
}

// The source and JSON byte limits bound the table itself. The expansion
// check below bounds the memory needed for each value.
pub(super) fn needs_extended_table(records: &[Record]) -> bool {
    records.len() > LEGACY_RECORDS
        || records
            .iter()
            .any(|def| def.variants.is_some() || def.fields.len() > LEGACY_FIELDS)
}

// Resolve leaves first so forward references work. Counting a shared type
// once per occurrence bounds the size of the value, even for a diamond.
pub(super) fn validate(
    records: &[Record],
    version_has_records: bool,
    extended_format: bool,
    displays_record: bool,
) -> Result<(), &'static str> {
    if records.is_empty() == version_has_records {
        return Err("invalid record table for image format");
    }
    if records.is_empty() {
        return Ok(());
    }
    if (displays_record || needs_extended_table(records)) != extended_format {
        return Err("record declarations or display do not match the image format");
    }
    let mut names = HashSet::new();
    for def in records {
        validate_name(&def.name)?;
        if !names.insert(&def.name) {
            return Err("duplicate type name");
        }
        def.check_variants()?;
        let mut fields = HashSet::new();
        let mut previous: Option<&SourceRange> = None;
        for f in &def.fields {
            validate_name(&f.name)?;
            f.ty.check_record(records)?;
            if !fields.insert(&f.name)
                || !def.span.contains(&f.span)
                || previous.is_some_and(|last| !last.precedes(&f.span))
            {
                return Err("invalid field declaration");
            }
            previous = Some(&f.span);
        }
    }
    let mut sizes = vec![None; records.len()];
    for _ in 0..MAX_DEPTH {
        let previous = sizes.clone();
        'record: for (i, def) in records.iter().enumerate() {
            if sizes[i].is_some() {
                continue;
            }
            let mut size = 0;
            for f in &def.fields {
                size += match f.ty {
                    ValueType::Record { record } => match previous[record] {
                        Some(n) => n,
                        None => continue 'record,
                    },
                    ValueType::Scalar(_) => 1,
                    ValueType::Array(a) => a.element.fixed_items(a.length)?,
                    ValueType::Dynamic { .. } => return Err("dynamic array in record"),
                };
                if size > element::MAX_FIXED_ITEMS {
                    return Err("too many record elements");
                }
            }
            sizes[i] = Some(size.max(1));
        }
        if sizes.iter().all(Option::is_some) {
            return Ok(());
        }
    }
    Err("cyclic or deeply nested record")
}

// Strings stored in records can only be literals or copies of literals.
// Once the program can create owned strings, every field would need to
// participate in the retain/release checks.
pub(super) fn check_ownership(records: &[Record]) -> Result<(), &'static str> {
    if records
        .iter()
        .flat_map(|r| &r.fields)
        .any(|f| f.ty.managed())
    {
        return Err("owned record fields are not supported in images");
    }
    Ok(())
}

pub(super) fn restore(
    records: &[Record],
    sources: &SourceMap,
) -> Result<Vec<TypeDefinition>, &'static str> {
    let mut definitions = Vec::new();
    for (id, def) in records.iter().enumerate() {
        let source = def.span.source(sources)?;
        let mut fields = Vec::new();
        for (i, f) in def.fields.iter().enumerate() {
            fields.push(FieldDefinition {
                id: FieldId(i),
                name: f.name.clone(),
                ty: f.ty.ir(),
                default: None,
                span: f.span.decode(source)?,
            });
        }
        definitions.push(TypeDefinition {
            id: TypeId(id),
            name: def.name.clone(),
            fields,
            generic_origin: None,
            variants: def.variants.clone(),
            span: def.span.decode(source)?,
        });
    }
    Ok(definitions)
}

impl Initializer {
    pub(super) fn encode(field: &FieldValue) -> Result<Self, &'static str> {
        let (span, generated) = match field.origin {
            FieldValueOrigin::Explicit { span } => (span, false),
            FieldValueOrigin::Generated { span } => (span, true),
            FieldValueOrigin::Default { .. } => return Err("unexpected field default"),
        };
        Ok(Self {
            field: field.id.0,
            generated,
            span: SourceRange::encode(span)?,
            value: encode_value(&field.value)?,
        })
    }
}

impl Decoder<'_> {
    pub(super) fn construct(
        &mut self,
        id: NodeId,
        span: Span,
        record: usize,
        base: Option<Box<Node<Value>>>,
        fields: Vec<Initializer>,
        allow_fill: bool,
    ) -> Result<(Type, ExprKind), &'static str> {
        let def = get(self.records, record)?;
        if fields.len() > def.fields.len() {
            return Err("too many initializers");
        }
        let ty = ValueType::Record { record };
        let range = SourceRange::encode(span)?;
        let base = base
            .map(|v| self.typed_value(*v, ty).map(Box::new))
            .transpose()?;
        let mut previous = base
            .as_ref()
            .map(|e| SourceRange::encode(e.span))
            .transpose()?;
        if previous.as_ref().is_some_and(|s| !range.contains(s)) {
            return Err("invalid record base position");
        }
        let mut values = Vec::new();
        let mut inputs = Vec::new();
        for field in fields {
            let declared = def.fields.get(field.field).ok_or("unknown field id")?;
            let value = self.value_in_field(field.value, field.generated)?;
            if value.ty != declared.ty.ir() {
                return Err("field type mismatch");
            }
            if !range.contains(&field.span)
                || !field.span.contains(&SourceRange::encode(value.span)?)
            {
                return Err("invalid field initializer position");
            }
            let span = field.span.decode(self.source)?;
            let origin = if field.generated {
                if self.format_version < IR_VARIANTS || span != value.span {
                    return Err("invalid generated field position");
                }
                FieldValueOrigin::Generated { span }
            } else {
                if previous.is_some_and(|s| !s.precedes(&field.span)) {
                    return Err("invalid field initializer order");
                }
                previous = Some(field.span);
                FieldValueOrigin::Explicit { span }
            };
            inputs.push(Input {
                id: field.field,
                generated: field.generated,
                fact: self.fact(&value),
            });
            values.push(FieldValue {
                id: FieldId(field.field),
                name: declared.name.clone(),
                value,
                origin,
            });
        }
        let fact = def.check_fields(base.is_some(), &inputs)?;
        self.construct_values.insert(id, fact);
        if fact == Fact::Fill && !allow_fill {
            return Err("generated record outside inactive storage");
        }
        Ok((
            ty.ir(),
            ExprKind::Construct {
                type_id: TypeId(record),
                type_name: def.name.clone(),
                base,
                fields: values,
            },
        ))
    }

    pub(super) fn field(
        &mut self,
        span: Span,
        record: usize,
        field: usize,
        base: Node<Value>,
    ) -> Result<(Type, ExprKind), &'static str> {
        let def = get(self.records, record)?;
        let ty = def.field(field)?;
        let base = Box::new(self.typed_value(base, ValueType::Record { record })?);
        if !SourceRange::encode(span)?.contains(&SourceRange::encode(base.span)?) {
            return Err("invalid field access position");
        }
        Ok((
            ty.ir(),
            ExprKind::FieldAccess {
                type_id: TypeId(record),
                field_id: FieldId(field),
                field_name: def.fields[field].name.clone(),
                base,
            },
        ))
    }
}
