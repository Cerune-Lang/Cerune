//! Versioned images for programs with scalars, arrays and records.
//! Load checks references, types, limits and source offsets before returning code.
mod attempt;
mod borrows;
mod branches;
mod constants;
mod display;
mod element;
mod fixed;
use element::Element;
use fixed::{Fixed, ValueType};
mod functions;
mod generics;
mod machine;
mod nodes;
mod numeric;
use nodes::NodeLayout;
mod operations;
mod operators;
mod owners;
mod process;
mod records;
mod sources;
pub use machine::{
    VmSaveError, load_vm, save_vm, save_vm_with_sources, save_vm_with_sources_detailed,
};
use operators::Operator;
#[cfg(test)]
mod tests;
use super::{
    AssignmentTarget, BinaryOp, BindingId, Expr, ExprKind, LogicalOp, NodeId, Program, Statement,
    StatementKind, Type,
};
use crate::{
    source::{ConversionSyntax, SourceFile, SourceMap, Span},
    types::IntegerType,
};
use functions::{Call, SavedFunction, Signature, checked_span};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    num::NonZeroU32,
    sync::Arc,
};

/// Maximum byte size for a single serialized image.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const COMPACT_BYTES: usize = 2 * 1024 * 1024;
// A short binding ID may expand to a long name at every read.
const MAX_READ_NAME_BYTES: usize = 2 * 1024 * 1024;
const UTF8_BYTES: usize = 1024 * 1024;
const LARGE_BYTES: usize = 512 * 1024;
const WIDE_BYTES: usize = 128 * 1024;
const DISPLAY_BYTES: usize = 64 * 1024;
const DYNAMIC_BYTES: usize = 32 * 1024;
// IR assigns IDs across all functions, including both generated display
// loops in a copy-and-print example.
const DISPLAY_BINDINGS: usize = 128;
// Formats through IR 30 and VM 25 also cap the total source text at 16 KiB.
const LEGACY_BYTES: usize = 16 * 1024;
/// Maximum UTF-8 bytes for one standard module or a standalone user source.
pub const MAX_SOURCE_BYTES: usize = 32 * 1024;
/// Combined allowance for standard modules verified against this compiler.
pub const MAX_BUNDLED_SOURCE_BYTES: usize = 64 * 1024;
/// Maximum per file when at least two user files are present.
pub const MAX_PROJECT_FILE_BYTES: usize = 64 * 1024;
const MULTI_FILE_BYTES: usize = 64 * 1024;
/// Combined UTF-8 bytes for user files in a multi-file program.
/// Verified standard modules count towards MAX_BUNDLED_SOURCE_BYTES.
pub const MAX_PROJECT_SOURCE_BYTES: usize = 192 * 1024;

/// Per-file limit used by the image writer and its diagnostics.
pub fn user_file_byte_limit(sources: &SourceMap) -> usize {
    if sources
        .files()
        .skip(1)
        .any(|f| f.kind() == crate::source::SourceKind::User)
    {
        MAX_PROJECT_FILE_BYTES
    } else {
        MAX_SOURCE_BYTES
    }
}

// Older formats derive their byte allowance from the operations present.
// A wide image has the same overall ceiling as a record or nested array.
fn byte_limit(dynamic: bool, display: bool, wide: bool) -> usize {
    if wide {
        WIDE_BYTES
    } else if display {
        DISPLAY_BYTES
    } else if dynamic {
        DYNAMIC_BYTES
    } else {
        LEGACY_BYTES
    }
}
// Lowering may leave gaps in the original IDs. Never renumber them:
// a replay must point to the same node as execution from source.
const LEGACY_NODES: usize = 64;
const MAX_NODES: usize = 128;
// The retain and release loops add their own origin IDs for every step.
const ARRAY_NODES: usize = 256;
// A dynamic array copy expands into a second allocation and fill loop.
const DYNAMIC_NODES: usize = 512;
// A copied matrix needs separate allocation and cleanup loops for the rows.
const NESTED_NODES: usize = 1024;
const WIDE_BINDINGS: usize = 256;
const LEGACY_SLOTS: usize = 64;
const MAX_SLOTS: usize = 256;
const WIDE_FUNCTIONS: usize = 64;
// IDs span the entire program. The VM starts numbering slots at zero in
// each function, so a larger program does not need a larger stack frame.
const LARGE_NODES: usize = 4096;
const LARGE_BINDINGS: usize = 1024;
const LARGE_FUNCTIONS: usize = 128;
const LEGACY_ARRAY_LEN: usize = 64;
const MAX_ARRAY_LEN: usize = 128;
const I64: Type = Type::Integer(IntegerType::I64);
const IR_MODULES: u16 = 19;
const VM_MODULES: u16 = 14;
const IR_NESTED: u16 = 20;
const VM_NESTED: u16 = 15;
const IR_RECORDS: u16 = 21;
const VM_RECORDS: u16 = 16;
const IR_VARIANTS: u16 = 22;
const VM_VARIANTS: u16 = 17;
const IR_DEFAULTS: u16 = 23;
const VM_DEFAULTS: u16 = 18;
const IR_WIDE: u16 = 24;
const VM_WIDE: u16 = 19;
const IR_GENERICS: u16 = 25;
const VM_GENERICS: u16 = 20;
const IR_STATIC_DATA: u16 = 26;
const VM_STATIC_DATA: u16 = 21;
const IR_CONSTANT_EXPRESSIONS: u16 = 27;
const VM_CONSTANT_EXPRESSIONS: u16 = 22;
const IR_RECORD_ROWS: u16 = 28;
const VM_RECORD_ROWS: u16 = 23;
const IR_OWNED_FIELDS: u16 = 29;
const VM_OWNED_FIELDS: u16 = 24;
const IR_ARRAY_FIELDS: u16 = 30;
const VM_ARRAY_FIELDS: u16 = 25;
const IR_CONVERSIONS: u16 = 31;
const VM_CONVERSIONS: u16 = 26;
const IR_STANDARD_SOURCES: u16 = 32;
const VM_STANDARD_SOURCES: u16 = 27;
const IR_SLICES: u16 = 33;
const VM_SLICES: u16 = 28;
const IR_LARGE: u16 = 34;
const VM_LARGE: u16 = 29;
const IR_UTF8: u16 = 35;
const VM_UTF8: u16 = 30;
const IR_STDIN: u16 = 36;
const VM_STDIN: u16 = 31;
const IR_ARGUMENTS: u16 = 37;
const VM_ARGUMENTS: u16 = 32;
const IR_FILES: u16 = 38;
const VM_FILES: u16 = 33;
const IR_EQUALITY: u16 = 39;
const VM_EQUALITY: u16 = 34;
const IR_COMPACT: u16 = 40;
const IR_ENUM_ARRAYS: u16 = 41;
const VM_ENUM_ARRAYS: u16 = 35;
const IR_BUNDLED: u16 = 42;
const VM_BUNDLED: u16 = 36;
const IR_ORDERED_BINDINGS: u16 = 43;
const VM_EXTENDED_IDS: u16 = 37;
const IR_PROCESS: u16 = 44;
const VM_PROCESS: u16 = 38;
const IR_FLUSH: u16 = 45;
const VM_FLUSH: u16 = 39;
const IR_MULTI_FILE: u16 = 46;
const VM_MULTI_FILE: u16 = 40;
const IR_LARGE_PROJECT: u16 = 47;
const VM_LARGE_PROJECT: u16 = 41;
const IR_PROCESS_TASKS: u16 = 48;
const VM_PROCESS_TASKS: u16 = 42;
// Multi-file programs whose serialized operations exceed 2 MiB. These
// retain the source, ID, and instruction checks of IR 46 and VM 40.
const IR_DENSE_PROJECT: u16 = 49;
const VM_DENSE_PROJECT: u16 = 43;
// The same source sizes as IR 46 / VM 40, with more generated functions
// or higher IDs. The number of bytes in the encoding is independent of IDs.
const IR_PROJECT_IDS: u16 = 50;
const VM_PROJECT_IDS: u16 = 44;
// More than 32 KiB of verified standard sources. A single standard
// module must still fit in 32 KiB. User file limits remain unchanged.
const IR_WIDE_BUNDLE: u16 = 51;
const VM_WIDE_BUNDLE: u16 = 45;
// Wider fixed dimensions and one-dimensional integer array constants.
const IR_WIDE_ARRAYS: u16 = 52;
const VM_WIDE_ARRAYS: u16 = 46;
const IR_NUMERIC_CONVERSIONS: u16 = 53;
const VM_NUMERIC_CONVERSIONS: u16 = 47;
const IR_CONSTANT_MATCHES: u16 = 54;
const VM_CONSTANT_MATCHES: u16 = 48;
// IR 35 with a named encoding over 1 MiB. Its operations and ID limits
// stay the same. A VM image has its own encoding and size check.
const IR_DENSE_UTF8: u16 = 55;
// Typed constants keep their initializer and the complete computed value.
const IR_DATA_CONSTANTS: u16 = 56;
const VM_DATA_CONSTANTS: u16 = 49;
// These formats store the clock read, never the samples of a particular run.
const IR_CLOCK: u16 = 57;
const VM_CLOCK: u16 = 50;
// A small source can produce many specialized functions. These two versions
// change only the byte allowance of IR 43 and VM 37, respectively.
const IR_DENSE_BINDINGS: u16 = 58;
const VM_DENSE_IDS: u16 = 51;
// Interactive process instructions refer to a session created on each run.
const IR_PROCESS_SESSIONS: u16 = 59;
const VM_PROCESS_SESSIONS: u16 = 52;
// Preserve helper functions and source IDs that exceed the largest earlier
// image. The serialized byte limit and per-function VM limits stay unchanged.
const IR_EXPANDED_IDS: u16 = 60;
const VM_EXPANDED_IDS: u16 = 53;
// Keep the expanded ID ranges and share repeated field names across rows.
const IR_ORDERED_PARAMETERS: u16 = 61;
const VM_ORDERED_SLOTS: u16 = 54;
// Preserve a source if expression as an observable branch for both readers.
const IR_VALUE_SELECTION: u16 = 62;
const VM_VALUE_SELECTION: u16 = 55;
// Tuple records use positional initializers and their own display fragments.
const IR_TUPLES: u16 = 63;
const VM_TUPLES: u16 = 56;
// Typed selection and aggregate comparison in constant declarations.
const IR_CONSTANT_OPERATIONS: u16 = 64;
const VM_CONSTANT_OPERATIONS: u16 = 57;
const IR_CONSTANT_FUNCTIONS: u16 = 65;
const VM_CONSTANT_FUNCTIONS: u16 = 58;
const IR_MATCH_ARGUMENTS: u16 = 66;
const VM_MATCH_ARGUMENTS: u16 = 59;
const IR_TEXT_FUNCTIONS: u16 = 67;
const VM_TEXT_FUNCTIONS: u16 = 60;
const IR_RECORD_FUNCTIONS: u16 = 68;
const VM_RECORD_FUNCTIONS: u16 = 61;
const IR_ENUM_FUNCTIONS: u16 = 69;
const VM_ENUM_FUNCTIONS: u16 = 62;
const IR_FUNCTION_DISPATCH: u16 = 70;
const VM_FUNCTION_DISPATCH: u16 = 63;
// Preserve the distinction between source conditions and recovery checks.
const IR_STOP_CAPTURE: u16 = 71;
const VM_STOP_CAPTURE: u16 = 64;
// A field borrow addresses the original record and checks each declared field.
const IR_FIXED_FIELD_SLICES: u16 = 72;
const VM_FIXED_FIELD_SLICES: u16 = 65;
// Named records are passed as one read-only parameter. Only slices carry a window.
const IR_BORROWED_RECORDS: u16 = 73;
const VM_BORROWED_RECORDS: u16 = 66;
// A function value can refer to a concrete generic function even without an invoke.
const IR_GENERIC_FUNCTION_VALUES: u16 = 74;
const VM_GENERIC_FUNCTION_VALUES: u16 = 67;
// A callable keeps each input's passing mode. Record constraints use the same
// format even when the specialized function is only called by name.
const IR_BORROWED_FUNCTION_VALUES: u16 = 75;
const VM_BORROWED_FUNCTION_VALUES: u16 = 68;
// A dispatch with one target and no captures can forward the arguments
// without a match binding. Older readers require the explicit tag copy.
const IR_DIRECT_DISPATCH: u16 = 76;
const VM_DIRECT_DISPATCH: u16 = 69;
const MAX_IR_FORMAT: u16 = IR_DIRECT_DISPATCH;
const MAX_VM_FORMAT: u16 = VM_DIRECT_DISPATCH;

