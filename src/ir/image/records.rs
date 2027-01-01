//! Record and field ids are indices into declaration order. Constructors
//! keep the evaluation order instead, including the optional base copy.
use super::*;
use crate::ir::{FieldDefinition, FieldId, FieldValue, FieldValueOrigin, TypeDefinition, TypeId};
use functions::SourceRange;

// IR 21 and VM 16 readers reject larger declaration tables.
const LEGACY_RECORDS: usize = 64;
const LEGACY_FIELDS: usize = 64;
pub(super) const MAX_DEPTH: usize = 8;
mod display;
mod variants;
pub(super) use display::{Part, check_display};
pub(super) use variants::{Fact, Input, failure_code, tag_test};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default: Option<SourceRange>,
}

// The path is stored in declaration order from the root to the array.
// Carry the spelling as well as the field number. Loading moves each name
// into the restored instruction instead of expanding repeated short IDs.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct FixedPath(Vec<FixedField>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FixedField {
    record: usize,
    field: usize,
    name: String,
}

impl FixedPath {
    pub(super) fn encode(path: &[crate::ir::FixedField]) -> Self {
        Self(
            path.iter()
                .map(|f| FixedField {
                    record: f.type_id.0,
                    field: f.field_id.0,
                    name: f.field_name.clone(),
                })
                .collect(),
        )
    }

