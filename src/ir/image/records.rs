//! Record and field ids are indices into declaration order. Constructors
//! keep the evaluation order instead, including the optional base copy.
use super::*;
use crate::ir::{FieldDefinition, FieldId, FieldValue, FieldValueOrigin, TypeDefinition, TypeId};
use functions::SourceRange;

const MAX_RECORDS: usize = 64;
const MAX_FIELDS: usize = 64;
const MAX_DEPTH: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    name: String,
    span: SourceRange,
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
    span: SourceRange,
    value: Node<Value>,
}

pub(super) fn encode(program: &Program) -> Result<Vec<Record>, &'static str> {
    let mut records = Vec::new();
    for def in &program.type_definitions {
        if def.generic_origin.is_some() || def.variants.is_some() {
            return Err("expected a non-generic product type");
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
            fields,
        });
    }
    Ok(records)
}

impl Record {
    pub(super) fn field(&self, id: usize) -> Result<ValueType, &'static str> {
        self.fields.get(id).map(|f| f.ty).ok_or("unknown field id")
    }

    pub(super) fn check_fields(
        &self,
        base: bool,
        ids: impl Iterator<Item = usize>,
    ) -> Result<(), &'static str> {
        let mut seen = HashSet::new();
        for id in ids {
            self.field(id)?;
            if !seen.insert(id) {
                return Err("duplicate field initializer");
            }
        }
        if !base && seen.len() != self.fields.len() {
            return Err("incomplete record");
        }
        Ok(())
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

// Resolve leaves first so forward references work. Counting a shared type
// once per occurrence bounds the size of the value, even for a diamond.
pub(super) fn validate(records: &[Record], version_has_records: bool) -> Result<(), &'static str> {
    if records.is_empty() == version_has_records || records.len() > MAX_RECORDS {
        return Err("invalid record table for image format");
    }
    if records.is_empty() {
        return Ok(());
    }
    let mut names = HashSet::new();
    for def in records {
        validate_name(&def.name)?;
        if !names.insert(&def.name) || def.fields.len() > MAX_FIELDS {
            return Err("duplicate type name or too many fields");
        }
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
            variants: None,
            span: def.span.decode(source)?,
        });
    }
    Ok(definitions)
}

impl Initializer {
    pub(super) fn encode(field: &FieldValue) -> Result<Self, &'static str> {
        let FieldValueOrigin::Explicit { span } = field.origin else {
            return Err("expected an explicit field initializer");
        };
        Ok(Self {
            field: field.id.0,
            span: SourceRange::encode(span)?,
            value: encode_value(&field.value)?,
        })
    }
}

impl Decoder<'_> {
    pub(super) fn construct(
        &mut self,
        span: Span,
        record: usize,
        base: Option<Box<Node<Value>>>,
        fields: Vec<Initializer>,
    ) -> Result<(Type, ExprKind), &'static str> {
        let def = get(self.records, record)?;
        def.check_fields(base.is_some(), fields.iter().map(|f| f.field))?;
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
        for field in fields {
            let declared = &def.fields[field.field];
            let value = self.typed_value(field.value, declared.ty)?;
            if !range.contains(&field.span)
                || !field.span.contains(&SourceRange::encode(value.span)?)
                || previous.is_some_and(|s| !s.precedes(&field.span))
            {
                return Err("invalid field initializer position");
            }
            values.push(FieldValue {
                id: FieldId(field.field),
                name: declared.name.clone(),
                value,
                origin: FieldValueOrigin::Explicit {
                    span: field.span.decode(self.source)?,
                },
            });
            previous = Some(field.span);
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