// A missing header means named records. An explicit header must be a string.
fn read_fields<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    format_version: u16,
    semantics_version: u16,
    #[serde(default, skip_serializing_if = "NodeLayout::named")]
    node_fields: NodeLayout,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_fields"
    )]
    parameter_fields: Option<String>,
    #[serde(default = "first_registered")]
    source_id: usize,
    source_name: String,
    source_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    imports: Vec<sources::ImportedFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    records: Vec<records::Record>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    generic_origins: Vec<generics::Origin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    constants: Vec<constants::Declaration>,
    // Declaration expressions in field order, including unused defaults.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    defaults: Vec<Node<Value>>,
    string_heap_limit: u64,
    array_heap_limit: u64,
    call_depth_limit: NonZeroU32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    functions: Vec<SavedFunction>,
    entry: Entry,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    TopLevel(Vec<Node<Operation>>),
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
struct Node<T> {
    #[serde(skip)]
    layout: NodeLayout,
    id: u32,
    file: u32,
    start: u32,
    end: u32,
    op: T,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    IndexCheck(Box<[Node<Value>; 2]>),
    RangeCheck(Box<[Node<Value>; 3]>),
    OpenSlot(Node<Value>),
    Initialize(Box<[Node<Value>; 2]>),
    RetainArray(Node<Value>),
    FreeArray(Node<Value>),
    If {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<attempt::Origin>,
        condition: Node<Value>,
        then_body: Vec<Node<Operation>>,
        else_body: Vec<Node<Operation>>,
    },
    While {
        condition: Node<Value>,
        body: Vec<Node<Operation>>,
    },
    For {
        initializer: Box<Node<Operation>>,
        condition: Node<Value>,
        update: Box<Node<Operation>>,
        body: Vec<Node<Operation>>,
    },
    Break,
    Continue,
    Return(Node<Value>),
    ReturnVoid,
    Call(Call),
    PrintNumber {
        ty: Scalar,
        value: Node<Value>,
    },
    FileWriteNew {
        kind: FileData,
        args: Box<[Node<Value>; 3]>,
    },
    PrintString(Node<Value>),
    Flush,
    Write {
        value: Node<Value>,
        quoted: bool,
    },
    Retain(Node<Value>),
    Release(Node<Value>),
    PrintF64(Node<Value>),
    SetElement {
        target: Binding,
        range: functions::SourceRange,
        index: Node<Value>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rest: Vec<fixed::Subscript>,
        value: Node<Value>,
    },
    Assign {
        target: Binding,
        value: Node<Value>,
    },
    PrintI64(Node<Value>),
    PrintBool(Node<Value>),
    Bind(nodes::Bind),
}

// Use the language's type names in both file formats. The old strings
// "bool", "i64" and "f64" retain their original encoding.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "&'static str")]
enum Scalar {
    Integer(IntegerType),
    Bool,
    String,
    F32,
    F64,
}

impl From<Scalar> for &'static str {
    fn from(ty: Scalar) -> Self {
        match ty {
            Scalar::Integer(ty) => ty.name(),
            Scalar::F32 => "f32",
            Scalar::F64 => "f64",
            Scalar::Bool => "bool",
            Scalar::String => "string",
        }
    }
}

impl TryFrom<String> for Scalar {
    type Error = &'static str;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        match name.as_str() {
            "f32" => Ok(Self::F32),
            "f64" => Ok(Self::F64),
            "bool" => Ok(Self::Bool),
            "string" => Ok(Self::String),
            _ => IntegerType::from_name(&name)
                .map(Self::Integer)
                .ok_or("unsupported scalar type"),
        }
    }
}

impl Scalar {
    const I64: Self = Self::Integer(IntegerType::I64);