    pub(super) fn check(
        &self,
        records: &[Record],
        mut owner: ValueType,
        array: Fixed,
    ) -> Result<(), &'static str> {
        if self.0.is_empty() || self.0.len() > MAX_DEPTH {
            return Err("invalid fixed array field depth");
        }
        for item in &self.0 {
            if owner
                != (ValueType::Record {
                    record: item.record,
                })
            {
                return Err("wrong record in fixed array field path");
            }
            let def = get(records, item.record)?;
            let field = def
                .fields
                .get(item.field)
                .ok_or("unknown fixed array field")?;
            if def.variants.is_some() || field.name != item.name {
                return Err("invalid fixed array field");
            }
            owner = field.ty;
        }
        if owner != ValueType::Array(array) {
            return Err("fixed array field type mismatch");
        }
        Ok(())
    }

    pub(super) fn decode(self) -> Vec<crate::ir::FixedField> {
        self.0
            .into_iter()
            .map(|f| crate::ir::FixedField {
                type_id: TypeId(f.record),
                field_id: FieldId(f.field),
                field_name: f.name,
            })
            .collect()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Initializer {
    field: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    generated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    default: bool,
    span: SourceRange,
    pub(super) value: Node<Value>,
}

pub(super) fn encode(program: &Program) -> Result<Vec<Record>, &'static str> {
    let mut records = Vec::new();
    for def in &program.type_definitions {
        let mut fields = Vec::new();
        for f in &def.fields {
            fields.push(Field {
                default: f
                    .default
                    .as_ref()
                    .map(|e| SourceRange::encode(e.span))
                    .transpose()?,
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

// The parser gives each literal a number in its source module. Imported
// functions additionally carry the same module prefix as named functions.
pub(super) fn closure_name(name: &str) -> bool {
    fn number(s: &str) -> bool {
        s.parse::<usize>().is_ok_and(|n| n.to_string() == s)
    }
    let local = match name.strip_prefix("module_").and_then(|n| n.split_once('_')) {
        Some((module, local)) if number(module) => local,
        _ => name,
    };
    local.strip_prefix("$closure_").is_some_and(number)
}

// A closure can be declared in the caller and invoked inside a library.
// Match the saved parameters to their source names, including equal-width
// names of equal-typed captures. The two loaders share this check.
pub(super) fn check_closure_sources<'a, P: Iterator<Item = &'a str>>(
    records: &[Record],
    sources: &SourceMap,
    enabled: bool,
    functions: impl Iterator<Item = (&'a str, &'a SourceRange, bool, P)>,
) -> Result<(), &'static str> {
    let mut closures = HashMap::new();
    for record in records.iter().filter(|r| r.is_function_value()) {
        for (name, fields) in record.candidate_fields() {
            if closure_name(name)
                && (!enabled || closures.insert(name, &record.fields[fields]).is_some())
            {
                return Err("unexpected or repeated closure candidate");
            }
        }
    }
    for (name, declaration, is_source, mut params) in functions {
        if !closure_name(name) {
            continue;
        }
        let fields = closures.remove(name).ok_or("unknown closure declaration")?;
        if !is_source || declaration.is_empty() {
            return Err("invalid closure declaration");
        }
        let source = declaration.source(sources)?;
        for field in fields {
            if !declaration.contains(&field.span) {
                return Err("capture outside closure declaration");
            }
            let text = sources
                .slice(field.span.decode(source)?)
                .ok_or("missing capture source")?;
            let end = text
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count();
            if end == 0 || params.next() != Some(&text[..end]) {
                return Err("capture parameter does not match source");
            }
        }
    }
    if !closures.is_empty() {
        return Err("missing closure declaration");
    }
    Ok(())
}

fn check_candidate_count(count: usize) -> Result<(), &'static str> {
    if (1..=crate::parser::MAX_SYNTAX_NESTING).contains(&count) {
        Ok(())
    } else {
        Err("invalid number of function value candidates")
    }
}

impl Record {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn is_stop_result(&self, stop: usize) -> bool {
        let [tag, ok, err] = self.fields.as_slice() else {
            return false;
        };

        let qualified = crate::modules::qualified_name(
            crate::source::SourceId::from_index(self.span.file as usize),
            "Result",
        );
        let internal = self.name.strip_prefix("$protected_result_");
        let result = match (internal, ok.ty) {
            (Some("slice_window"), ty) => ty.is_window(),
            (_, ValueType::Scalar(Scalar::String)) => false,
            (Some(name), ValueType::Scalar(ty)) => name == <&'static str>::from(ty),
            (None, ValueType::Scalar(_)) => self
                .name
                .strip_prefix("$enum_")
                .and_then(|s| s.split_once('_'))
                .is_some_and(|(n, name)| n.parse::<usize>().is_ok() && name == qualified),
            _ => false,
        };
        result
            && matches!(self.variants.as_deref(),Some([a,b]) if a=="Ok" && b=="Err")
            && tag.name == "$tag"
            && tag.ty == Scalar::I64.into()
            && ok.name == "$Ok$value"
            && err.name == "$Err$error"
            && err.ty == (ValueType::Record { record: stop })
    }

    fn is_tuple(&self) -> bool {
        crate::ast::is_tuple_type(&self.name)
    }

    pub(super) fn capture_site(&self, file: u32, start: u32, end: u32) -> bool {
        // Candidate names are sorted, but their declarations may be in
        // different files. Only a single candidate's captures follow byte order.
        self.candidate_fields().any(|(_, range)| {
            let fields = &self.fields[range];
            fields
                .binary_search_by_key(&start, |f| f.span.start)
                .is_ok_and(|i| {
                    fields[i].span.file == file && start < end && end < fields[i].span.end
                })
        })
    }

    pub(super) fn field_span(&self, field: usize) -> Option<&SourceRange> {
        self.fields.get(field).map(|f| &f.span)
    }

    pub(super) fn is_function_value(&self) -> bool {
        self.name.starts_with("$fn_") && self.variants.is_some()
    }

    // Field zero is the tag. Each candidate owns a contiguous, possibly
    // empty range. check_variants validates the ordering before we use it.
    pub(super) fn candidate_fields(&self) -> impl Iterator<Item = (&str, std::ops::Range<usize>)> {
        let mut first = 1;
        self.variants.iter().flatten().map(move |name| {
            let start = first;
            first += self.fields[start..].partition_point(|field| {
                field
                    .name
                    .strip_prefix('$')
                    .and_then(|s| s.strip_prefix(name.as_str()))
                    .is_some_and(|suffix| suffix.starts_with("$$capture_"))
            });
            (name.as_str(), start..first)
        })
    }

    pub(super) fn payload_variant(&self, field: usize) -> Option<&str> {
        let name = self.fields.get(field)?.name.strip_prefix('$')?;
        if self.is_function_value() {
            return name.rsplit_once("$$capture_").map(|(target, _)| target);
        }
        name.split_once('$').map(|(name, _)| name)
    }

    pub(super) fn field_types(&self) -> impl Iterator<Item = ValueType> + '_ {
        self.fields.iter().map(|f| f.ty)
    }

    // A copy of scalar fields and fixed rows begins with one borrow. Count
    // the projections and string retains preceding its first row loop.
    pub(super) fn fixed_copy_prefix(&self) -> Option<(usize, usize)> {
        if self.variants.is_some() {
            return None;
        }
        let mut first = None;
        let mut retains = 0;
        let mut rows = 0;
        for (i, ty) in self.field_types().enumerate() {
            match ty {
                ValueType::Scalar(s) => {
                    if first.is_none() && s == Scalar::String {
                        retains += 1;
                    }
                }
                ValueType::Array(a) if a.element.dynamic_row() => {
                    first.get_or_insert(i);
                    rows += 1;
                }
                _ => return None,
            }
        }
        // A single row following plain projections uses the standalone check.
        let first = first?;
        (rows > 1 || retains > 0).then_some((first, retains))
    }

    pub(super) fn default_span(&self, id: usize) -> Option<&SourceRange> {
        self.fields.get(id)?.default.as_ref()
    }

    pub(super) fn field(&self, id: usize) -> Result<ValueType, &'static str> {
        self.fields.get(id).map(|f| f.ty).ok_or("unknown field id")
    }
}

pub(super) fn get(records: &[Record], id: usize) -> Result<&Record, &'static str> {
    records.get(id).ok_or("unknown record id")
}

// A destructuring declaration evaluates its right-hand side into a single
// immutable tuple. The following bindings project fields from this value.
pub(super) fn check_unpack(
    records: &[Record],
    name: &str,
    ty: ValueType,
    mutable: bool,
) -> Result<(), &'static str> {
    if let Some(index) = name.strip_prefix("$unpack_")
        && (mutable
            || !index.parse::<usize>().is_ok_and(|i| i.to_string() == index)
            || !matches!(ty, ValueType::Record { record } if get(records, record)?.is_tuple()))
    {
        return Err("invalid tuple unpack binding");
    }
    Ok(())
}