    fn from_ir(ty: &Type) -> Result<Self, &'static str> {
        match ty {
            Type::Integer(t) => Ok(Self::Integer(*t)),
            Type::F32 => Ok(Self::F32),
            Type::F64 => Ok(Self::F64),
            Type::Bool => Ok(Self::Bool),
            Type::String => Ok(Self::String),
            _ => Err("unsupported scalar type"),
        }
    }
    fn ir(self) -> Type {
        match self {
            Self::Integer(t) => Type::Integer(t),
            Self::F32 => Type::F32,
            Self::F64 => Type::F64,
            Self::Bool => Type::Bool,
            Self::String => Type::String,
        }
    }
    fn is_number(self) -> bool {
        matches!(self, Self::Integer(_) | Self::F32 | Self::F64)
    }
    fn ir_version(self) -> u16 {
        match self {
            Self::String => 8,
            Self::I64 | Self::F64 | Self::Bool => 6,
            _ => 7,
        }
    }
    fn can_negate(self) -> bool {
        match self {
            Self::Integer(t) => t.is_signed(),
            Self::F32 | Self::F64 => true,
            Self::Bool | Self::String => false,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Integer {
    ty: Scalar,
    value: i128,
}

impl Integer {
    fn checked_type(&self) -> Result<IntegerType, &'static str> {
        match self.ty {
            Scalar::Integer(t) if t.contains(self.value) => Ok(t),
            _ => Err("invalid integer type or literal out of range"),
        }
    }
}

fn has_display(program: &Program) -> bool {
    program
        .function_definitions
        .iter()
        .any(|f| f.lowering == Some(super::LoweringKind::AggregateDisplay))
}

fn ir_node_limit(version: u16) -> usize {
    match version {
        IR_EXPANDED_IDS.. => 262_144,
        IR_LARGE_PROJECT.. => 131_072,
        IR_ORDERED_BINDINGS.. => 65536,
        IR_STDIN.. => 32768,
        IR_UTF8 => 16384,
        IR_LARGE.. => LARGE_NODES,
        IR_NESTED.. => NESTED_NODES,
        16.. => DYNAMIC_NODES,
        15 => ARRAY_NODES,
        14 => MAX_NODES,
        _ => LEGACY_NODES,
    }
}

fn ir_binding_limit(version: u16) -> usize {
    match version {
        IR_EXPANDED_IDS.. => 65_536,
        IR_LARGE_PROJECT.. => 32_768,
        IR_ORDERED_BINDINGS.. => 16384,
        IR_STDIN.. => 8192,
        IR_UTF8 => 4096,
        IR_LARGE.. => LARGE_BINDINGS,
        IR_NESTED.. => WIDE_BINDINGS,
        17.. => DISPLAY_BINDINGS,
        _ => LEGACY_SLOTS,
    }
}

fn function_limit(version: u16) -> usize {
    match version {
        IR_EXPANDED_IDS.. => 8192,
        IR_LARGE_PROJECT.. => 4096,
        IR_ORDERED_BINDINGS.. => 2048,
        IR_STDIN.. => 1024,
        IR_UTF8 => 512,
        IR_LARGE => LARGE_FUNCTIONS,
        _ => WIDE_FUNCTIONS,
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FileData {
    Text,
    Bytes,
}

impl FileData {
    fn ty(self) -> Result<ValueType, &'static str> {
        match self {
            Self::Text => Ok(Scalar::String.into()),
            Self::Bytes => byte_array(),
        }
    }

    fn origin(self, write: bool) -> (&'static str, &'static str) {
        match (self, write) {
            (Self::Text, false) => ("std:fs", "__cerune_file_read_text"),
            (Self::Text, true) => ("std:fs", "__cerune_file_write_new"),
            (Self::Bytes, false) => ("std:fs::bytes", "__cerune_file_read_bytes"),
            (Self::Bytes, true) => ("std:fs::bytes", "__cerune_file_write_bytes_new"),
        }
    }
}

fn byte_array() -> Result<ValueType, &'static str> {
    ValueType::from_ir(&Type::DynamicArray {
        element: Box::new(Type::Integer(IntegerType::U8)),
    })
}

// Keep the earlier encoding whenever the operations and IDs still fit.
fn ir_version(
    program: &Program,
    records: &[records::Record],
    imports: bool,
    (node, binding): (usize, usize),
) -> u16 {
    if !records.is_empty() {
        let display = program.function_definitions.iter().any(|f| {
            f.lowering == Some(super::LoweringKind::AggregateDisplay)
                && f.parameters
                    .first()
                    .is_some_and(|p| matches!(p.ty, Type::Named(_)))
        });
        return records::formats(records, display).0;
    }
    let (mut version, nested) = operation_version(program);
    if nested {
        return IR_NESTED;
    }
    if imports {
        version = IR_MODULES;
    } else if has_display(program) {
        version = version.max(17);
    }
    if node >= LEGACY_NODES {
        version = version.max(14);
    }
    if node >= ir_node_limit(version) || binding >= ir_binding_limit(version) {
        IR_WIDE
    } else {
        version
    }
}

fn largest_ids(program: &Program) -> (usize, usize) {
    let mut expr = 0;
    let mut stmt = 0;
    let mut binding = program
        .function_definitions
        .iter()
        .flat_map(|f| &f.parameters)
        .map(|p| p.id.0)
        .max()
        .unwrap_or(0);
    super::visit_program(program, &mut |e| expr = expr.max(e.id.0), &mut |s| {
        stmt = stmt.max(s.id.0);
        if let StatementKind::Binding { id, .. } = &s.kind {
            binding = binding.max(id.0);
        }
    });
    (expr.max(stmt), binding)
}

fn needs_large_ir(program: &Program, (node, binding): (usize, usize)) -> bool {
    program.function_definitions.len() > WIDE_FUNCTIONS
        || node >= NESTED_NODES
        || binding >= WIDE_BINDINGS
}

fn exceeds_ir_ids(program: &Program, (node, binding): (usize, usize), version: u16) -> bool {
    program.function_definitions.len() > function_limit(version)
        || node >= ir_node_limit(version)
        || binding >= ir_binding_limit(version)
}

// Earlier formats could widen IDs only within their own family. A short
// source can generate more helpers than its largest earlier format holds.
fn prior_ir_capacity(data: Option<u16>) -> u16 {
    match data {
        Some(IR_MULTI_FILE..) => IR_LARGE_PROJECT,
        Some(IR_UTF8..) => IR_ORDERED_BINDINGS,
        _ => IR_LARGE,
    }
}

fn project_ir_version(program: &Program, ids: (usize, usize)) -> u16 {
    if exceeds_ir_ids(program, ids, IR_MULTI_FILE) {
        IR_PROJECT_IDS
    } else {
        IR_MULTI_FILE
    }
}

// A fixed-array iteration emits a borrow and sometimes a range check.
// They need newer encodings even when all strings have static storage.
#[derive(Default)]
struct Iteration {
    fixed_borrow: bool,
    range_check: bool,
}

impl Iteration {
    fn required(&self, other: u16, borrow: u16, range: u16) -> (u16, bool) {
        let version = if self.range_check {
            other.max(range)
        } else if self.fixed_borrow {
            other.max(borrow)
        } else {
            other
        };
        (version, self.fixed_borrow && other < borrow)
    }
}

fn operation_version(program: &Program) -> (u16, bool) {
    let (version, nested, _) = operation_requirements(program);
    (version, nested)
}

fn operation_requirements(program: &Program) -> (u16, bool, bool) {
    let mut iteration = Iteration::default();
    let mut version = 6;
    let mut statement_version = 6;
    let mut nested = false;
    let mut dynamic = false;
    let mut for_type = |ty: &Type| {
        dynamic |= ty.contains_dynamic_array();
        ValueType::from_ir(ty).map_or(6, |ty| {
            nested |= ty.nested();
            ty.ir_version()
        })
    };
    for f in &program.function_definitions {
        version = version.max(match f.lowering {
            Some(super::LoweringKind::OwnershipRetain | super::LoweringKind::OwnershipRelease) => {
                15
            }
            // Matching and printing literal payloads can use generated
            // helpers without any heap operations.
            Some(
                super::LoweringKind::AggregateDisplay
                | super::LoweringKind::AggregateEquality
                | super::LoweringKind::MatchBinding
                | super::LoweringKind::MatchSelect
                | super::LoweringKind::IfValue
                | super::LoweringKind::FunctionDispatch
                | super::LoweringKind::StopCapture,
            ) => 12,
            Some(_) => 13,
            None => 6,
        });
        for p in &f.parameters {
            version = version.max(for_type(&p.ty));
        }
        if let super::ReturnType::Value(ty) = &f.return_type {
            version = version.max(for_type(ty));
        }
    }
    super::visit_program(
        program,
        &mut |e| {
            version = version.max(for_type(&e.ty));
            let required = match &e.kind {
                ExprKind::ArrayReserve { .. } | ExprKind::ArrayCapacity { .. } => 18,
                ExprKind::StringConcat { .. }
                | ExprKind::ArgumentGet { .. }
                | ExprKind::FileReadText { .. }
                | ExprKind::FileReadBytes { .. }
                | ExprKind::ProcessRun { .. }
                | ExprKind::Task { .. }
                | ExprKind::ReadLine { .. }
                | ExprKind::StringFromUtf8Bytes { .. } => 13,
                ExprKind::Logical { .. } => 9,
                ExprKind::Unary {
                    op: super::UnaryOp::Negate,
                    ..
                } => 7,
                ExprKind::Unary { .. } => 11,
                ExprKind::Binary {
                    op: BinaryOp::Add, ..
                } => 6,
                ExprKind::Binary {
                    op: BinaryOp::Less,
                    left,
                    ..
                } => {
                    if left.ty == I64 {
                        6
                    } else {
                        7
                    }
                }
                ExprKind::Binary {
                    op: BinaryOp::Equal | BinaryOp::NotEqual,
                    left,
                    ..
                } if left.ty == Type::String => 8,
                ExprKind::Binary { .. } => 11,
                _ => 6,
            };
            version = version.max(required);
        },
        &mut |s| {
            if matches!(
                s.kind,
                StatementKind::For { .. } | StatementKind::Break | StatementKind::Continue
            ) {
                statement_version = statement_version.max(10);
            }
            match &s.kind {
                StatementKind::Binding {
                    borrowed: true,
                    ty: Type::Array { .. },
                    ..
                } => {
                    iteration.fixed_borrow = true;
                    return;
                }
                StatementKind::ArrayRangeCheck { .. } => {
                    iteration.range_check = true;
                    return;
                }
                _ => {}
            }
            if matches!(
                s.kind,
                StatementKind::StringManage { .. }
                    | StatementKind::Binding { borrowed: true, .. }
                    | StatementKind::FileWriteNew { .. }
                    | StatementKind::FileWriteBytesNew { .. }
            ) {
                statement_version = statement_version.max(13);
            }
            if matches!(
                s.kind,
                StatementKind::ArrayInitialize { .. }
                    | StatementKind::ArrayRetain { .. }
                    | StatementKind::ArrayFree { .. }
            ) {
                statement_version = statement_version.max(16);
            }
            if matches!(s.kind, StatementKind::ArrayOpenSlot { .. }) {
                statement_version = 18;
            }
        },
    );
    let (version, static_iteration) = iteration.required(version.max(statement_version), 13, 16);
    (version, nested, static_iteration && !dynamic)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    id: u32,
    name: String,
    ty: ValueType,
}

impl Binding {
    fn encode(id: BindingId, name: &str, ty: &Type) -> Result<Self, &'static str> {
        Ok(Self {
            id: u32::try_from(id.0).map_err(|_| "binding id exceeds u32")?,
            name: name.into(),
            ty: ValueType::from_ir(ty)?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Value {
    DataConstant {
        constant: usize,
        node_ids: Vec<u32>,
    },
    Constant {
        constant: usize,
        value_id: u32,
    },
    ArrayConstant {
        constant: usize,
        value_id: u32,
        element_ids: Vec<u32>,
    },
    Construct {
        record: usize,
        base: Option<Box<Node<Value>>>,
        fields: Vec<records::Initializer>,
    },
    Field {
        record: usize,
        field: usize,
        base: Box<Node<Value>>,
    },
    Allocate {
        element: Element,
        length: Box<Node<Value>>,
    },
    Capacity(Box<Node<Value>>),
    Reserve(Box<[Node<Value>; 2]>),
    LastOwner(Box<Node<Value>>),
    Array {
        element: Element,
        values: Vec<Node<Value>>,
    },
    Index(Box<[Node<Value>; 2]>),
    Length(Box<Node<Value>>),
    ConstantIf(Box<[Node<Value>; 3]>),
    ConstantEqual {
        negate: bool,
        operands: Box<[Node<Value>; 2]>,
    },
    Binary {
        #[serde(with = "Operator")]
        operator: BinaryOp,
        ty: Scalar,
        operands: Box<[Node<Value>; 2]>,
    },
    Not(Box<Node<Value>>),
    BitNot {
        ty: Scalar,
        value: Box<Node<Value>>,
    },
    AndThen(Box<[Node<Value>; 2]>),
    OrElse(Box<[Node<Value>; 2]>),
    String(String),
    MonotonicNs,
    ArgumentCount,
    ArgumentGet(Box<Node<Value>>),
    FileRead {
        kind: FileData,
        args: Box<[Node<Value>; 2]>,
    },
    ProcessRun(Box<Node<Value>>),
    ProcessTask(process::Task, Box<Node<Value>>),
    ProcessSessionStart(Box<[Node<Value>; 3]>),
    ReadLine(Box<Node<Value>>),
    DecodeUtf8(Box<[Node<Value>; 3]>),
    Concat(Box<[Node<Value>; 2]>),
    ByteLength(Box<Node<Value>>),
    Lookup(Box<[Node<Value>; 2]>),
    CheckedByte(Box<Node<Value>>),
    ConvertInteger {
        from: Scalar,
        to: Scalar,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        explicit: bool,
        value: Box<Node<Value>>,
    },
    ConvertNumeric {
        from: Scalar,
        to: Scalar,
        #[serde(with = "numeric")]
        mode: crate::types::ConversionMode,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        explicit: bool,
        value: Box<Node<Value>>,
    },
    // Keep both the checked conversion and the signed lookup's origin.
    StringIndex(Box<Node<[Node<Value>; 2]>>),
    StringEqual(Box<[Node<Value>; 2]>),
    StringNotEqual(Box<[Node<Value>; 2]>),
    Integer(Integer),
    F32(String),
    Add {
        ty: Scalar,
        operands: Box<[Node<Value>; 2]>,
    },
    Less {
        ty: Scalar,
        operands: Box<[Node<Value>; 2]>,
    },
    Negate {
        ty: Scalar,
        value: Box<Node<Value>>,
    },
    Call(Call),
    I64(i64),
    F64(String),
    AddF64(Box<[Node<Value>; 2]>),
    LessI64(Box<[Node<Value>; 2]>),
    AddI64(Box<[Node<Value>; 2]>),
    Bool(bool),
    BorrowFixed(Binding),
    BorrowFixedField {
        root: Box<Binding>,
        array: Fixed,
        path: records::FixedPath,
    },
    Read(nodes::Read),
}

fn node<T>(layout: NodeLayout, id: NodeId, span: Span, op: T) -> Result<Node<T>, &'static str> {
    let field = |n: usize| u32::try_from(n).map_err(|_| "origin exceeds u32");
    Ok(Node {
        layout,
        id: field(id.0)?,
        file: field(span.source_id().index())?,
        start: field(span.start())?,
        end: field(span.end())?,
        op,
    })
}

fn encode_expr(layout: NodeLayout, expr: &Expr) -> Result<Node<Value>, &'static str> {
    let encode_value = |e: &Expr| encode_expr(layout, e);
    let op = match &expr.kind {
        ExprKind::Constant { id, value } => constants::encode_use(*id, value)?,
        ExprKind::Construct {
            type_id,
            base,
            fields,
            ..
        } => Value::Construct {
            record: type_id.0,
            base: base.as_deref().map(encode_value).transpose()?.map(Box::new),
            fields: fields
                .iter()
                .map(|field| records::Initializer::encode(layout, field))
                .collect::<Result<_, _>>()?,
        },
        ExprKind::FieldAccess {
            type_id,
            field_id,
            base,
            ..
        } => Value::Field {
            record: type_id.0,
            field: field_id.0,
            base: Box::new(encode_value(base)?),
        },
        ExprKind::ArrayAllocate { length, .. } => Value::Allocate {
            element: ValueType::from_ir(&expr.ty)?.element()?,
            length: Box::new(encode_value(length)?),
        },
        ExprKind::ArrayReleaseOwner { value } => Value::LastOwner(Box::new(encode_value(value)?)),
        ExprKind::Array(values) => Value::Array {
            element: ValueType::from_ir(&expr.ty)?.array()?.element,
            values: values.iter().map(encode_value).collect::<Result<_, _>>()?,
        },
        ExprKind::Index { base, index } => {
            Value::Index(Box::new([encode_value(base)?, encode_value(index)?]))
        }
        ExprKind::ArrayReserve { array, total, .. } => {
            Value::Reserve(Box::new([encode_value(array)?, encode_value(total)?]))
        }
        ExprKind::ArrayCapacity { value } => Value::Capacity(Box::new(encode_value(value)?)),
        ExprKind::ArrayLength { value } => Value::Length(Box::new(encode_value(value)?)),
        ExprKind::Logical { op, left, right } => {
            let pair = Box::new([encode_value(left)?, encode_value(right)?]);
            match op {
                LogicalOp::And => Value::AndThen(pair),
                LogicalOp::Or => Value::OrElse(pair),
            }
        }
        ExprKind::Call {
            function_id,
            function_name,
            arguments,
        } => Value::Call(Call {
            id: u32::try_from(function_id.0).map_err(|_| "function id exceeds u32")?,
            name: function_name.clone(),
            result: Some(ValueType::from_ir(&expr.ty)?),
            arguments: arguments
                .iter()
                .map(encode_value)
                .collect::<Result<_, _>>()?,
        }),
        ExprKind::Variable { id, .. } if layout == NodeLayout::IndexedReads => Value::Read(
            nodes::Read::Id(u32::try_from(id.0).map_err(|_| "binding id exceeds u32")?),
        ),
        ExprKind::Variable { id, name } => Value::Read(nodes::Read::encode(
            layout,
            Binding::encode(*id, name, &expr.ty)?,
        )),
        ExprKind::String(text) => Value::String(text.clone()),
        ExprKind::StringConcat { left, right } => {
            Value::Concat(Box::new([encode_value(left)?, encode_value(right)?]))
        }
        ExprKind::StringByteLength { value } => Value::ByteLength(Box::new(encode_value(value)?)),
        ExprKind::StringByteAt { value, index } => {
            Value::Lookup(Box::new([encode_value(value)?, encode_value(index)?]))
        }
        ExprKind::ConvertInteger {
            syntax: crate::source::ConversionSyntax::StringIndex,
            from: IntegerType::I64,
            to: IntegerType::U8,
            value,
        } if matches!(value.kind, ExprKind::Variable { .. }) => {
            Value::CheckedByte(Box::new(encode_value(value)?))
        }
        ExprKind::ConvertInteger {
            syntax: crate::source::ConversionSyntax::StringIndex,
            from: IntegerType::I64,
            to: IntegerType::U8,
            value: lookup,
        } => {
            let ExprKind::StringByteAt { value, index } = &lookup.kind else {
                return Err("missing string lookup");
            };
            Value::StringIndex(Box::new(node(
                layout,
                lookup.id,
                lookup.span,
                [encode_value(value)?, encode_value(index)?],
            )?))
        }
        ExprKind::ConvertInteger {
            syntax,
            from,
            to,
            value,
        } if !matches!(syntax, ConversionSyntax::StringIndex) => Value::ConvertInteger {
            from: Scalar::Integer(*from),
            to: Scalar::Integer(*to),
            explicit: matches!(syntax, ConversionSyntax::Explicit),
            value: Box::new(encode_value(value)?),
        },
        ExprKind::Binary {
            op: BinaryOp::Equal,
            left,
            right,
        } if left.ty == Type::String => {
            Value::StringEqual(Box::new([encode_value(left)?, encode_value(right)?]))
        }
        ExprKind::Binary {
            op: BinaryOp::NotEqual,
            left,
            right,
        } if left.ty == Type::String => {
            Value::StringNotEqual(Box::new([encode_value(left)?, encode_value(right)?]))
        }
        ExprKind::Boolean(b) if expr.ty == Type::Bool => Value::Bool(*b),
        ExprKind::Integer(n) if expr.ty == I64 => {
            Value::I64(i64::try_from(*n).map_err(|_| "literal exceeds i64")?)
        }
        ExprKind::Float { text } if expr.ty == Type::F64 => Value::F64(text.clone()),
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } if expr.ty == Type::F64 => {
            Value::AddF64(Box::new([encode_value(left)?, encode_value(right)?]))
        }
        ExprKind::Binary {
            op: BinaryOp::Less,
            left,
            right,
        } if left.ty == I64 && right.ty == I64 && expr.ty == Type::Bool => {
            Value::LessI64(Box::new([encode_value(left)?, encode_value(right)?]))
        }
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } if expr.ty == I64 => Value::AddI64(Box::new([encode_value(left)?, encode_value(right)?])),
        ExprKind::Integer(n) => Value::Integer(Integer {
            ty: Scalar::from_ir(&expr.ty)?,
            value: *n,
        }),
        ExprKind::Float { text } if expr.ty == Type::F32 => Value::F32(text.clone()),
        ExprKind::Unary {
            op: super::UnaryOp::Negate,
            value,
        } => Value::Negate {
            ty: Scalar::from_ir(&expr.ty)?,
            value: Box::new(encode_value(value)?),
        },
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } => Value::Add {
            ty: Scalar::from_ir(&expr.ty)?,
            operands: Box::new([encode_value(left)?, encode_value(right)?]),
        },
        ExprKind::Binary {
            op: BinaryOp::Less,
            left,
            right,
        } => Value::Less {
            ty: Scalar::from_ir(&left.ty)?,
            operands: Box::new([encode_value(left)?, encode_value(right)?]),
        },
        ExprKind::Conditional {
            syntax: crate::source::SelectionSyntax::If,
            condition,
            then_value,
            else_value,
        } => Value::ConstantIf(Box::new([
            encode_value(condition)?,
            encode_value(then_value)?,
            encode_value(else_value)?,
        ])),
        ExprKind::Binary { op, left, right }
            if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
                && matches!(left.ty, Type::Array { .. } | Type::Named(_)) =>
        {
            Value::ConstantEqual {
                negate: *op == BinaryOp::NotEqual,
                operands: Box::new([encode_value(left)?, encode_value(right)?]),
            }
        }
        ExprKind::Binary { op, left, right } => Value::Binary {
            operator: *op,
            ty: Scalar::from_ir(&left.ty)?,
            operands: Box::new([encode_value(left)?, encode_value(right)?]),
        },
        ExprKind::Unary {
            op: super::UnaryOp::Not,
            value,
        } => Value::Not(Box::new(encode_value(value)?)),
        ExprKind::Unary {
            op: super::UnaryOp::BitNot,
            value,
        } => Value::BitNot {
            ty: Scalar::from_ir(&value.ty)?,
            value: Box::new(encode_value(value)?),
        },
        ExprKind::BorrowFixed {
            id,
            name,
            length,
            path,
        } => {
            let Type::DynamicArray { element } = &expr.ty else {
                return Err("expected a slice of a fixed array");
            };
            if let Some(first) = path.first() {
                Value::BorrowFixedField {
                    root: Box::new(Binding::encode(*id, name, &Type::Named(first.type_id))?),
                    array: Fixed::new(Element::from_ir(element)?, *length)?,
                    path: records::FixedPath::encode(path),
                }
            } else {
                let ty = Type::Array {
                    element: element.clone(),
                    length: *length,
                };
                Value::BorrowFixed(Binding::encode(*id, name, &ty)?)
            }
        }
        ExprKind::ConvertNumeric {
            mode,
            from,
            to,
            syntax,
            value,
        } => Value::ConvertNumeric {
            from: (*from).into(),
            to: (*to).into(),
            mode: *mode,
            explicit: match syntax {
                ConversionSyntax::Explicit => true,
                ConversionSyntax::Compact => false,
                ConversionSyntax::StringIndex => return Err("invalid numeric conversion syntax"),
            },
            value: Box::new(encode_value(value)?),
        },
        ExprKind::StringFromUtf8Bytes { bytes, start, end } => Value::DecodeUtf8(Box::new([
            encode_value(bytes)?,
            encode_value(start)?,
            encode_value(end)?,
        ])),
        ExprKind::MonotonicNs => Value::MonotonicNs,
        ExprKind::ArgumentCount => Value::ArgumentCount,
        ExprKind::ArgumentGet { index } => Value::ArgumentGet(Box::new(encode_value(index)?)),
        ExprKind::FileReadText { name, max_bytes } => Value::FileRead {
            kind: FileData::Text,
            args: Box::new([encode_value(name)?, encode_value(max_bytes)?]),
        },
        ExprKind::FileReadBytes { name, max_bytes } => Value::FileRead {
            kind: FileData::Bytes,
            args: Box::new([encode_value(name)?, encode_value(max_bytes)?]),
        },
        ExprKind::ReadLine { max_bytes } => Value::ReadLine(Box::new(encode_value(max_bytes)?)),
        ExprKind::DatabaseRun { .. } => return Err("images do not support database operations"),
        ExprKind::FfiCall { .. } => return Err("images do not support foreign calls"),
        ExprKind::Task {
            operation,
            arguments,
        } => {
            let task = process::Task::try_from(*operation)?;
            match (task, arguments.as_slice()) {
                (process::Task::SessionStart, [request, limit, timeout]) => {
                    Value::ProcessSessionStart(Box::new([
                        encode_value(request)?,
                        encode_value(limit)?,
                        encode_value(timeout)?,
                    ]))
                }
                (_, [input]) if operation.arity() == 1 => {
                    Value::ProcessTask(task, Box::new(encode_value(input)?))
                }
                _ => return Err("invalid process task arguments"),
            }
        }
        ExprKind::Tcp { .. } => return Err("images do not support TCP"),
        ExprKind::ProcessRun { request } => Value::ProcessRun(Box::new(encode_value(request)?)),
        _ => return Err("unsupported expression"),
    };
    node(layout, expr.id, expr.span, op)
}