impl ValueType {
    // A fixed string array uses the same tag guard as a single string.
    // Its manager must visit every element of the selected field.
    fn enum_strings(self) -> bool {
        self == Scalar::String.into()
            || matches!(self, Self::Array(a) if Self::from(a.element) == Scalar::String.into())
    }

    fn dynamic_field(self) -> bool {
        matches!(self, Self::Dynamic { .. })
            || matches!(self, Self::Array(a) if a.element.dynamic_row())
    }

    pub(super) fn contains_dynamic(self, layouts: &[Layout]) -> bool {
        self.dynamic_field()
            || self
                .record_id()
                .and_then(|id| layouts.get(id))
                .is_some_and(|layout| layout.contains_dynamic)
    }

    pub(super) fn record_id(self) -> Option<usize> {
        match self {
            Self::Record { record } => Some(record),
            Self::Array(a) => a.element.record(),
            Self::Dynamic { dynamic } => dynamic.record(),
            Self::Scalar(_) => None,
        }
    }
    pub(super) fn check_record(self, records: &[Record]) -> Result<(), &'static str> {
        if let Some(record) = self.record_id() {
            get(records, record)?;
        }
        Ok(())
    }
}

// The source and JSON byte limits bound the table itself. The expansion
// check below bounds the memory needed for each value.
pub(super) fn formats(records: &[Record], display: bool) -> (u16, u16) {
    if records
        .iter()
        .flat_map(|d| &d.fields)
        .any(|f| f.default.is_some())
    {
        (IR_DEFAULTS, VM_DEFAULTS)
    } else if display
        || records.len() > LEGACY_RECORDS
        || records
            .iter()
            .any(|def| def.variants.is_some() || def.fields.len() > LEGACY_FIELDS)
    {
        (IR_VARIANTS, VM_VARIANTS)
    } else {
        (IR_RECORDS, VM_RECORDS)
    }
}

#[derive(Clone, Default)]
pub(super) struct Layout {
    items: usize,
    pub(super) bytes: u64,
    pub(super) contains_dynamic: bool,
    // Direct fields whose values need a retain/release, including child records.
    pub(super) managed_fields: Vec<usize>,
}

// In a pushed record's array field, copy_owned binds each element once
// unless that element owns another dynamic array. A nested enum can hold
// strings, so use the validated layout for both the IR and VM checks.
pub(super) fn copied_row_needs_retain(
    layouts: &[Layout],
    record: usize,
) -> Result<bool, &'static str> {
    let layout = layouts.get(record).ok_or("unknown record id")?;
    if layout.contains_dynamic {
        return Err("unsupported push field: array elements own dynamic arrays");
    }
    Ok(!layout.managed_fields.is_empty())
}

impl Layout {
    // Copies retain in declaration order. Destruction unwinds in reverse.
    pub(super) fn check_visits(
        &self,
        retain: bool,
        variant: Option<(&Record, &str)>,
        actual: impl Iterator<Item = Option<usize>>,
    ) -> Result<(), &'static str> {
        let fields = self
            .managed_fields
            .iter()
            .copied()
            .filter(|&id| {
                variant.is_none_or(|(record, name)| record.payload_variant(id) == Some(name))
            })
            .map(Some);
        let valid = if retain {
            actual.eq(fields)
        } else {
            actual.eq(fields.rev())
        };
        if !valid {
            return Err("record manager must visit every owned field once in order");
        }
        Ok(())
    }
}

// Resolve leaves first so forward references work. Counting a shared type
// once per occurrence bounds the size of the value, even for a diamond.
pub(super) fn validate(
    records: &[Record],
    version_has_records: bool,
    references: &generics::References,
) -> Result<Vec<Layout>, &'static str> {
    if records.is_empty() == version_has_records {
        return Err("invalid record table for image format");
    }
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let mut names = HashSet::new();
    let mut tuples = HashSet::new();
    for def in records {
        validate_name(&def.name)?;
        if def.name.starts_with("$tuple_")
            && (def.name != format!("$tuple_{}", tuples.len())
                || def.variants.is_some()
                || def.fields.is_empty()
                || !tuples.insert(def.field_types().collect::<Vec<_>>()))
        {
            return Err("invalid or duplicate tuple type");
        }
        if !names.insert(&def.name) {
            return Err("duplicate type name");
        }
        def.check_variants(references)?;
        let callable = def.is_function_value();
        let mut fields = HashSet::new();
        let mut previous: Option<&SourceRange> = None;
        for (index, f) in def.fields.iter().enumerate() {
            validate_name(&f.name)?;
            if def.is_tuple()
                && (f.name != format!("_{index}")
                    || f.default.is_some()
                    || f.span.is_empty()
                    || f.span.start <= def.span.start
                    || f.span.end >= def.span.end)
            {
                return Err("invalid tuple element declaration");
            }
            f.ty.check_record(records)?;
            if let Some(default) = &f.default
                && (def.variants.is_some() || default.is_empty() || !f.span.contains(default))
            {
                return Err("invalid field default declaration");
            }
            if !fields.insert(&f.name)
                || (!callable
                    && (!def.span.contains(&f.span)
                        || previous.is_some_and(|last| !last.precedes(&f.span))))
            {
                return Err("invalid field declaration");
            }
            previous = Some(&f.span);
        }
    }
    let mut sizes = vec![Layout::default(); records.len()];
    for _ in 0..MAX_DEPTH {
        let previous = sizes.clone();
        'record: for (i, def) in records.iter().enumerate() {
            if sizes[i].items != 0 {
                continue;
            }
            let mut size = 0;
            let mut bytes = 0;
            let mut managed_fields = Vec::new();
            for (id, f) in def.fields.iter().enumerate() {
                if f.ty.managed(&previous) {
                    managed_fields.push(id);
                }
                let copies = match f.ty {
                    ValueType::Array(a) => a.element.fixed_items(a.length),
                    _ => 1,
                };
                let count = match f.ty.record_id() {
                    Some(record) if previous[record].items == 0 => continue 'record,
                    Some(_) if f.ty.dynamic_field() => 1,
                    Some(record) => previous[record].items,
                    None => 1,
                };
                // Both factors were already checked against MAX_FIXED_ITEMS.
                size += copies * count;
                bytes += crate::ir::element_width_by(&f.ty.ir(), |id| previous[id.0].bytes);
                if size > element::MAX_FIXED_ITEMS {
                    return Err("too many record elements");
                }
            }
            sizes[i] = Layout {
                items: size.max(1),
                bytes,
                contains_dynamic: def.field_types().any(|ty| ty.contains_dynamic(&previous)),
                managed_fields,
            };
        }
        if sizes.iter().all(|s| s.items != 0) {
            return Ok(sizes);
        }
    }
    Err("cyclic or deeply nested record")
}

// Pick the earliest format that retains the declarations and the kinds
// of array that actually occur on this route.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Data {
    Basic,
    Static,
    Expressions,
    RecordRows,
    Extended,
    StandardSources,
    Slices,
    Utf8,
    Stdin,
    Arguments,
    Files,
    Equality,
    BundledAllowance,
    Process,
    Flush,
    MultiFile,
    LargeProject,
    ProcessTasks,
    WideBundle,
    WideArrays,
    NumericConversions,
    ConstantMatches,
    TypedConstants,
    Clock,
    ProcessSessions,
    ValueSelection,
    ConstantOperations,
    ConstantFunctions,
    MatchArguments,
    TextFunctions,
    RecordFunctions,
    EnumFunctions,
    FunctionDispatch,
    StopCapture,
    FixedFieldSlices,
    BorrowedRecords,
    GenericFunctionValues,
    BorrowedFunctionValues,
    DirectDispatch,
}

impl Data {
    pub(super) fn with_values(self, values: crate::ir::constant_usage::Values) -> Self {
        use crate::ir::constant_usage::Values;
        match values {
            Values::Scalars => self,
            Values::Text => self.max(Self::TextFunctions),
            Values::Records => self.max(Self::RecordFunctions),
            Values::Enums => self.max(Self::EnumFunctions),
        }
    }

    pub(super) fn with_functions(self, has_const_fn: bool) -> Self {
        if has_const_fn {
            self.max(Self::ConstantFunctions)
        } else {
            self
        }
    }

    pub(super) fn new(
        constants: &[constants::Declaration],
        entry: &str,
        imports: &[sources::ImportedFile],
    ) -> Self {
        if constants.iter().any(|c| c.match_expression.is_some()) {
            return Self::MatchArguments;
        }
        if constants.iter().any(|c| c.evaluation_steps.is_some()) {
            return Self::ConstantFunctions;
        }
        if constants.iter().any(|c| c.checked_expression.is_some()) {
            return Self::ConstantOperations;
        }
        if constants.iter().any(constants::Declaration::needs_data) {
            return Self::TypedConstants;
        }
        if constants.iter().any(constants::Declaration::is_match) {
            return Self::ConstantMatches;
        }
        // Older loaders do not recognize byte lookups from the decimal parser.
        if imports.iter().any(|file| file.is_module("std:num::float")) {
            return Self::NumericConversions;
        }
        // A declaration can be unused, or lowered entirely to literal VM operands.
        if constants.iter().any(constants::Declaration::is_array) {
            return Self::WideArrays;
        }
        let bytes = sources::total_bytes(entry, imports);
        if bytes > MAX_SOURCE_BYTES {
            let user = sources::user_bytes(entry, imports);
            return if bytes - user > MAX_SOURCE_BYTES {
                Self::WideBundle
            } else if user > MULTI_FILE_BYTES || sources::has_wide_user_file(entry, imports) {
                Self::LargeProject
            } else if user > MAX_SOURCE_BYTES {
                Self::MultiFile
            } else {
                Self::BundledAllowance
            };
        }
        // std:num reads decimal digits with the bundled byte lookup. Earlier
        // readers only accept that operation inside std:string.
        if imports.iter().any(|file| file.is_module("std:num")) {
            Self::Arguments
        } else if imports.iter().any(sources::ImportedFile::is_standard) {
            Self::StandardSources
        } else if bytes > LEGACY_BYTES {
            Self::Extended
        } else {
            constants::data_version(constants)
        }
    }