fn encode_body(
    layout: NodeLayout,
    body: &[Statement],
) -> Result<Vec<Node<Operation>>, &'static str> {
    body.iter().map(|s| encode_statement(layout, s)).collect()
}

fn encode_statement(
    layout: NodeLayout,
    statement: &Statement,
) -> Result<Node<Operation>, &'static str> {
    let encode_value = |e: &Expr| encode_expr(layout, e);
    let op = match &statement.kind {
        StatementKind::ArrayIndexCheck { length, index } => {
            Operation::IndexCheck(Box::new([encode_value(length)?, encode_value(index)?]))
        }
        StatementKind::ArrayRangeCheck { length, start, end } => Operation::RangeCheck(Box::new([
            encode_value(length)?,
            encode_value(start)?,
            encode_value(end)?,
        ])),
        StatementKind::ArrayOpenSlot { value } => Operation::OpenSlot(encode_value(value)?),
        StatementKind::ArrayInitialize { array, value } => {
            Operation::Initialize(Box::new([encode_value(array)?, encode_value(value)?]))
        }
        StatementKind::ArrayRetain { value } => Operation::RetainArray(encode_value(value)?),
        StatementKind::ArrayFree { value } => Operation::FreeArray(encode_value(value)?),
        StatementKind::For {
            initializer,
            condition,
            update,
            body,
        } => Operation::For {
            initializer: Box::new(encode_statement(layout, initializer)?),
            condition: encode_value(condition)?,
            update: Box::new(encode_statement(layout, update)?),
            body: encode_body(layout, body)?,
        },
        StatementKind::Break => Operation::Break,
        StatementKind::Continue => Operation::Continue,
        StatementKind::While { condition, body } => Operation::While {
            condition: encode_value(condition)?,
            body: encode_body(layout, body)?,
        },
        StatementKind::Return { value: None } => Operation::ReturnVoid,
        StatementKind::Call {
            function_id,
            function_name,
            arguments,
        } => Operation::Call(Call {
            id: function_id
                .0
                .try_into()
                .map_err(|_| "function id exceeds u32")?,
            name: function_name.clone(),
            arguments: arguments
                .iter()
                .map(encode_value)
                .collect::<Result<_, _>>()?,
            result: None,
        }),
        StatementKind::If {
            condition,
            then_body,
            else_body,
            branch,
        } => Operation::If {
            origin: attempt::Origin::encode(*branch)?,
            condition: encode_value(condition)?,
            then_body: encode_body(layout, then_body)?,
            else_body: encode_body(layout, else_body)?,
        },
        StatementKind::Return { value: Some(value) } => Operation::Return(encode_value(value)?),
        StatementKind::Write { value, quoted } => Operation::Write {
            value: encode_value(value)?,
            quoted: *quoted,
        },
        StatementKind::Print { value } => match Scalar::from_ir(&value.ty)? {
            Scalar::String => Operation::PrintString(encode_value(value)?),
            Scalar::F64 => Operation::PrintF64(encode_value(value)?),
            Scalar::I64 => Operation::PrintI64(encode_value(value)?),
            Scalar::Bool => Operation::PrintBool(encode_value(value)?),
            ty => Operation::PrintNumber {
                ty,
                value: encode_value(value)?,
            },
        },
        StatementKind::StringManage {
            value,
            retain: true,
        } => Operation::Retain(encode_value(value)?),
        StatementKind::StringManage {
            value,
            retain: false,
        } => Operation::Release(encode_value(value)?),
        StatementKind::Binding {
            borrowed,
            id,
            mutable,
            name,
            ty,
            value,
        } => Operation::Bind(nodes::Bind {
            ordered: layout.ordered_bindings(),
            declaration: Binding::encode(*id, name, ty)?,
            borrowed: *borrowed,
            mutable: *mutable,
            value: encode_value(value)?,
        }),
        StatementKind::Assignment { target, value }
            if target.projections.is_empty() && target.root_ty == target.ty =>
        {
            Operation::Assign {
                target: Binding::encode(target.id, &target.name, &target.ty)?,
                value: encode_value(value)?,
            }
        }
        StatementKind::Assignment { target, value } => {
            let mut indices = target
                .projections
                .iter()
                .map(|p| fixed::Subscript::encode(layout, p));
            let fixed::Subscript { range, index } =
                indices.next().ok_or("missing array index")??;
            Operation::SetElement {
                target: Binding::encode(target.id, &target.name, &target.root_ty)?,
                range,
                index,
                rest: indices.collect::<Result<_, _>>()?,
                value: encode_value(value)?,
            }
        }
        StatementKind::FileWriteNew {
            name,
            text,
            max_bytes,
        } => Operation::FileWriteNew {
            kind: FileData::Text,
            args: Box::new([
                encode_value(name)?,
                encode_value(text)?,
                encode_value(max_bytes)?,
            ]),
        },
        StatementKind::FileWriteBytesNew {
            name,
            bytes,
            max_bytes,
        } => Operation::FileWriteNew {
            kind: FileData::Bytes,
            args: Box::new([
                encode_value(name)?,
                encode_value(bytes)?,
                encode_value(max_bytes)?,
            ]),
        },
        StatementKind::Flush => Operation::Flush,
    };
    node(layout, statement.id, statement.span, op)
}

fn encode(
    layout: NodeLayout,
    program: &Program,
    inputs: sources::Inputs<'_>,
    limit: NonZeroU32,
) -> Result<Image, &'static str> {
    let source = inputs.entry;
    if source.id().index() > 1 {
        return Err("expected an entry source");
    }
    let records = records::encode(program)?;
    let layout = layout.for_program(&inputs, &records);
    let generic_origins = generics::encode(program)?;
    let mut constants = constants::encode(layout, program)?;
    let data = records::program_arrays(
        program,
        None,
        records::Data::new(&constants, source.text(), &inputs.imports)
            .with_functions(program.function_definitions.iter().any(|f| f.is_const)),
    )?;
    let ids = largest_ids(program);
    let format = data.formats(&records, &generic_origins, || {
        operation_version(program).0 >= 13
    });
    let format = if format.is_none_or(|(ir, _)| ir < IR_VALUE_SELECTION)
        && exceeds_ir_ids(program, ids, prior_ir_capacity(format.map(|(ir, _)| ir)))
    {
        Some((IR_EXPANDED_IDS, VM_EXPANDED_IDS))
    } else {
        format
    };
    // Keep every source and helper ID. A large ID can require ordered
    // declarations even when the named encoding fits the byte limit.
    let layout =
        if matches!(format, Some((IR_MULTI_FILE.., _))) && layout != NodeLayout::IndexedReads {
            // New operations may select an indexed format even for one small input.
            constants = constants::encode(NodeLayout::IndexedReads, program)?;
            NodeLayout::IndexedReads
        } else if let Some((version @ IR_UTF8.., _)) = format
            && !layout.ordered_bindings()
            && (data >= records::Data::Process || exceeds_ir_ids(program, ids, version))
        {
            constants = constants::encode(NodeLayout::OrderedBindings, program)?;
            NodeLayout::OrderedBindings
        } else {
            layout
        };
    Ok(Image {
        node_fields: layout,
        parameter_fields: None,
        format_version: if let Some((IR_MULTI_FILE, _)) = format {
            project_ir_version(program, ids)
        } else if let Some((ir @ IR_PROCESS.., _)) = format {
            ir
        } else if layout == NodeLayout::OrderedBindings {
            IR_ORDERED_BINDINGS
        } else if layout == NodeLayout::Ordered && format.is_none_or(|(ir, _)| ir < IR_COMPACT) {
            IR_COMPACT
        } else if let Some((ir @ IR_UTF8.., _)) = format {
            ir
        } else if needs_large_ir(program, ids) {
            IR_LARGE
        } else if let Some((ir, _)) = format {
            ir
        } else if generic_origins.is_empty() {
            ir_version(program, &records, !inputs.imports.is_empty(), ids)
        } else {
            IR_GENERICS
        },
        constants,
        generic_origins,
        semantics_version: 1,
        source_id: source.id().index(),
        source_name: source.name().into(),
        source_text: source.text().into(),
        imports: inputs.imports,
        records,
        defaults: program
            .type_definitions
            .iter()
            .flat_map(|d| &d.fields)
            .filter_map(|f| f.default.as_ref())
            .map(|e| encode_expr(layout, e))
            .collect::<Result<_, _>>()?,
        string_heap_limit: program.string_heap_limit,
        array_heap_limit: program.array_heap_limit,
        call_depth_limit: limit,
        functions: program
            .function_definitions
            .iter()
            .map(|f| SavedFunction::encode(layout, f))
            .collect::<Result<_, _>>()?,
        entry: Entry::TopLevel(encode_body(layout, &program.statements)?),
    })
}

struct Decoder<'a> {
    format_version: u16,
    // Only the shared constant reader can enable these two data operations.
    constant_operations: bool,
    constant_calls: bool,
    source: &'a SourceFile,
    sources: &'a SourceMap,
    default_scope: Option<Span>,
    capture_record: Option<usize>,
    stop: Option<usize>,
    protected_return: bool,
    capture_value: Option<NodeId>,
    checking_failure: bool,
    capture_helpers: HashMap<u32, usize>,
    // Temporaries consumed by a field default can originate in the declaring module.
    imported_temps: HashMap<BindingId, (Span, bool)>,
    ids: HashSet<NodeId>,
    process: Option<process::Types>,
    tasks: Option<process::TaskTypes>,
    split_index: bool,
    signatures: &'a [Signature],
    references: generics::References,
    records: &'a [records::Record],
    layouts: &'a [records::Layout],
    constants: &'a [crate::ir::ConstantDefinition],
    in_function: bool,
    temporary_values: HashMap<BindingId, records::Fact>,
    construct_values: HashMap<NodeId, records::Fact>,
    // Each generated write must belong to an exhaustive copy before execution.
    pending_copies: HashSet<NodeId>,
    in_loop: bool,
    binding_ids: HashSet<BindingId>,
    bindings: HashMap<BindingId, (Binding, bool)>,
    // A short read ID can refer to a long name many times. Bound the
    // expanded names as well as the serialized input.
    remaining_read_names: usize,
    // Shared between initializers and executable code in the same image.
    remaining_constant_bytes: usize,
}

impl<'a> Decoder<'a> {
    fn new(
        format_version: u16,
        sources: &'a SourceMap,
        source: &'a SourceFile,
        constants: &'a [super::ConstantDefinition],
        ids: HashSet<NodeId>,
    ) -> Self {
        Self {
            records: &[],
            layouts: &[],
            signatures: &[],
            references: generics::References::default(),
            constants,
            format_version,
            constant_operations: false,
            constant_calls: false,
            source,
            sources,
            ids,
            in_function: false,
            temporary_values: HashMap::new(),
            construct_values: HashMap::new(),
            pending_copies: HashSet::new(),
            in_loop: false,
            binding_ids: HashSet::new(),
            default_scope: None,
            capture_record: None,
            stop: None,
            protected_return: false,
            capture_value: None,
            checking_failure: false,
            capture_helpers: HashMap::new(),
            imported_temps: HashMap::new(),
            process: None,
            tasks: None,
            split_index: false,
            bindings: HashMap::new(),
            remaining_read_names: MAX_READ_NAME_BYTES,
            remaining_constant_bytes: MAX_BYTES,
        }
    }