    pub(super) fn include(
        &mut self,
        ty: ValueType,
        layouts: Option<&[Layout]>,
    ) -> Result<(), &'static str> {
        let (element, outer) = match ty {
            ValueType::Array(a) => (a.element, Some(a.length)),
            ValueType::Dynamic { dynamic } => (dynamic, None),
            _ => return Ok(()),
        };
        if outer.is_some_and(|n| n > LEGACY_ARRAY_LEN) || element.has_wide_dimension() {
            *self = (*self).max(Self::WideArrays);
        }
        let Some(id) = element.record() else {
            return Ok(());
        };
        if let Some(layouts) = layouts {
            let record = layouts.get(id).ok_or("unknown array record")?;
            if element.leaf_count(outer.unwrap_or(1)) * record.items > element::MAX_FIXED_ITEMS {
                return Err("too many elements in an array of records");
            }
        }
        *self = if outer.is_none() || element.dynamic_row() {
            (*self).max(Self::RecordRows)
        } else {
            (*self).max(Self::Static)
        };
        Ok(())
    }

    // Older readers can index fixed arrays of records, but cannot call
    // a record display helper for each element.
    pub(super) fn include_display(&mut self, ty: ValueType) {
        if matches!(ty, ValueType::Array(a) if a.element.record().is_some()) {
            *self = (*self).max(Self::RecordRows);
        }
    }

    pub(super) fn formats(
        self,
        records: &[Record],
        origins: &[generics::Origin],
        owned: impl FnOnce() -> bool,
    ) -> Option<(u16, u16)> {
        let mut required = self;
        if origins.iter().any(generics::Origin::has_record_constraint)
            || records
                .iter()
                .any(|r| r.is_function_value() && crate::generics::has_borrowed_inputs(r.name()))
        {
            required = required.max(Self::BorrowedFunctionValues);
        } else if records.iter().any(|r| {
            r.is_function_value()
                && r.variants
                    .iter()
                    .flatten()
                    .any(|n| n.starts_with(generics::FUNCTION_PREFIX))
        }) {
            required = required.max(Self::GenericFunctionValues);
        }
        if required < Self::ConstantOperations && records.iter().any(Record::is_tuple) {
            return Some((IR_TUPLES, VM_TUPLES));
        }
        if required < Self::BundledAllowance && has_enum_arrays(records) {
            return Some((IR_ENUM_ARRAYS, VM_ENUM_ARRAYS));
        }
        // A string in one variant requires retain/release guarded by its tag.
        let owned = records
            .iter()
            .flat_map(Record::field_types)
            .any(|ty| ty.managed(&[]))
            && owned();
        if owned
            && records
                .iter()
                .any(|r| r.variants.is_some() && r.field_types().any(ValueType::enum_strings))
        {
            required = required.max(Self::Utf8);
        }
        match required {
            Self::MultiFile => Some((IR_MULTI_FILE, VM_MULTI_FILE)),
            Self::LargeProject => Some((IR_LARGE_PROJECT, VM_LARGE_PROJECT)),
            Self::Flush => Some((IR_FLUSH, VM_FLUSH)),
            Self::ProcessTasks => Some((IR_PROCESS_TASKS, VM_PROCESS_TASKS)),
            Self::WideBundle => Some((IR_WIDE_BUNDLE, VM_WIDE_BUNDLE)),
            Self::WideArrays => Some((IR_WIDE_ARRAYS, VM_WIDE_ARRAYS)),
            Self::Clock => Some((IR_CLOCK, VM_CLOCK)),
            Self::ProcessSessions => Some((IR_PROCESS_SESSIONS, VM_PROCESS_SESSIONS)),
            Self::ValueSelection => Some((IR_VALUE_SELECTION, VM_VALUE_SELECTION)),
            Self::MatchArguments => Some((IR_MATCH_ARGUMENTS, VM_MATCH_ARGUMENTS)),
            Self::TextFunctions => Some((IR_TEXT_FUNCTIONS, VM_TEXT_FUNCTIONS)),
            Self::RecordFunctions => Some((IR_RECORD_FUNCTIONS, VM_RECORD_FUNCTIONS)),
            Self::EnumFunctions => Some((IR_ENUM_FUNCTIONS, VM_ENUM_FUNCTIONS)),
            Self::FunctionDispatch => Some((IR_FUNCTION_DISPATCH, VM_FUNCTION_DISPATCH)),
            Self::GenericFunctionValues => {
                Some((IR_GENERIC_FUNCTION_VALUES, VM_GENERIC_FUNCTION_VALUES))
            }
            Self::BorrowedFunctionValues => {
                Some((IR_BORROWED_FUNCTION_VALUES, VM_BORROWED_FUNCTION_VALUES))
            }
            Self::DirectDispatch => Some((IR_DIRECT_DISPATCH, VM_DIRECT_DISPATCH)),
            Self::StopCapture => Some((IR_STOP_CAPTURE, VM_STOP_CAPTURE)),
            Self::FixedFieldSlices => Some((IR_FIXED_FIELD_SLICES, VM_FIXED_FIELD_SLICES)),
            Self::BorrowedRecords => Some((IR_BORROWED_RECORDS, VM_BORROWED_RECORDS)),
            Self::ConstantFunctions => Some((IR_CONSTANT_FUNCTIONS, VM_CONSTANT_FUNCTIONS)),
            Self::ConstantOperations => Some((IR_CONSTANT_OPERATIONS, VM_CONSTANT_OPERATIONS)),
            Self::TypedConstants => Some((IR_DATA_CONSTANTS, VM_DATA_CONSTANTS)),
            Self::ConstantMatches => Some((IR_CONSTANT_MATCHES, VM_CONSTANT_MATCHES)),
            Self::NumericConversions => Some((IR_NUMERIC_CONVERSIONS, VM_NUMERIC_CONVERSIONS)),
            Self::Process => Some((IR_PROCESS, VM_PROCESS)),
            Self::BundledAllowance => Some((IR_BUNDLED, VM_BUNDLED)),
            Self::Equality => Some((IR_EQUALITY, VM_EQUALITY)),
            Self::Files => Some((IR_FILES, VM_FILES)),
            Self::Arguments => Some((IR_ARGUMENTS, VM_ARGUMENTS)),
            Self::Stdin => Some((IR_STDIN, VM_STDIN)),
            Self::Slices => Some((IR_SLICES, VM_SLICES)),
            Self::Utf8 => Some((IR_UTF8, VM_UTF8)),
            Self::StandardSources => Some((IR_STANDARD_SOURCES, VM_STANDARD_SOURCES)),
            Self::Extended => Some((IR_CONVERSIONS, VM_CONVERSIONS)),
            _ if has_array_fields(records) => Some((IR_ARRAY_FIELDS, VM_ARRAY_FIELDS)),
            _ if owned => Some((IR_OWNED_FIELDS, VM_OWNED_FIELDS)),
            Self::RecordRows => Some((IR_RECORD_ROWS, VM_RECORD_ROWS)),
            Self::Expressions => Some((IR_CONSTANT_EXPRESSIONS, VM_CONSTANT_EXPRESSIONS)),
            Self::Static => Some((IR_STATIC_DATA, VM_STATIC_DATA)),
            Self::Basic => None,
        }
    }
}