    // A generated dispatch and its copy helpers use the invoke site for
    // the call and the captured parameter names for reads and releases.
    // Once decoded, dispatch::check verifies the exact role of each span.
    fn capture_source(&self, file: u32, start: u32, end: u32) -> Option<&'a SourceFile> {
        let tag = self.records.get(self.capture_record?)?;
        if !tag.capture_site(file, start, end) {
            return None;
        }
        self.sources
            .get(crate::source::SourceId::from_index(file as usize))
    }

    fn check<T>(&mut self, node: &Node<T>) -> Result<(NodeId, Span), &'static str> {
        node.layout.check(self.format_version)?;
        let id = NodeId(node.id as usize);
        if id.0 >= ir_node_limit(self.format_version) {
            return Err("NodeId exceeds image format limit");
        }
        if !self.ids.insert(id) {
            return Err("duplicate NodeId");
        }
        let source = self
            .capture_source(node.file, node.start, node.end)
            .unwrap_or(self.source);
        let span = checked_span(source, node.file, node.start, node.end)?;
        if let Some(scope) = self.default_scope
            && (span.start() < scope.start() || span.end() > scope.end())
        {
            return Err("expression outside field default");
        }
        Ok((id, span))
    }

    fn require_numbers(&self) -> Result<(), &'static str> {
        if self.format_version < 7 {
            return Err("numeric operation requires format 7");
        }
        Ok(())
    }

    fn require_type(&self, ty: impl Into<ValueType>) -> Result<(), &'static str> {
        let ty = match ty.into() {
            ty if ty.nested() && self.format_version < IR_NESTED => {
                return Err("nested arrays require format 20");
            }
            ValueType::Array(_) if self.format_version < 12 => {
                return Err("fixed array requires format 12");
            }
            ValueType::Dynamic { .. } if self.format_version < 16 => {
                return Err("dynamic array requires format 16");
            }
            ValueType::Dynamic { .. } | ValueType::Array(_) => return Ok(()),
            ty @ ValueType::Record { .. } => return ty.check_record(self.records),
            ValueType::Scalar(ty) => ty,
        };
        match ty {
            Scalar::String if self.format_version < 8 => Err("string operation requires format 8"),
            Scalar::F64 if self.format_version < 6 => Err("f64 requires format 6"),
            _ if ty.ir_version() == 7 => self.require_numbers(),
            _ => Ok(()),
        }
    }

    fn register(&mut self, binding: Binding, mutable: bool) -> Result<BindingId, &'static str> {
        validate_name(&binding.name)?;
        self.require_type(binding.ty)?;
        records::check_unpack(self.records, &binding.name, binding.ty, mutable)?;
        let id = BindingId(binding.id as usize);
        if id.0 >= ir_binding_limit(self.format_version) {
            return Err("binding id exceeds image format limit");
        }
        if !self.binding_ids.insert(id) {
            return Err("duplicate binding id");
        }
        self.bindings.insert(id, (binding, mutable));
        Ok(id)
    }

    fn resolve(&self, reference: &Binding) -> Result<(BindingId, bool), &'static str> {
        let id = BindingId(reference.id as usize);
        let (declared, mutable) = self.bindings.get(&id).ok_or("unknown binding id")?;
        if reference.ty != declared.ty {
            return Err("binding reference type mismatch");
        }
        if reference.name != declared.name {
            return Err("binding reference name mismatch");
        }
        Ok((id, *mutable))
    }

    fn borrow_fixed(
        &self,
        root: Binding,
        array: Fixed,
        path: Vec<crate::ir::FixedField>,
    ) -> Result<(Type, ExprKind), &'static str> {
        let (id, _) = self.resolve(&root)?;
        if self.default_scope.is_some() {
            return Err("slice of a local binding in a field default");
        }
        Ok((
            ValueType::Dynamic {
                dynamic: array.element,
            }
            .ir(),
            ExprKind::BorrowFixed {
                id,
                name: root.name,
                length: array.length,
                path,
            },
        ))
    }

    fn process_task<const N: usize>(
        &mut self,
        span: Span,
        task: process::Task,
        first: Node<Value>,
        limits: [Node<Value>; N],
    ) -> Result<(Type, ExprKind), &'static str> {
        let types = self.tasks.ok_or("missing process task types")?;
        let operation = task.operation();
        if operation.arity() != 1 + N
            || (task.is_session() && self.format_version < IR_PROCESS_SESSIONS)
        {
            return Err("invalid process task arguments or version");
        }
        if sources::standard_origin(self.sources, span, task.module()) != Some(task.intrinsic()) {
            return Err("invalid process task origin");
        }
        let (argument, result) = types.signature(task)?;
        let mut arguments = vec![self.typed_value(first, argument)?];
        for limit in limits {
            arguments.push(self.typed_value(limit, Scalar::Integer(IntegerType::U64))?);
        }
        Ok((
            Type::Named(super::TypeId(result)),
            ExprKind::Task {
                operation,
                arguments,
            },
        ))
    }

    fn typed_value(
        &mut self,
        node: Node<Value>,
        expected: impl Into<ValueType>,
    ) -> Result<Expr, &'static str> {
        let expr = self.value(node)?;
        if expr.ty != expected.into().ir() {
            return Err("expression type mismatch");
        }
        Ok(expr)
    }

    fn binary(
        &mut self,
        [left, right]: [Node<Value>; 2],
        operand: Scalar,
        op: BinaryOp,
        result: Type,
    ) -> Result<(Type, ExprKind), &'static str> {
        Ok((
            result,
            ExprKind::Binary {
                op,
                left: Box::new(self.typed_value(left, operand)?),
                right: Box::new(self.typed_value(right, operand)?),
            },
        ))
    }

    fn logical(
        &mut self,
        [left, right]: [Node<Value>; 2],
        op: LogicalOp,
        span: Span,
    ) -> Result<(Type, ExprKind), &'static str> {
        if self.format_version < 9 {
            return Err("short circuit requires format 9");
        }
        let left = self.typed_value(left, Scalar::Bool)?;
        let right = self.typed_value(right, Scalar::Bool)?;
        // A lowered match guard has the origin of the variant path.
        // Its right operand follows that path in the same source.
        let guard = op == LogicalOp::And
            && left.span == span
            && records::tag_test(&left, self.records).is_some();
        // A generated arithmetic guard tests the same operands repeatedly.
        // attempt::check verifies its full expression against the guarded operation.
        let repeated = self.checking_failure && span == left.span && span == right.span;
        if !repeated
            && (span.start() > left.span.start()
                || left.span.end() > right.span.start()
                || (!guard && right.span.end() > span.end()))
        {
            return Err("invalid short circuit operand positions");
        }
        Ok((
            Type::Bool,
            ExprKind::Logical {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
        ))
    }

    fn value(&mut self, node: Node<Value>) -> Result<Expr, &'static str> {
        self.value_in_field(node, false)
    }

    fn value_in_field(
        &mut self,
        node: Node<Value>,
        allow_fill: bool,
    ) -> Result<Expr, &'static str> {
        let (id, span) = self.check(&node)?;
        let (ty, kind) = match node.op {
            Value::DataConstant { constant, node_ids } => {
                self.data_constant(constant, node_ids, span)?
            }
            Value::Constant { constant, value_id } => {
                self.constant(constant, value_id, None, span)?
            }
            Value::ArrayConstant {
                constant,
                value_id,
                element_ids,
            } => self.constant(constant, value_id, Some(element_ids), span)?,
            Value::Construct {
                record,
                base,
                fields,
            } => self.construct(id, span, record, base, fields, allow_fill)?,
            Value::Field {
                record,
                field,
                base,
            } => self.field(span, record, field, *base)?,
            Value::Array { .. } | Value::Index(_) | Value::Length(_)
                if self.format_version < 12 =>
            {
                return Err("fixed array requires format 12");
            }
            Value::Array { element, values } => {
                if !(1..=MAX_ARRAY_LEN).contains(&values.len()) {
                    return Err("invalid array literal length");
                }
                let array = Fixed::new(element, values.len())?;
                let ty = ValueType::Array(array).ir();
                let seed = allow_fill && records::permits_record_seed(array, self.records);
                let elements = values
                    .into_iter()
                    .map(|v| {
                        let e = self.value_in_field(v, seed)?;
                        if e.ty != element.ir() {
                            return Err("expression type mismatch");
                        }
                        Ok(e)
                    })
                    .collect::<Result<_, _>>()?;
                (ty, ExprKind::Array(elements))
            }
            Value::Allocate { element, length } => {
                let ty = ValueType::Dynamic { dynamic: element };
                self.require_type(ty)?;
                let length = Box::new(self.typed_value(*length, Scalar::I64)?);
                (
                    ty.ir(),
                    ExprKind::ArrayAllocate {
                        length,
                        element_width: element.width(self.layouts)?,
                    },
                )
            }
            Value::Capacity(arg) => {
                let value = Box::new(self.dynamic(*arg)?);
                (I64, ExprKind::ArrayCapacity { value })
            }
            Value::Reserve(args) => {
                let [array, total] = *args;
                let array = Box::new(self.dynamic(array)?);
                let element_width = ValueType::from_ir(&array.ty)?
                    .element()?
                    .width(self.layouts)?;
                let total = Box::new(self.typed_value(total, Scalar::I64)?);
                (
                    array.ty.clone(),
                    ExprKind::ArrayReserve {
                        array,
                        total,
                        element_width,
                    },
                )
            }
            Value::LastOwner(arg) => {
                let value = Box::new(self.dynamic(*arg)?);
                (Type::Bool, ExprKind::ArrayReleaseOwner { value })
            }
            Value::Index(pair) => {
                let [base, index] = *pair;
                let base = Box::new(self.value(base)?);
                let element = ValueType::from_ir(&base.ty)?.element()?;
                let index = Box::new(self.typed_value(index, Scalar::I64)?);
                (element.ir(), ExprKind::Index { base, index })
            }
            Value::Length(value) => {
                let value = Box::new(self.value(*value)?);
                ValueType::from_ir(&value.ty)?.element()?;
                (I64, ExprKind::ArrayLength { value })
            }
            Value::ConstantIf(_) | Value::ConstantEqual { .. } if !self.constant_operations => {
                return Err("expected a checked constant declaration");
            }
            Value::ConstantIf(values) => {
                let [test, yes, no] = *values;
                let condition = Box::new(self.typed_value(test, Scalar::Bool)?);
                let then_value = Box::new(self.value(yes)?);
                let else_value = Box::new(self.value(no)?);
                if then_value.ty != else_value.ty {
                    return Err("constant branches have different types");
                }
                (
                    then_value.ty.clone(),
                    ExprKind::Conditional {
                        syntax: crate::source::SelectionSyntax::If,
                        condition,
                        then_value,
                        else_value,
                    },
                )
            }
            Value::ConstantEqual { negate, operands } => {
                let [a, b] = *operands;
                let left = Box::new(self.value(a)?);
                let right = Box::new(self.value(b)?);
                if left.ty != right.ty || !matches!(left.ty, Type::Array { .. } | Type::Named(_)) {
                    return Err("expected matching constant aggregate types");
                }
                (
                    Type::Bool,
                    ExprKind::Binary {
                        op: if negate {
                            BinaryOp::NotEqual
                        } else {
                            BinaryOp::Equal
                        },
                        left,
                        right,
                    },
                )
            }
            Value::Binary { .. } | Value::Not(_) | Value::BitNot { .. }
                if self.format_version < 11 =>
            {
                return Err("operator requires format 11");
            }
            Value::Binary {
                operator,
                ty,
                operands,
            } => self.binary(*operands, ty, operator, ty.binary_result(operator)?.ir())?,
            Value::Not(value) => (
                Type::Bool,
                ExprKind::Unary {
                    op: super::UnaryOp::Not,
                    value: Box::new(self.typed_value(*value, Scalar::Bool)?),
                },
            ),
            Value::BitNot { ty, value } => (
                Type::Integer(ty.integer()?),
                ExprKind::Unary {
                    op: super::UnaryOp::BitNot,
                    value: Box::new(self.typed_value(*value, ty)?),
                },
            ),
            Value::AndThen(pair) => self.logical(*pair, LogicalOp::And, span)?,
            Value::OrElse(pair) => self.logical(*pair, LogicalOp::Or, span)?,
            Value::Call(call) => {
                let ty = call.result.ok_or("void call used as a value")?;
                let (function_id, function_name, arguments) = self.call(call)?;
                (
                    ty.ir(),
                    ExprKind::Call {
                        function_id,
                        function_name,
                        arguments,
                    },
                )
            }
            Value::String(text) => {
                self.require_type(Scalar::String)?;
                (Type::String, ExprKind::String(text))
            }
            Value::MonotonicNs => {
                if self.format_version < IR_CLOCK
                    || !self.in_function
                    || self.source.id() != span.source_id()
                    || sources::standard_origin(self.sources, span, "std:time")
                        != Some("__cerune_monotonic_ns")
                {
                    return Err("invalid clock origin");
                }
                (Type::Integer(IntegerType::U64), ExprKind::MonotonicNs)
            }
            Value::ArgumentCount => {
                if self.format_version < IR_ARGUMENTS
                    || sources::standard_origin(self.sources, span, "std:env")
                        != Some("__cerune_arg_count")
                {
                    return Err("invalid argument count origin");
                }
                (Scalar::I64.ir(), ExprKind::ArgumentCount)
            }
            Value::ArgumentGet(index) => {
                if self.format_version < IR_ARGUMENTS
                    || sources::standard_origin(self.sources, span, "std:env")
                        != Some("__cerune_arg_get")
                {
                    return Err("invalid argument lookup origin");
                }
                (
                    Type::String,
                    ExprKind::ArgumentGet {
                        index: Box::new(self.typed_value(*index, Scalar::I64)?),
                    },
                )
            }
            Value::FileRead { kind, args } => {
                let (module, call) = kind.origin(false);
                if self.format_version < IR_FILES
                    || sources::standard_origin(self.sources, span, module) != Some(call)
                {
                    return Err("invalid file read origin");
                }
                let [name, limit] = *args;
                let name = Box::new(self.typed_value(name, Scalar::String)?);
                let max_bytes = Box::new(self.typed_value(limit, Scalar::I64)?);
                (
                    kind.ty()?.ir(),
                    match kind {
                        FileData::Text => ExprKind::FileReadText { name, max_bytes },
                        FileData::Bytes => ExprKind::FileReadBytes { name, max_bytes },
                    },
                )
            }
            Value::ProcessTask(task, input) => self.process_task(span, task, *input, [])?,
            Value::ProcessSessionStart(inputs) => {
                let [request, limit, timeout] = *inputs;
                self.process_task(span, process::Task::SessionStart, request, [limit, timeout])?
            }
            Value::ProcessRun(request) => {
                let types = self.process.ok_or(
                    "process run requires the std:process::run wrapper and IR format 44 or later",
                )?;
                if sources::standard_origin(self.sources, span, "std:process::run")
                    != Some("__cerune_process_run")
                {
                    return Err("invalid process run origin");
                }
                let request = self.typed_value(
                    *request,
                    ValueType::Record {
                        record: types.request,
                    },
                )?;
                (
                    Type::Named(super::TypeId(types.outcome)),
                    ExprKind::ProcessRun {
                        request: Box::new(request),
                    },
                )
            }
            Value::ReadLine(limit) => {
                if self.format_version < IR_STDIN
                    || sources::standard_origin(self.sources, span, "std:io")
                        != Some("__cerune_read_line_utf8")
                {
                    return Err("invalid line input origin");
                }
                (
                    Type::String,
                    ExprKind::ReadLine {
                        max_bytes: Box::new(self.typed_value(*limit, Scalar::I64)?),
                    },
                )
            }
            Value::DecodeUtf8(inputs) => {
                if self.format_version < IR_UTF8
                    || sources::standard_origin(self.sources, span, "std:string")
                        != Some("__cerune_string_from_utf8_bytes")
                {
                    return Err("invalid UTF-8 decoder origin");
                }
                let [bytes, start, end] = *inputs;
                (
                    Type::String,
                    ExprKind::StringFromUtf8Bytes {
                        bytes: Box::new(self.typed_value(bytes, byte_array()?)?),
                        start: Box::new(self.typed_value(start, Scalar::I64)?),
                        end: Box::new(self.typed_value(end, Scalar::I64)?),
                    },
                )
            }
            Value::Concat(pair) => {
                let [left, right] = *pair;
                (
                    Type::String,
                    ExprKind::StringConcat {
                        left: Box::new(self.typed_value(left, Scalar::String)?),
                        right: Box::new(self.typed_value(right, Scalar::String)?),
                    },
                )
            }
            Value::ByteLength(value) => {
                self.require_type(Scalar::String)?;
                (
                    I64,
                    ExprKind::StringByteLength {
                        value: Box::new(self.typed_value(*value, Scalar::String)?),
                    },
                )
            }
            Value::Lookup(_) | Value::CheckedByte(_) if self.format_version < 13 => {
                return Err("string temporary requires format 13");
            }
            Value::Lookup(pair) => {
                // std:num can parse a literal without creating any heap owners.
                // Its byte lookup feeds decimal arithmetic directly. User string
                // indexing still needs the checked conversion in the same block.
                self.split_index |=
                    self.format_version < IR_UTF8 || !sources::bundled_lookup(self.sources, span);
                let [text, index] = *pair;
                (
                    I64,
                    ExprKind::StringByteAt {
                        value: Box::new(self.typed_value(text, Scalar::String)?),
                        index: Box::new(self.typed_value(index, Scalar::I64)?),
                    },
                )
            }
            Value::ConvertNumeric {
                from,
                to,
                mode,
                explicit,
                value,
            } => {
                if span.start() == span.end() {
                    return Err("empty numeric conversion source range");
                }
                if !explicit && mode.rounding().is_some() {
                    return Err("rounded conversion requires an explicit operation");
                }
                let (input, output) = numeric::checked(from, to, mode)?;
                let syntax = if explicit {
                    ConversionSyntax::Explicit
                } else {
                    ConversionSyntax::Compact
                };
                (
                    to.ir(),
                    ExprKind::ConvertNumeric {
                        syntax,
                        mode,
                        from: input,
                        to: output,
                        value: Box::new(self.typed_value(*value, from)?),
                    },
                )
            }
            Value::ConvertInteger {
                from,
                to,
                explicit,
                value,
            } => {
                let syntax = if explicit {
                    ConversionSyntax::Explicit
                } else {
                    ConversionSyntax::Compact
                };
                (
                    Type::Integer(to.integer()?),
                    ExprKind::ConvertInteger {
                        syntax,
                        from: from.integer()?,
                        to: to.integer()?,
                        value: Box::new(self.typed_value(*value, from)?),
                    },
                )
            }
            Value::CheckedByte(value) => {
                self.split_index = true;
                if !matches!(value.op, Value::Read(_)) {
                    return Err("expected byte temporary");
                }
                (
                    Type::Integer(IntegerType::U8),
                    ExprKind::ConvertInteger {
                        syntax: crate::source::ConversionSyntax::StringIndex,
                        value: Box::new(self.typed_value(*value, Scalar::I64)?),
                        from: IntegerType::I64,
                        to: IntegerType::U8,
                    },
                )
            }
            Value::StringIndex(lookup) => {
                self.require_type(Scalar::String)?;
                let (id, lookup_span) = self.check(&lookup)?;
                if span != lookup_span {
                    return Err("string index spans differ");
                }
                let [text, index] = lookup.op;
                let lookup = Expr {
                    id,
                    span,
                    ty: I64,
                    kind: ExprKind::StringByteAt {
                        value: Box::new(self.typed_value(text, Scalar::String)?),
                        index: Box::new(self.typed_value(index, Scalar::I64)?),
                    },
                };
                (
                    Type::Integer(IntegerType::U8),
                    ExprKind::ConvertInteger {
                        syntax: crate::source::ConversionSyntax::StringIndex,
                        value: Box::new(lookup),
                        from: IntegerType::I64,
                        to: IntegerType::U8,
                    },
                )
            }
            Value::StringEqual(pair) => {
                self.require_type(Scalar::String)?;
                self.binary(*pair, Scalar::String, BinaryOp::Equal, Type::Bool)?
            }
            Value::StringNotEqual(pair) => {
                self.require_type(Scalar::String)?;
                self.binary(*pair, Scalar::String, BinaryOp::NotEqual, Type::Bool)?
            }
            Value::Integer(n) => {
                self.require_numbers()?;
                (Type::Integer(n.checked_type()?), ExprKind::Integer(n.value))
            }
            Value::F32(text) => {
                self.require_numbers()?;
                if !text
                    .parse::<f32>()
                    .is_ok_and(|v| v.is_finite() && !v.is_sign_negative())
                {
                    return Err("invalid f32 literal");
                }
                (Type::F32, ExprKind::Float { text })
            }
            Value::Negate { ty, value } => {
                self.require_numbers()?;
                if !ty.can_negate() {
                    return Err("invalid negation type");
                }
                (
                    ty.ir(),
                    ExprKind::Unary {
                        op: super::UnaryOp::Negate,
                        value: Box::new(self.typed_value(*value, ty)?),
                    },
                )
            }
            Value::Add { ty, operands } => {
                self.require_numbers()?;
                if !ty.is_number() {
                    return Err("invalid addition type");
                }
                self.binary(*operands, ty, BinaryOp::Add, ty.ir())?
            }
            Value::Less { ty, operands } => {
                self.require_numbers()?;
                if !ty.is_number() {
                    return Err("invalid comparison type");
                }
                self.binary(*operands, ty, BinaryOp::Less, Type::Bool)?
            }
            Value::F64(text) => {
                if self.format_version < 6
                    || !text
                        .parse::<f64>()
                        .is_ok_and(|v| v.is_finite() && !v.is_sign_negative())
                {
                    return Err("invalid f64 literal");
                }
                (Type::F64, ExprKind::Float { text })
            }
            Value::AddF64(pair) => {
                if self.format_version < 6 {
                    return Err("f64 requires format 6");
                }
                self.binary(*pair, Scalar::F64, BinaryOp::Add, Type::F64)?
            }
            Value::LessI64(pair) => {
                if self.format_version < 6 {
                    return Err("comparison requires format 6");
                }
                self.binary(*pair, Scalar::I64, BinaryOp::Less, Type::Bool)?
            }
            Value::I64(n) => (I64, ExprKind::Integer(n.into())),
            Value::Bool(b) => (Type::Bool, ExprKind::Boolean(b)),
            Value::BorrowFixed(reference) => {
                let ValueType::Array(array) = reference.ty else {
                    return Err("expected a fixed array binding");
                };
                self.borrow_fixed(reference, array, Vec::new())?
            }
            Value::BorrowFixedField { root, array, path } => {
                if self.format_version < IR_FIXED_FIELD_SLICES {
                    return Err("fixed array field borrow requires IR format 72");
                }
                path.check(self.records, root.ty, array)?;
                self.borrow_fixed(*root, array, path.decode())?
            }
            Value::Read(reference) => {
                let (binding, reference) = reference.resolve(self)?;
                if self.default_scope.is_some() && !self.temporary_values.contains_key(&binding) {
                    return Err("field default reads a local binding");
                }
                if let Some((origin, used)) = self.imported_temps.get_mut(&binding) {
                    if self.default_scope.is_none() || *origin != span {
                        return Err("temporary outside imported field default");
                    }
                    *used = true;
                }
                if !allow_fill && self.temporary_values.get(&binding) == Some(&records::Fact::Fill)
                {
                    return Err("generated record outside inactive storage");
                }
                (
                    reference.ty.ir(),
                    ExprKind::Variable {
                        id: binding,
                        name: reference.name,
                    },
                )
            }
            Value::AddI64(pair) => self.binary(*pair, Scalar::I64, BinaryOp::Add, I64)?,
        };
        Ok(Expr { id, span, ty, kind })
    }

    fn dynamic(&mut self, node: Node<Value>) -> Result<Expr, &'static str> {
        let value = self.value(node)?;
        if !matches!(value.ty, Type::DynamicArray { .. }) {
            return Err("expected a dynamic array");
        }
        Ok(value)
    }

    fn statement(
        &mut self,
        node: Node<Operation>,
        result: Option<ValueType>,
    ) -> Result<Statement, &'static str> {
        if node.file as usize != self.source.id().index()
            && self
                .capture_source(node.file, node.start, node.end)
                .is_none()
        {
            return self.imported_default_statement(node, result);
        }
        let (id, span) = self.check(&node)?;
        if self.format_version == 1 && !matches!(node.op, Operation::PrintI64(_)) {
            return Err("unsupported version 1 statement");
        }
        if self.format_version < 6
            && matches!(
                &node.op,
                Operation::While { .. }
                    | Operation::Call(_)
                    | Operation::ReturnVoid
                    | Operation::PrintF64(_)
            )
        {
            return Err("statement requires format 6");
        }
        if self.format_version < 10
            && matches!(
                node.op,
                Operation::For { .. } | Operation::Break | Operation::Continue
            )
        {
            return Err("loop control requires format 10");
        }
        let kind = match node.op {
            Operation::IndexCheck(_) if self.format_version < IR_SLICES => {
                return Err("slice index requires IR format 33");
            }
            Operation::IndexCheck(args) => {
                let [length, index] = *args;
                StatementKind::ArrayIndexCheck {
                    length: self.typed_value(length, Scalar::I64)?,
                    index: self.typed_value(index, Scalar::I64)?,
                }
            }
            Operation::RangeCheck(args) => {
                let [length, start, end] = *args;
                StatementKind::ArrayRangeCheck {
                    length: self.typed_value(length, Scalar::I64)?,
                    start: self.typed_value(start, Scalar::I64)?,
                    end: self.typed_value(end, Scalar::I64)?,
                }
            }
            Operation::OpenSlot(arg) => StatementKind::ArrayOpenSlot {
                value: self.dynamic(arg)?,
            },
            Operation::Initialize(args) => {
                let [a, v] = *args;
                let array = self.dynamic(a)?;
                let value = self.typed_value(v, ValueType::from_ir(&array.ty)?.element()?)?;
                StatementKind::ArrayInitialize { array, value }
            }
            Operation::RetainArray(arg) => {
                if self.format_version < IR_ARRAY_FIELDS {
                    return Err("array retain requires dynamic record fields");
                }
                StatementKind::ArrayRetain {
                    value: self.dynamic(arg)?,
                }
            }
            Operation::FreeArray(arg) => StatementKind::ArrayFree {
                value: self.dynamic(arg)?,
            },
            Operation::While { condition, body } => {
                // Both comparisons of a signed significand use the conversion span.
                // attempt::check matches the initializer, loop and conversion together.
                self.checking_failure = self.protected_return
                    && matches!(body.as_slice(), [
                        Node { op: Operation::If { origin: Some(attempt::Origin::Check), .. }, .. },
                        Node { op: Operation::Assign { target, .. }, .. }
                    ] if target.name == "$significand");
                let condition = self.typed_value(condition, Scalar::Bool)?;
                self.checking_failure = false;
                StatementKind::While {
                    condition,
                    body: self.loop_body(body, result)?,
                }
            }
            Operation::For {
                initializer,
                condition,
                update,
                body,
            } => self.for_loop(*initializer, condition, *update, body, result)?,
            Operation::Break if self.in_loop => StatementKind::Break,
            Operation::Continue if self.in_loop => StatementKind::Continue,
            Operation::Break | Operation::Continue => return Err("loop control outside loop"),
            Operation::Call(call) => {
                if call.result.is_some() {
                    return Err("expected a void call");
                }
                let (function_id, function_name, arguments) = self.call(call)?;
                StatementKind::Call {
                    function_id,
                    function_name,
                    arguments,
                }
            }
            Operation::ReturnVoid if self.in_function && result.is_none() => {
                StatementKind::Return { value: None }
            }
            Operation::ReturnVoid => return Err("invalid void return"),
            Operation::PrintNumber { ty, value } => {
                self.require_numbers()?;
                if !ty.is_number() {
                    return Err("invalid numeric print type");
                }
                StatementKind::Print {
                    value: self.typed_value(value, ty)?,
                }
            }
            Operation::Write { value, quoted } => {
                if self.format_version < 17 {
                    return Err("array display requires format 17");
                }
                let value = self.value(value)?;
                Scalar::from_ir(&value.ty)?;
                StatementKind::Write { value, quoted }
            }
            Operation::FileWriteNew { kind, args } => {
                let (module, call) = kind.origin(true);
                if self.format_version < IR_FILES
                    || sources::standard_origin(self.sources, span, module) != Some(call)
                {
                    return Err("invalid file write origin");
                }
                let [name, contents, limit] = *args;
                let name = self.typed_value(name, Scalar::String)?;
                let contents = self.typed_value(contents, kind.ty()?)?;
                let max_bytes = self.typed_value(limit, Scalar::I64)?;
                match kind {
                    FileData::Text => StatementKind::FileWriteNew {
                        name,
                        text: contents,
                        max_bytes,
                    },
                    FileData::Bytes => StatementKind::FileWriteBytesNew {
                        name,
                        bytes: contents,
                        max_bytes,
                    },
                }
            }
            Operation::Flush if self.format_version < IR_FLUSH => {
                return Err("explicit flush requires IR format 45");
            }
            Operation::Flush => StatementKind::Flush,
            Operation::PrintString(value) => {
                self.require_type(Scalar::String)?;
                StatementKind::Print {
                    value: self.typed_value(value, Scalar::String)?,
                }
            }
            Operation::PrintF64(value) => StatementKind::Print {
                value: self.typed_value(value, Scalar::F64)?,
            },
            Operation::If {
                origin,
                condition,
                then_body,
                else_body,
            } => {
                if self.format_version < 5 {
                    return Err("if requires format 5");
                }
                let branch = attempt::Origin::decode(origin, self.stop.is_some())?;
                self.checking_failure = branch == crate::ir::BranchOrigin::Check
                    && else_body.is_empty()
                    && match then_body.as_slice() {
                        [
                            cleanup @ ..,
                            Node {
                                op: Operation::Return(_),
                                ..
                            },
                        ] => {
                            cleanup.is_empty()
                                || (self.protected_return
                                    && cleanup.iter().all(|s| matches!(s.op, Operation::Call(_))))
                        }
                        [
                            Node {
                                op: Operation::Assign { target, .. },
                                ..
                            },
                        ] => self.protected_return && target.name == "$bias",
                        _ => false,
                    };
                let condition = self.typed_value(condition, Scalar::Bool)?;
                self.checking_failure = false;
                StatementKind::If {
                    branch,
                    condition,
                    then_body: self.branch(then_body, result)?,
                    else_body: self.branch(else_body, result)?,
                }
            }
            Operation::Return(expr) => {
                let ty = result.ok_or("return outside function")?;
                if self.protected_return
                    && let (Some(stop), ValueType::Record { record }) = (self.stop, ty)
                    && attempt::result(self.records, record, stop)
                {
                    self.capture_value = Some(NodeId(expr.id as usize));
                }
                let value = self.typed_value(expr, ty)?;
                self.capture_value = None;
                StatementKind::Return { value: Some(value) }
            }
            Operation::PrintI64(value) => StatementKind::Print {
                value: self.typed_value(value, Scalar::I64)?,
            },
            Operation::PrintBool(value) => StatementKind::Print {
                value: self.typed_value(value, Scalar::Bool)?,
            },
            Operation::SetElement {
                target,
                range,
                index,
                rest,
                value,
            } => self.array_write(
                span,
                target,
                std::iter::once(fixed::Subscript { range, index }).chain(rest),
                value,
            )?,
            Operation::Assign { target, value } => {
                if self.format_version < 3 {
                    return Err("assignment requires format 3");
                }
                let (id, mutable) = self.resolve(&target)?;
                if !mutable {
                    return Err("assignment to immutable binding");
                }
                let value = self.typed_value(value, target.ty)?;
                StatementKind::Assignment {
                    target: AssignmentTarget {
                        id,
                        name: target.name,
                        root_ty: target.ty.ir(),
                        projections: Vec::new(),
                        ty: target.ty.ir(),
                    },
                    value,
                }
            }
            Operation::Retain(value) => StatementKind::StringManage {
                value: self.typed_value(value, Scalar::String)?,
                retain: true,
            },
            Operation::Release(value) => StatementKind::StringManage {
                value: self.typed_value(value, Scalar::String)?,
                retain: false,
            },
            Operation::Bind(nodes::Bind {
                ordered,
                declaration,
                borrowed,
                mutable,
                value,
            }) => {
                if borrowed && mutable {
                    return Err("mutable read binding");
                }
                if ordered != (self.format_version >= IR_ORDERED_BINDINGS) {
                    return Err("binding fields do not match IR format");
                }
                let temporary = self.format_version >= IR_VARIANTS
                    && !mutable
                    && records::temporary(&declaration.name);
                let value = self.value_in_field(value, temporary)?;
                let name = declaration.name.clone();
                let ty = declaration.ty.ir();
                if value.ty != ty {
                    return Err("expression type mismatch");
                }
                let id = self.register(declaration, mutable)?;
                if temporary {
                    self.temporary_values.insert(id, self.fact(&value));
                }
                StatementKind::Binding {
                    borrowed,
                    id,
                    mutable,
                    name,
                    ty,
                    value,
                }
            }
        };
        Ok(Statement { id, span, kind })
    }
}

/// A checked program and the source positions and call limit recorded by the builder.
#[derive(Debug)]
pub struct Loaded<T> {
    format_version: u16,
    semantics_version: u16,
    program: Arc<T>,
    vm_origins: HashMap<String, crate::ast::GenericOrigin>,
    vm_constants: Vec<crate::ir::ConstantDefinition>,
    sources: SourceMap,
    call_depth_limit: NonZeroU32,
}

impl<T> Loaded<T> {
    /// Format actually read from the IR or VM header, including older revisions.
    pub fn format_version(&self) -> u16 {
        self.format_version
    }
    /// Execution semantics declared by the checked image.
    pub fn semantics_version(&self) -> u16 {
        self.semantics_version
    }
    pub fn program(&self) -> &T {
        &self.program
    }
    /// Extract just the raw program. Keep the image to retain the source map
    /// and enforce the recorded depth limit on each resolved host call.
    pub fn into_program(self) -> T
    where
        T: Clone,
    {
        Arc::unwrap_or_clone(self.program)
    }
    pub fn sources(&self) -> &SourceMap {
        &self.sources
    }
    pub fn call_depth_limit(&self) -> NonZeroU32 {
        self.call_depth_limit
    }
}

impl Loaded<Program> {
    /// Prepare a saved IR function with the limit recorded by the builder.
    pub fn resolve_function(
        &self,
        name: &str,
        route: crate::embedding::IrRoute,
    ) -> Result<crate::embedding::ResolvedFunction, crate::embedding::FunctionResolutionError> {
        crate::embedding::resolve_ir_function(self.program.clone(), name, route)
            .map(|f| f.with_image_limit(self.call_depth_limit))
    }
}