pub(super) fn has_enum_arrays(records: &[Record]) -> bool {
    records.iter().any(Record::has_array_payload)
}

pub(super) fn has_array_fields(records: &[Record]) -> bool {
    records
        .iter()
        .flat_map(Record::field_types)
        .any(ValueType::dynamic_field)
}

pub(super) fn program_arrays(
    program: &Program,
    layouts: Option<&[Layout]>,
    mut data: Data,
) -> Result<Data, &'static str> {
    data = data.with_values(crate::ir::constant_usage::Values::required(program));
    let mut check = |ty: &Type, display: bool| -> Result<(), &'static str> {
        if matches!(ty, Type::Array { .. } | Type::DynamicArray { .. }) {
            let ty = ValueType::from_ir(ty)?;
            data.include(ty, layouts)?;
            if display {
                data.include_display(ty);
            }
        }
        Ok(())
    };
    for d in &program.type_definitions {
        for f in &d.fields {
            check(&f.ty, false)?;
        }
    }
    use crate::ir::LoweringKind;
    let mut required = Data::Basic;
    for f in &program.function_definitions {
        if f.lowering == Some(LoweringKind::StopCapture) {
            required = required.max(Data::StopCapture);
        } else if f.lowering == Some(LoweringKind::FunctionDispatch) {
            // Check the candidate count before either writer encodes the variants.
            let Some(Type::Named(id)) = f.parameters.first().map(|p| &p.ty) else {
                return Err("missing dispatch signature");
            };
            let signature = program
                .type_definitions
                .get(id.0)
                .ok_or("unknown dispatch signature")?;
            check_candidate_count(signature.variants.as_ref().map_or(0, Vec::len))?;
            required = required.max(if f.direct_dispatch() {
                Data::DirectDispatch
            } else {
                Data::FunctionDispatch
            });
        } else if f.lowering == Some(LoweringKind::IfValue) {
            required = required.max(Data::ValueSelection);
        } else if f.lowering == Some(LoweringKind::AggregateEquality) {
            required = required.max(Data::Equality);
        } else if f.lowering == Some(LoweringKind::SliceView) {
            required = required.max(Data::Slices);
        }
        let display = f.lowering == Some(LoweringKind::AggregateDisplay);
        for p in &f.parameters {
            if p.borrow.is_some() {
                required = required.max(match p.ty {
                    Type::Named(_) => Data::BorrowedRecords,
                    Type::DynamicArray { .. } => Data::Slices,
                    _ => return Err("invalid borrowed parameter type"),
                });
            }
            check(&p.ty, display)?;
        }
        if let crate::ir::ReturnType::Value(result) = &f.return_type {
            check(result, false)?;
        }
    }
    let mut result = Ok(());
    let mut statements = Data::Basic;
    crate::ir::visit_program(
        program,
        &mut |e| {
            required = required.max(match e.kind {
                ExprKind::MonotonicNs => Data::Clock,
                ExprKind::ArgumentCount | ExprKind::ArgumentGet { .. } => Data::Arguments,
                ExprKind::ProcessRun { .. } => Data::Process,
                ExprKind::Task { operation, .. }
                    if process::Task::try_from(operation).is_ok_and(process::Task::is_session) =>
                {
                    Data::ProcessSessions
                }
                ExprKind::Task { .. } => Data::ProcessTasks,
                ExprKind::ReadLine { .. } => Data::Stdin,
                ExprKind::FileReadText { .. } | ExprKind::FileReadBytes { .. } => Data::Files,
                ExprKind::StringFromUtf8Bytes { .. } => Data::Utf8,
                ExprKind::BorrowFixed { ref path, .. } if !path.is_empty() => {
                    Data::FixedFieldSlices
                }
                ExprKind::BorrowFixed { .. } => Data::Slices,
                ExprKind::ConvertNumeric { .. } => Data::NumericConversions,
                ExprKind::ConvertInteger {
                    syntax: ConversionSyntax::Compact | ConversionSyntax::Explicit,
                    ..
                } => Data::Extended,
                _ => Data::Basic,
            });
            if result.is_ok() {
                result = check(&e.ty, false);
            }
        },
        &mut |s| {
            statements = statements.max(match s.kind {
                StatementKind::Flush => Data::Flush,
                StatementKind::FileWriteNew { .. } | StatementKind::FileWriteBytesNew { .. } => {
                    Data::Files
                }
                _ => Data::Basic,
            });
        },
    );
    result?;
    Ok(data.max(required).max(statements))
}

// Older images used [0..0] of a one-element array for inactive payloads.
// Keep reading their generated records, which can contain empty scalar
// arrays. check_fields verifies the values and this check limits the layout.
pub(super) fn permits_record_seed(array: Fixed, records: &[Record]) -> bool {
    array.length == 1
        && !array.element.nested()
        && array
            .element
            .record()
            .and_then(|i| records.get(i))
            .is_some_and(|r| {
                r.variants.is_none()
                    && r.fields.iter().all(|f| {
                        f.default.is_none()
                            && match f.ty {
                                ValueType::Scalar(_) => true,
                                ValueType::Dynamic { dynamic } => {
                                    matches!(ValueType::from(dynamic), ValueType::Scalar(_))
                                }
                                _ => false,
                            }
                    })
            })
}

pub(super) fn check_ownership(records: &[Record], layouts: &[Layout]) -> Result<(), &'static str> {
    for (def, layout) in records.iter().zip(layouts) {
        if def.variants.is_some()
            && layout.managed_fields.iter().any(|&i| {
                let ty = def.fields[i].ty;
                !ty.enum_strings()
                    && !matches!(ty, ValueType::Dynamic { .. } | ValueType::Record { .. })
            })
        {
            return Err("unsupported managed field in enum payload");
        }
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
        let span = def.span.decode(source)?;
        if def.is_tuple()
            && !sources
                .slice(span)
                .is_some_and(|s| s.starts_with('(') && s.ends_with(')'))
        {
            return Err("invalid tuple source range");
        }
        let mut fields = Vec::new();
        for (i, f) in def.fields.iter().enumerate() {
            if let Some(default) = &f.default {
                default.decode(source)?;
            }
            fields.push(FieldDefinition {
                id: FieldId(i),
                name: f.name.clone(),
                ty: f.ty.ir(),
                default: None,
                span: f.span.decode(f.span.source(sources)?)?,
            });
        }
        definitions.push(TypeDefinition {
            id: TypeId(id),
            name: def.name.clone(),
            fields,
            generic_origin: None,
            variants: def.variants.clone(),
            span,
        });
    }
    Ok(definitions)
}

impl Initializer {
    pub(super) fn encode(layout: NodeLayout, field: &FieldValue) -> Result<Self, &'static str> {
        let (span, generated, default) = match field.origin {
            FieldValueOrigin::Explicit { span } => (span, false, false),
            FieldValueOrigin::Generated { span } => (span, true, false),
            FieldValueOrigin::Default { definition_span } => (definition_span, false, true),
        };
        Ok(Self {
            field: field.id.0,
            generated,
            default,
            span: SourceRange::encode(span)?,
            value: encode_expr(layout, &field.value)?,
        })
    }
}