impl Loaded<crate::bytecode::BytecodeProgram> {
    /// Resolve the saved bytecode directly and keep the recorded depth limit.
    pub fn resolve_function(
        &self,
        name: &str,
    ) -> Result<crate::embedding::ResolvedFunction, crate::embedding::FunctionResolutionError> {
        crate::embedding::resolve_function(self.program.clone(), name)
            .map(|f| f.with_image_limit(self.call_depth_limit))
    }
}

/// Serialize one source file together with its typed HIR. Check the entire
/// reconstruction before returning any bytes, including all source ranges.
pub fn save_ir(
    program: &Program,
    source: &SourceFile,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    save_ir_from(program, sources::Inputs::one(source)?, limit)
}

/// Include user files and bundled modules from the compilation in SourceId order.
/// Use relative project names and pass only the selected application's sources.
pub fn save_ir_with_sources(
    program: &Program,
    sources: &SourceMap,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    save_ir_from(program, sources::Inputs::from_map(sources)?, limit)
}

fn save_ir_from(
    program: &Program,
    inputs: sources::Inputs<'_>,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    with_image_stack(|| encode_checked(program, inputs, limit))
}

fn encode_checked(
    program: &Program,
    inputs: sources::Inputs<'_>,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    let entry = inputs.entry;
    // Diagnose capacity before checking individual function IDs on reload.
    if program.function_definitions.len() > function_limit(MAX_IR_FORMAT) {
        return Err("too many functions");
    }
    let mut image = encode(NodeLayout::Named, program, inputs, limit)?;
    let serialize = |image: &Image| serde_json::to_vec(image).map_err(|_| "could not encode IR");
    let mut bytes = serialize(&image)?;
    // Try each more compact representation only if the previous one
    // exceeded 2 MiB. Earlier versions retain their original byte limits.
    while bytes.len() > COMPACT_BYTES && image.format_version < IR_LARGE_PROJECT {
        let next = match image.format_version {
            IR_MULTI_FILE | IR_ORDERED_BINDINGS => {
                if bytes.len() > MAX_BYTES {
                    return Err("image too large");
                }
                image.format_version = if image.format_version == IR_MULTI_FILE {
                    IR_DENSE_PROJECT
                } else {
                    IR_DENSE_BINDINGS
                };
                bytes = serialize(&image)?;
                break;
            }
            IR_STDIN..=IR_EQUALITY => NodeLayout::Ordered,
            IR_COMPACT..=IR_BUNDLED => NodeLayout::OrderedBindings,
            _ => return Err("image too large"),
        };
        let inputs = sources::Inputs {
            entry,
            imports: std::mem::take(&mut image.imports),
        };
        drop(image);
        drop(bytes);
        image = encode(next, program, inputs, limit)?;
        bytes = serialize(&image)?;
    }
    if image.format_version == IR_UTF8 && bytes.len() > UTF8_BYTES {
        image.format_version = IR_DENSE_UTF8;
        bytes = serialize(&image)?;
    } else if bytes.len() > WIDE_BYTES && image.format_version < IR_LARGE {
        image.format_version = IR_LARGE;
        bytes = serialize(&image)?;
    } else if bytes.len() > LEGACY_BYTES
        && image.format_version < IR_NESTED
        && bytes.len()
            > byte_limit(
                operation_version(program).0 >= 16,
                has_display(program),
                false,
            )
    {
        image.format_version = IR_WIDE;
        bytes = serialize(&image)?;
    }
    if image.format_version == IR_EXPANDED_IDS && bytes.len() > MAX_BYTES {
        drop(bytes);
        image.format_version = IR_ORDERED_PARAMETERS;
        image.parameter_fields = Some(functions::PARAMETER_FIELDS.into());
        for function in &mut image.functions {
            function.order_parameters();
        }
        bytes = serialize(&image)?;
    }
    drop(image);
    let checked = decode_ir(&bytes)?;
    if checked.program() != program {
        return Err("IR changed during round trip");
    }
    Ok(bytes)
}

/// Read the saved operations. Source text serves only to resolve positions.
pub fn load_ir(reader: impl Read) -> Result<Loaded<Program>, &'static str> {
    decode_bounded(reader, decode_ir)
}

fn decode_bounded<T: Send>(
    reader: impl Read,
    decode: fn(&[u8]) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "read failed")?;
    with_image_stack(|| decode(&bytes))
}

fn with_image_stack<T: Send>(
    work: impl FnOnce() -> Result<T, &'static str> + Send,
) -> Result<T, &'static str> {
    // In debug builds, restoring a single nested binary expression takes
    // about 39 KiB per level on Windows. Keep the reader on its caller and
    // give encoding and decoding room for the full JSON nesting limit.
    #[cfg(all(debug_assertions, any(unix, windows)))]
    {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, work)
                .map_err(|_| "could not start image worker")?
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }
    #[cfg(not(all(debug_assertions, any(unix, windows))))]
    work()
}

fn check_limits(
    string_bytes: u64,
    array_bytes: u64,
    depth: NonZeroU32,
) -> Result<(), &'static str> {
    if string_bytes > super::DEFAULT_STRING_HEAP_LIMIT
        || array_bytes > super::DEFAULT_ARRAY_HEAP_LIMIT
        || depth.get() > 128
    {
        return Err("unsupported resource limits");
    }
    Ok(())
}

fn first_registered() -> usize {
    1
}

fn image_source(id: usize, name: String, text: String) -> Result<SourceMap, &'static str> {
    if text.len() > MAX_SOURCE_BYTES || name.len() > WIDE_BYTES {
        return Err("source too large");
    }
    validate_name(&name)?;
    match id {
        0 => Ok(SourceMap::with_anonymous(name, text)),
        1 => {
            let mut s = SourceMap::new();
            s.add(name, text);
            Ok(s)
        }
        _ => Err("invalid image source id"),
    }
}

fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("invalid name in image");
    }
    Ok(())
}

// Count the typed representation without allocating another copy of the image.
// JSON whitespace, escaped characters and alternate spellings of numbers
// cannot turn a small program into one that requires the larger byte budget.
fn encoded_size(image: &impl Serialize) -> Result<usize, &'static str> {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut size = Count(0);
    serde_json::to_writer(&mut size, image).map_err(|_| "invalid project image")?;
    Ok(size.0)
}

fn check_dense_size(
    image: &impl Serialize,
    input_bytes: usize,
    smaller_limit: usize,
    larger_limit: usize,
) -> Result<(), &'static str> {
    if input_bytes <= smaller_limit {
        return Err("image fits the smaller project format");
    }
    let size = encoded_size(image)?;
    if size <= smaller_limit {
        return Err("image fits the smaller project format");
    }
    if size > larger_limit {
        return Err("image too large");
    }
    Ok(())
}

// For large input, check the format before allocating functions and instructions.
// Serde skips all other fields and accepts either field order.
fn check_image_size(
    bytes: &[u8],
    large_version: impl FnOnce(u16) -> bool,
) -> Result<(), &'static str> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(alias = "vm_format_version")]
        format_version: u16,
    }
    if bytes.len() <= COMPACT_BYTES {
        return Ok(());
    }
    if bytes.len() > MAX_BYTES
        || !matches!(serde_json::from_slice::<Header>(bytes), Ok(header) if large_version(header.format_version))
    {
        return Err("image too large");
    }
    Ok(())
}

fn decode_ir(bytes: &[u8]) -> Result<Loaded<Program>, &'static str> {
    // IR 55 still fits in 2 MiB. Reject larger input before decoding the nodes.
    check_image_size(bytes, |version| {
        matches!(
            version,
            IR_LARGE_PROJECT..=IR_CONSTANT_MATCHES | IR_DATA_CONSTANTS..=MAX_IR_FORMAT
        )
    })?;
    let mut image: Image = serde_json::from_slice(bytes).map_err(|_| "invalid image")?;
    let format_version = image.format_version;
    let ordered = format_version == IR_ORDERED_PARAMETERS;
    if image.parameter_fields.take().as_deref() != ordered.then_some(functions::PARAMETER_FIELDS) {
        return Err("invalid parameter fields");
    }
    for function in &mut image.functions {
        function.check_parameters(ordered)?;
    }
    if ordered {
        // Count the original named encoding without allocating a second image.
        image.format_version = IR_EXPANDED_IDS;
        if encoded_size(&image)? <= MAX_BYTES {
            return Err("image fits the named parameter format");
        }
    } else if matches!(format_version, IR_DENSE_PROJECT | IR_DENSE_BINDINGS) {
        check_dense_size(&image, bytes.len(), COMPACT_BYTES, MAX_BYTES)?;
        image.format_version = if format_version == IR_DENSE_PROJECT {
            IR_MULTI_FILE
        } else {
            IR_ORDERED_BINDINGS
        };
    } else if format_version == IR_DENSE_UTF8 {
        check_dense_size(&image, bytes.len(), UTF8_BYTES, COMPACT_BYTES)?;
        image.format_version = IR_UTF8;
    }
    if !matches!(image.format_version, 1..=MAX_IR_FORMAT) || image.semantics_version != 1 {
        return Err("unsupported version");
    }
    image.node_fields.check_header(image.format_version)?;
    check_limits(
        image.string_heap_limit,
        image.array_heap_limit,
        image.call_depth_limit,
    )?;
    if (image.format_version < IR_LARGE && bytes.len() > WIDE_BYTES)
        || (image.format_version == IR_LARGE && bytes.len() > LARGE_BYTES)
        || (format_version == IR_UTF8 && bytes.len() > UTF8_BYTES)
    {
        return Err("image too large");
    }
    if image.format_version < 6 && image.source_id != 1 {
        return Err("invalid legacy source id");
    }
    let modular = image.format_version == IR_MODULES
        || (image.format_version > IR_MODULES && !image.imports.is_empty());
    let data = records::Data::new(&image.constants, &image.source_text, &image.imports)
        .with_functions(image.functions.iter().any(|f| f.signature.is_const));
    let sources = sources::restore(
        image.source_id,
        image.source_name,
        image.source_text,
        image.imports,
        modular,
    )?;
    let entry = sources.files().next().ok_or("missing image source")?;
    if image.format_version < 4 && !image.functions.is_empty() {
        return Err("functions require format 4");
    }
    let (signatures, bodies): (Vec<_>, Vec<_>) = image
        .functions
        .into_iter()
        .map(|f| (f.signature, (f.span, f.body)))
        .unzip();
    functions::check_signatures(&signatures, image.format_version)?;
    let display = signatures.iter().any(Signature::displays_record);
    let record_format = (IR_RECORDS..=IR_DEFAULTS).contains(&image.format_version);
    if record_format && image.format_version != records::formats(&image.records, display).0 {
        return Err("record declarations or display do not match the IR format");
    }
    let has_records = image.format_version >= IR_GENERICS && !image.records.is_empty();
    let mut references = generics::References::new(
        image.format_version >= IR_GENERIC_FUNCTION_VALUES,
        &image.generic_origins,
        &image.records,
    )?;
    let sizes = records::validate(&image.records, record_format || has_records, &references)?;
    for signature in &signatures {
        signature.check_reference(&mut references, &image.records)?;
    }
    references.check_declarations()?;
    records::check_closure_sources(
        &image.records,
        &sources,
        image.format_version >= IR_FUNCTION_DISPATCH,
        signatures.iter().zip(&bodies).map(|(f, (range, _))| {
            (
                f.name.as_str(),
                range,
                f.source_closure(),
                f.parameter_names(),
            )
        }),
    )?;
    let mut ids = HashSet::new();
    let (constant_definitions, remaining_constant_bytes) = constants::restore(
        image.constants,
        &sources,
        &mut ids,
        image.format_version,
        &image.records,
        &sizes,
    )?;
    let mut type_definitions = records::restore(&image.records, &sources)?;
    let mut decoder = Decoder::new(
        image.format_version,
        &sources,
        entry,
        &constant_definitions,
        ids,
    );
    if image.format_version >= IR_PROCESS && process::has_wrapper(&sources) {
        decoder.process = Some(process::Types::restore(&type_definitions, &sources)?);
    }
    if image.format_version == IR_PROCESS_TASKS
        || (image.format_version >= IR_WIDE_BUNDLE && process::has_task_wrapper(&sources))
    {
        decoder.tasks = Some(process::TaskTypes::restore(&type_definitions, &sources)?);
    }
    if image.format_version == IR_STOP_CAPTURE || signatures.iter().any(Signature::captures_stops) {
        decoder.stop = Some(attempt::check_types(&type_definitions, &sources)?);
    }
    decoder.remaining_constant_bytes = remaining_constant_bytes;
    decoder.records = &image.records;
    decoder.layouts = &sizes;
    decoder.signatures = &signatures;
    decoder.references = references;
    decoder.restore_defaults(&mut type_definitions, image.defaults)?;
    let function_definitions = signatures
        .iter()
        .zip(bodies)
        .map(|(signature, (span, body))| {
            decoder.source = span.function_source(&sources, entry, signature.is_main())?;
            decoder.function(signature, span, body)
        })
        .collect::<Result<_, _>>()?;
    decoder.source = entry;
    let Entry::TopLevel(body) = image.entry;
    if signatures.iter().any(Signature::is_main) && !body.is_empty() {
        return Err("ambiguous entry");
    }
    let statements = body
        .into_iter()
        .map(|node| decoder.statement(node, None))
        .collect::<Result<_, _>>()?;
    if decoder.imported_temps.values().any(|(_, used)| !used) {
        return Err("unused temporary from imported default");
    }
    let split_index = decoder.split_index;
    let stop = decoder.stop;
    let pending_copies = decoder.pending_copies;
    let mut program = Program {
        string_heap_limit: image.string_heap_limit,
        array_heap_limit: image.array_heap_limit,
        constant_definitions,
        type_definitions,
        function_definitions,
        statements,
    };
    let data = records::program_arrays(&program, Some(&sizes), data)?;
    let (required, nested, static_iteration) = operation_requirements(&program);
    let format = data
        .formats(&image.records, &image.generic_origins, || {
            split_index || required >= 13
        })
        .map(|(ir, _)| ir);
    let required_format = if format >= Some(IR_VALUE_SELECTION) {
        // Formats since IR 62 already include the expanded IDs.
        format
    } else if image.format_version == IR_EXPANDED_IDS {
        if !exceeds_ir_ids(&program, largest_ids(&program), prior_ir_capacity(format)) {
            return Err("IR format exceeds the required capacity");
        }
        Some(IR_EXPANDED_IDS)
    } else if format == Some(IR_MULTI_FILE) {
        Some(project_ir_version(&program, largest_ids(&program)))
    } else if image.format_version == IR_ORDERED_BINDINGS
        && (matches!(format, Some(IR_STDIN..=IR_BUNDLED))
            || (format == Some(IR_UTF8)
                && exceeds_ir_ids(&program, largest_ids(&program), IR_UTF8)))
    {
        Some(IR_ORDERED_BINDINGS)
    } else if image.format_version == IR_COMPACT && matches!(format, Some(IR_STDIN..=IR_EQUALITY)) {
        Some(IR_COMPACT)
    } else if format < Some(IR_UTF8)
        && (bytes.len() > WIDE_BYTES || needs_large_ir(&program, largest_ids(&program)))
    {
        Some(IR_LARGE)
    } else {
        format
    };
    if required_format != (image.format_version >= IR_STATIC_DATA).then_some(image.format_version) {
        return Err("data or source table does not match IR format");
    }
    let generic = image.format_version == IR_GENERICS
        || (image.format_version >= IR_STATIC_DATA && !image.generic_origins.is_empty());
    let mut origins = generics::restore(
        image.generic_origins,
        generic,
        &sources,
        &program.type_definitions,
        program
            .function_definitions
            .iter()
            .map(|f| (f.name.as_str(), f.span, f.lowering.is_some())),
    )?;
    for def in &mut program.type_definitions {
        def.generic_origin = origins.remove(&def.name);
    }
    for f in &mut program.function_definitions {
        f.generic_origin = origins.remove(&f.name);
    }
    if image.format_version >= IR_BORROWED_RECORDS {
        let mut declarations = borrows::Declarations::default();
        for f in &program.function_definitions {
            if f.lowering == Some(super::LoweringKind::FunctionDispatch) {
                let mut end = f.span.start();
                for p in f.parameters.iter().filter(|p| p.borrow.is_some()) {
                    if p.span.start() <= end {
                        return Err("borrowed arguments out of order");
                    }
                    declarations.argument(&sources, f.span, p.span)?;
                    end = p.span.end();
                }
                continue;
            }
            declarations.check(
                &sources,
                &program.type_definitions,
                f.span,
                f.lowering.is_none()
                    && !f.is_const
                    && (!records::closure_name(&f.name)
                        || image.format_version >= IR_BORROWED_FUNCTION_VALUES),
                f.generic_origin.as_ref(),
                f.parameters.iter().map(|p| borrows::Parameter {
                    name: &p.name,
                    record: match p.ty {
                        Type::Named(id) => Some(id.0),
                        _ => None,
                    },
                    borrowed: p.borrow.is_some(),
                    marker: p.borrow,
                }),
            )?;
        }
    }
    functions::check_helpers(&program, image.format_version, &image.records)?;
    let captures = match stop {
        Some(stop) => attempt::check(&program, &image.records, stop)?,
        None => attempt::Checked::default(),
    };
    if format == Some(IR_PROCESS_SESSIONS)
        || (image.format_version >= IR_EXPANDED_IDS && process::has_session_wrapper(&sources))
    {
        process::check_session_calls(&program, &sources)?;
    }
    let match_helpers = constants::check_initializers(
        &program.constant_definitions,
        &image.records,
        |id, site, root| {
            constants::matches::ir(
                program.function_definitions.get(id)?,
                &image.records,
                site,
                root,
            )
        },
    )?;
    display::verify(&program, image.format_version, &image.records)?;
    if image.format_version < IR_LARGE
        && bytes.len()
            > byte_limit(
                required >= 16,
                has_display(&program),
                nested || record_format || image.format_version >= IR_WIDE,
            )
    {
        return Err("image too large");
    }
    if image.format_version < IR_NESTED && nested {
        return Err("nested arrays require format 20");
    }
    if image.format_version < 18 && required >= 18 {
        return Err("array capacity requires format 18");
    }
    if image.format_version < 16 && required >= 16 {
        return Err("dynamic array requires format 16");
    }
    if image.format_version < 15 && required >= 15 {
        return Err("array management requires format 15");
    }
    // A larger node number alone does not create a dynamic string.
    // Also check split indexes when the image omits all ownership markers.
    if image.format_version == 13
        || records::has_array_fields(&image.records)
        || split_index
        || !pending_copies.is_empty()
        || required >= 13
    {
        if image.format_version < 13 {
            return Err("string ownership requires format 13");
        }
        records::check_ownership(&image.records, &sizes)?;
        let static_iteration = static_iteration
            && !split_index
            && pending_copies.is_empty()
            && !records::has_array_fields(&image.records);
        owners::verify(
            &program,
            static_iteration,
            &sizes,
            &image.records,
            (image.format_version >= IR_UTF8).then_some(&sources),
            pending_copies,
            &captures,
        )?;
    }
    // Validate every ownership operation before executing saved functions.
    constants::calls::check_ir(&program, &match_helpers)?;
    Ok(Loaded {
        format_version,
        semantics_version: image.semantics_version,
        program: program.into(),
        vm_origins: HashMap::new(),
        vm_constants: Vec::new(),
        sources,
        call_depth_limit: image.call_depth_limit,
    })
}