impl Decoder<'_> {
    // Ownership lowering can evaluate part of a default before the
    // constructor. Every such temporary must reach a read at the same span.
    pub(super) fn imported_default_statement(
        &mut self,
        node: Node<Operation>,
        result: Option<ValueType>,
    ) -> Result<Statement, &'static str> {
        let source = self
            .sources
            .get(crate::source::SourceId::from_index(node.file as usize))
            .ok_or("unknown source of field default")?;
        let span = checked_span(source, node.file, node.start, node.end)?;
        let range = SourceRange::encode(span)?;
        if !self
            .records
            .iter()
            .flat_map(|r| &r.fields)
            .any(|field| field.default.as_ref().is_some_and(|s| s.contains(&range)))
        {
            return Err("statement outside function source");
        }
        let binding = match &node.op {
            Operation::Bind(nodes::Bind {
                declaration,
                mutable: false,
                ..
            }) if temporary(&declaration.name) => Some(BindingId(declaration.id as usize)),
            Operation::Release(value) | Operation::Retain(value) => {
                let Value::Read(b) = &value.op else {
                    return Err("invalid default cleanup");
                };
                if self.imported_temps.get(&BindingId(b.id() as usize)) != Some(&(span, true)) {
                    return Err("invalid imported default cleanup");
                }
                None
            }
            _ => return Err("unexpected statement in field default"),
        };
        let caller = self.source;
        self.source = source;
        self.default_scope = Some(span);
        let statement = self.statement(node, result)?;
        self.source = caller;
        self.default_scope = None;
        if let Some(id) = binding {
            if !matches!(&statement.kind, StatementKind::Binding { value, .. } if value.span == span)
            {
                return Err("invalid temporary initializer position");
            }
            self.imported_temps.insert(id, (span, false));
        }
        Ok(statement)
    }

    // A use has its own NodeIds, but the expression belongs to the declaring
    // field, possibly in an imported module. Nested defaults enter their own file.
    fn default_expr(&mut self, node: Node<Value>, field: &Field) -> Result<Expr, &'static str> {
        let origin = field.default.as_ref().ok_or("missing field default")?;
        let source = origin.source(self.sources)?;
        let span = origin.decode(source)?;
        let caller = self.source;
        let previous = self.default_scope.replace(span);
        self.source = source;
        let value = self.typed_value(node, field.ty)?;
        self.source = caller;
        self.default_scope = previous;
        if value.span != span {
            return Err("wrong field default expression");
        }
        Ok(value)
    }

    pub(super) fn restore_defaults(
        &mut self,
        definitions: &mut [TypeDefinition],
        defaults: Vec<Node<Value>>,
    ) -> Result<(), &'static str> {
        let mut nodes = defaults.into_iter();
        for (record, definition) in self.records.iter().zip(definitions) {
            for (field, item) in record.fields.iter().zip(&mut definition.fields) {
                if field.default.is_some() {
                    let node = nodes.next().ok_or("missing field default expression")?;
                    item.default = Some(self.default_expr(node, field)?);
                }
            }
        }
        if nodes.next().is_some() {
            return Err("unexpected field default expression");
        }
        Ok(())
    }

    // The builder freezes every field in declaration order. Explicit fields
    // and defaults belong to the initializer, including the enum's active tag.
    pub(super) fn frozen_record(
        &mut self,
        span: Span,
        record: usize,
        fields: Vec<Initializer>,
    ) -> Result<(Type, ExprKind), &'static str> {
        let def = get(self.records, record)?;
        if fields.len() != def.fields.len() {
            return Err("incomplete frozen record");
        }
        self.reserve_constant_bytes(
            def.name.len() + def.fields.iter().map(|f| f.name.len()).sum::<usize>(),
        )?;
        let mut values = Vec::with_capacity(fields.len());
        for (id, (field, declared)) in fields.into_iter().zip(&def.fields).enumerate() {
            if field.field != id
                || field.default
                || !field.generated
                || field.span != SourceRange::encode(span)?
            {
                return Err("invalid frozen field origin");
            }
            let value = self.frozen(field.value)?;
            if value.ty != declared.ty.ir() || value.span != span {
                return Err("invalid frozen field");
            }
            values.push(FieldValue {
                id: FieldId(id),
                name: declared.name.clone(),
                origin: FieldValueOrigin::Generated { span },
                value,
            });
        }
        Ok((
            Type::Named(TypeId(record)),
            ExprKind::Construct {
                type_id: TypeId(record),
                type_name: def.name.clone(),
                base: None,
                fields: values,
            },
        ))
    }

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
        let stop = self.stop.filter(|_| self.capture_value == Some(id));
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
            let (value, origin) = if field.default {
                if field.generated || field.span != declared.span {
                    return Err("invalid default field origin");
                }
                let value = self.default_expr(field.value, declared)?;
                let definition_span = declared.span.decode(declared.span.source(self.sources)?)?;
                (value, FieldValueOrigin::Default { definition_span })
            } else {
                let root = self.capture_value;
                if field.generated
                    && field.field == 2
                    && stop.is_some_and(|s| attempt::result(self.records, record, s))
                {
                    self.capture_value = Some(NodeId(field.value.id as usize));
                }
                let value = self.value_in_field(field.value, field.generated)?;
                self.capture_value = root;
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
                (value, origin)
            };
            inputs.push(Input {
                id: field.field,
                generated: field.generated,
                default: field.default,
                fact: self.fact(&value),
            });
            values.push(FieldValue {
                id: FieldId(field.field),
                name: declared.name.clone(),
                value,
                origin,
            });
        }
        let fact = if def.variants.is_some()
            && self.layouts[record].contains_dynamic
            && base.is_none()
            && values
                .first()
                .is_some_and(|f| matches!(f.value.kind, ExprKind::FieldAccess { .. }))
        {
            // Only the final assignment of a checked copy branch can use
            // a tag read from another value. The ownership pass consumes
            // every pending node before the program can be loaded.
            self.pending_copies.insert(id);
            Fact::Unknown
        } else {
            def.check_fields(
                base.is_some(),
                &inputs,
                self.layouts[record].contains_dynamic,
                stop.map(|stop| (self.records, record, stop, &range)),
            )?
        };
        if def.is_function_value() {
            let tag_site = values
                .first()
                .map(|f| SourceRange::encode(f.value.span))
                .transpose()?;
            self.references
                .check_tag(record, &range, tag_site.as_ref(), &inputs)?;
        }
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
