//! Stack machine images. On load, the VM consumes these instructions directly.
use super::owners::{Helper, Owners};
use super::{
    ARRAY_NODES, BinaryOp, DYNAMIC_NODES, Element, Fixed, Integer, LEGACY_NODES, LEGACY_SLOTS,
    Loaded, MAX_NODES, MAX_SLOTS, NESTED_NODES, NonZeroU32, Operator, Program, Read, Scalar,
    SourceFile, VM_NESTED, VM_WIDE, ValueType, check_limits, decode_bounded,
    functions::SourceRange, validate_name,
};
use super::{ConversionSyntax, FileData, constants, element::Leaf, generics, records};
use crate::ir::constant_usage::{NamedValues, Values};
use crate::{
    bytecode::{self as bc, BytecodeProgram, InstructionKind as I, InstructionOrigin},
    ir::{ExprKind, LogicalOp, NodeId, StatementKind},
    types::IntegerType,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
mod steps;
mod verify;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VmImage {
    vm_format_version: u16,
    #[serde(default, skip_serializing_if = "steps::Layout::named")]
    instruction_fields: steps::Layout,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::read_fields"
    )]
    slot_fields: Option<String>,
    semantics_version: u16,
    source_id: usize,
    source_name: String,
    source_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    imports: Vec<super::sources::ImportedFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    records: Vec<records::Record>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    generic_origins: Vec<generics::Origin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    constants: Vec<constants::Declaration>,
    string_heap_limit: u64,
    array_heap_limit: u64,
    call_depth_limit: NonZeroU32,
    functions: Vec<Procedure>,
    entry: Body,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Procedure {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_const: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    helper: Option<Helper>,
    declaration: SourceRange,
    name: String,
    parameter_count: usize,
    result: Option<ValueType>,
    body: Body,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    // (last instruction, declaration index, reference expression NodeId)
    constant_uses: Vec<(usize, usize, usize)>,
    slots: Vec<Slot>,
    instructions: Vec<Step>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
struct Slot {
    #[serde(skip)]
    ordered: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    borrowed: bool,
    name: String,
    ty: ValueType,
    mutable: bool,
}

const SLOT_FIELDS: &str = "name,ty,borrowed,mutable";

impl Serialize for Slot {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.ordered {
            (&self.name, self.ty, self.borrowed, self.mutable).serialize(s)
        } else {
            Slot::serialize(self, s)
        }
    }
}

impl<'de> Deserialize<'de> for Slot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{
            MapAccess, SeqAccess, Visitor,
            value::{MapAccessDeserializer, SeqAccessDeserializer},
        };
        struct SlotVisitor;
        impl<'de> Visitor<'de> for SlotVisitor {
            type Value = Slot;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a VM slot")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Slot::deserialize(MapAccessDeserializer::new(map))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                let (name, ty, borrowed, mutable) =
                    Deserialize::deserialize(SeqAccessDeserializer::new(seq))?;
                Ok(Slot {
                    ordered: true,
                    name,
                    ty,
                    borrowed,
                    mutable,
                })
            }
        }
        d.deserialize_any(SlotVisitor)
    }
}

#[derive(Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
struct Step {
    origin: Option<(usize, SourceRange)>,
    if_condition: Option<usize>,
    op: Op,
    #[serde(skip)]
    layout: steps::Layout,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Construct {
        record: usize,
        has_base: bool,
        fields: Vec<FieldSlot>,
    },
    Field {
        record: usize,
        field: usize,
    },
    BorrowFixed {
        slot: usize,
        array: Fixed,
    },
    BorrowFixedField {
        slot: usize,
        name: String,
        array: Fixed,
        path: records::FixedPath,
    },
    IndexCheck,
    RangeCheck,
    Allocate(Element),
    Capacity(Element),
    Reserve(u64),
    OpenSlot,
    Initialize,
    DynamicIndex(Element),
    DynamicLength(Element),
    LastOwner,
    RetainArray,
    FreeArray,
    Array(Fixed),
    Length(Fixed),
    Index(Fixed),
    CheckElement(usize),
    SetElement(usize),
    CheckPath {
        slot: usize,
        depth: usize,
    },
    SetPath {
        slot: usize,
        depth: usize,
    },
    Binary {
        #[serde(with = "Operator")]
        operator: BinaryOp,
        ty: Scalar,
    },
    Not,
    BitNot(Scalar),
    String(String),
    MonotonicNs,
    ArgumentCount,
    ArgumentGet,
    ProcessTask {
        operation: super::process::Task,
        outcome: usize,
    },
    ProcessRun {
        request: usize,
        outcome: usize,
    },
    FileRead(FileData),
    FileWriteNew(FileData),
    ReadLine,
    DecodeUtf8,
    Concat,
    Retain,
    Release,
    Borrow(usize),
    ByteLength,
    ByteAt,
    StringIndex,
    ConvertInteger {
        from: Scalar,
        to: Scalar,
    },
    ConvertNumeric {
        from: Scalar,
        to: Scalar,
        #[serde(with = "super::numeric")]
        mode: crate::types::ConversionMode,
    },
    StringEqual,
    StringNotEqual,
    I64(i64),
    Integer(Integer),
    F32Bits(u32),
    Negate(Scalar),
    Less(Scalar),
    Bool(bool),
    F64Bits(u64),
    Load(usize),
    Store(usize),
    Assign(usize),
    Add(Scalar),
    LessI64,
    Print(Scalar),
    Flush,
    Write {
        ty: Scalar,
        quoted: bool,
    },
    Call {
        function: usize,
        arguments: usize,
    },
    Return(bool),
    Jump(usize),
    JumpIfFalse(usize),
    // Internal attempt checks do not produce source branch events.
    CaptureCheck(usize),
    AndThen(usize),
    OrElse(usize),
    For(usize),
    Break(usize),
    Continue(usize),
    Halt,
}

// Keep the numeric spelling of explicit fields from VM format 16.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum FieldSlot {
    Explicit(usize),
    Generated { generated: usize },
    Default { default: usize },
}

impl FieldSlot {
    fn id(&self) -> usize {
        match *self {
            Self::Explicit(id)
            | Self::Generated { generated: id }
            | Self::Default { default: id } => id,
        }
    }

    fn origin(&self) -> bc::FieldOrigin {
        match self {
            Self::Explicit(_) => bc::FieldOrigin::Explicit,
            Self::Generated { .. } => bc::FieldOrigin::Generated,
            Self::Default { .. } => bc::FieldOrigin::Default,
        }
    }
}

// Shared limits for the source table, functions and constant declarations.
fn ir_capacity(version: u16) -> u16 {
    match version {
        super::VM_DIRECT_DISPATCH => super::IR_DIRECT_DISPATCH,
        super::VM_BORROWED_FUNCTION_VALUES => super::IR_BORROWED_FUNCTION_VALUES,
        super::VM_GENERIC_FUNCTION_VALUES => super::IR_GENERIC_FUNCTION_VALUES,
        super::VM_BORROWED_RECORDS => super::IR_BORROWED_RECORDS,
        super::VM_FIXED_FIELD_SLICES => super::IR_FIXED_FIELD_SLICES,
        super::VM_STOP_CAPTURE => super::IR_STOP_CAPTURE,
        super::VM_FUNCTION_DISPATCH => super::IR_FUNCTION_DISPATCH,
        super::VM_ENUM_FUNCTIONS => super::IR_ENUM_FUNCTIONS,
        super::VM_RECORD_FUNCTIONS => super::IR_RECORD_FUNCTIONS,
        super::VM_TEXT_FUNCTIONS => super::IR_TEXT_FUNCTIONS,
        super::VM_MATCH_ARGUMENTS => super::IR_MATCH_ARGUMENTS,
        super::VM_CONSTANT_FUNCTIONS => super::IR_CONSTANT_FUNCTIONS,
        super::VM_CONSTANT_OPERATIONS => super::IR_CONSTANT_OPERATIONS,
        super::VM_TUPLES => super::IR_TUPLES,
        super::VM_VALUE_SELECTION => super::IR_VALUE_SELECTION,
        super::VM_EXPANDED_IDS.. => super::IR_EXPANDED_IDS,
        super::VM_PROCESS_SESSIONS.. => super::IR_PROCESS_SESSIONS,
        super::VM_CLOCK.. => super::IR_CLOCK,
        super::VM_DATA_CONSTANTS => super::IR_DATA_CONSTANTS,
        super::VM_CONSTANT_MATCHES => super::IR_CONSTANT_MATCHES,
        super::VM_LARGE_PROJECT.. => super::IR_LARGE_PROJECT,
        super::VM_EXTENDED_IDS.. => super::IR_ORDERED_BINDINGS,
        super::VM_BUNDLED => super::IR_BUNDLED,
        super::VM_ENUM_ARRAYS => super::IR_ENUM_ARRAYS,
        super::VM_EQUALITY => super::IR_EQUALITY,
        super::VM_FILES => super::IR_FILES,
        super::VM_ARGUMENTS => super::IR_ARGUMENTS,
        super::VM_STDIN => super::IR_STDIN,
        super::VM_UTF8 => super::IR_UTF8,
        super::VM_LARGE => super::IR_LARGE,
        _ => super::IR_CONSTANT_EXPRESSIONS,
    }
}

// Choose the largest IDs available before VM 53 using the operands
// that survived lowering. Binding IDs in the IR do not affect VM slots.
fn prior_vm_capacity(data: Option<u16>) -> u16 {
    match data {
        Some(super::VM_MULTI_FILE..) => super::VM_LARGE_PROJECT,
        Some(super::VM_UTF8..) => super::VM_EXTENDED_IDS,
        _ => super::VM_LARGE,
    }
}

fn node_limit(version: u16) -> usize {
    match version {
        super::VM_LARGE.. => super::ir_node_limit(ir_capacity(version)),
        VM_NESTED.. => NESTED_NODES,
        11.. => DYNAMIC_NODES,
        10 => ARRAY_NODES,
        9 => MAX_NODES,
        _ => LEGACY_NODES,
    }
}

impl Procedure {
    // Earlier versions always allocate at least one more slot for the tag.
    // The verifier checks every instruction and the complete target list.
    fn direct_dispatch(&self) -> bool {
        self.helper == Some(Helper::Dispatch) && self.body.slots.len() == self.parameter_count
    }
}

impl VmImage {
    fn all_slots_mut(&mut self) -> impl Iterator<Item = &mut Slot> {
        std::iter::once(&mut self.entry)
            .chain(self.functions.iter_mut().map(|f| &mut f.body))
            .flat_map(|body| &mut body.slots)
    }

    fn has_display(&self) -> bool {
        self.functions
            .iter()
            .any(|f| f.helper == Some(Helper::Display))
    }

    // Lowering can discard unused defaults. Select and verify the format
    // from the types that actually remain in the bytecode, including
    // instructions unreachable from the entry point.
    fn operand_types(&self) -> impl Iterator<Item = ValueType> + '_ {
        let fields = self.records.iter().flat_map(records::Record::field_types);
        let results = self.functions.iter().filter_map(|f| f.result);
        let bodies = std::iter::once(&self.entry).chain(self.functions.iter().map(|f| &f.body));
        fields.chain(results).chain(bodies.flat_map(|body| {
            let slots = body.slots.iter().map(|s| s.ty);
            slots.chain(body.instructions.iter().filter_map(|step| match step.op {
                Op::Array(a)
                | Op::Length(a)
                | Op::Index(a)
                | Op::BorrowFixed { array: a, .. }
                | Op::BorrowFixedField { array: a, .. } => Some(ValueType::Array(a)),
                Op::Allocate(dynamic)
                | Op::DynamicLength(dynamic)
                | Op::DynamicIndex(dynamic)
                | Op::Capacity(dynamic) => Some(ValueType::Dynamic { dynamic }),
                _ => None,
            }))
        }))
    }

    fn has_nested(&self) -> bool {
        self.operand_types().any(ValueType::nested)
            || std::iter::once(&self.entry)
                .chain(self.functions.iter().map(|f| &f.body))
                .any(|b| {
                    b.instructions
                        .iter()
                        .any(|s| matches!(s.op, Op::CheckPath { .. } | Op::SetPath { .. }))
                })
    }

    fn displays_record(&self) -> bool {
        self.functions.iter().any(|f| {
            f.helper == Some(Helper::Display)
                && f.body
                    .slots
                    .first()
                    .is_some_and(|s| matches!(s.ty, ValueType::Record { .. }))
        })
    }

    // Scan every type operand, including unreachable instructions.
    fn function_values(&self) -> Vec<Values> {
        if !self.functions.iter().any(|f| f.is_const) {
            return vec![Values::Scalars; self.functions.len()];
        }
        let named = NamedValues::new(self.records.iter().map(|record| {
            let fields = record.field_types().filter_map(ValueType::record_id);
            (record.variants.is_some(), fields)
        }));
        let mut calls = Vec::new();
        let flags = self
            .functions
            .iter()
            .enumerate()
            .map(|(id, f)| {
                let mut used = f
                    .result
                    .into_iter()
                    .chain(f.body.slots.iter().map(|s| s.ty))
                    .map(|ty| named.of(&ty.ir()))
                    .max()
                    .unwrap_or(Values::Scalars);
                for step in &f.body.instructions {
                    match step.op {
                        Op::Call { function, .. } => calls.push((id, function)),
                        Op::Array(a)
                        | Op::Index(a)
                        | Op::Length(a)
                        | Op::BorrowFixedField { array: a, .. }
                        | Op::BorrowFixed { array: a, .. } => {
                            used = used.max(named.of(&ValueType::Array(a).ir()))
                        }
                        Op::Field { record, .. } | Op::Construct { record, .. } => {
                            used = used.max(named.get(record))
                        }
                        Op::String(_)
                        | Op::Concat
                        | Op::Retain
                        | Op::Release
                        | Op::ByteLength
                        | Op::ByteAt
                        | Op::StringIndex
                        | Op::StringEqual
                        | Op::StringNotEqual => used = used.max(Values::Text),
                        _ => {}
                    }
                }
                used
            })
            .collect();
        crate::ir::constant_usage::propagate(flags, calls)
    }

    // The VM verifier works before restoring source text. During loading
    // we also check this ID against the type declared by std:runtime.
    fn stop_type(&self) -> Result<Option<usize>, &'static str> {
        let capture = self
            .functions
            .iter()
            .find(|f| f.helper == Some(Helper::StopCapture));
        if capture.is_none() && self.vm_format_version != super::VM_STOP_CAPTURE {
            return Ok(None);
        }
        let Some(ValueType::Record { record }) = capture.and_then(|f| f.result) else {
            return Err("missing VM attempt result");
        };
        let ValueType::Record { record: stop } = records::get(&self.records, record)?.field(2)?
        else {
            return Err("missing VM stop type");
        };
        Ok(Some(stop))
    }

    fn data_version(
        &self,
        layouts: Option<&[records::Layout]>,
        function_values: &[Values],
    ) -> Result<Option<u16>, &'static str> {
        let mut data = records::Data::new(&self.constants, &self.source_text, &self.imports)
            .with_functions(self.functions.iter().any(|f| f.is_const));
        for (f, &used) in self.functions.iter().zip(function_values) {
            if f.is_const {
                data = data.with_values(used);
            }
        }
        // Flush and clock reads need their own encodings even when the
        // program has no owned values. Neither implies ownership lowering.
        for step in std::iter::once(&self.entry)
            .chain(self.functions.iter().map(|f| &f.body))
            .flat_map(|body| &body.instructions)
        {
            data = data.max(match step.op {
                Op::BorrowFixedField { .. } => records::Data::FixedFieldSlices,
                Op::MonotonicNs => records::Data::Clock,
                Op::Flush => records::Data::Flush,
                Op::ConvertInteger { .. } => records::Data::Extended,
                Op::ConvertNumeric { .. } => records::Data::NumericConversions,
                _ => records::Data::Basic,
            });
        }
        let required = self.operation_version();
        data = data.max(match required {
            super::VM_PROCESS_SESSIONS => records::Data::ProcessSessions,
            super::VM_PROCESS_TASKS => records::Data::ProcessTasks,
            super::VM_PROCESS => records::Data::Process,
            super::VM_FILES.. => records::Data::Files,
            super::VM_ARGUMENTS => records::Data::Arguments,
            super::VM_STDIN => records::Data::Stdin,
            super::VM_UTF8 => records::Data::Utf8,
            super::VM_SLICES => records::Data::Slices,
            _ => records::Data::Basic,
        });
        for ty in self.operand_types() {
            data.include(ty, layouts)?;
        }
        for f in &self.functions {
            if f.body
                .slots
                .iter()
                .take(f.parameter_count)
                .any(|s| s.borrowed && matches!(s.ty, ValueType::Record { .. }))
            {
                data = data.max(records::Data::BorrowedRecords);
            }
            if f.helper == Some(Helper::StopCapture) {
                data = data.max(records::Data::StopCapture);
            } else if f.helper == Some(Helper::Dispatch) {
                data = data.max(if f.direct_dispatch() {
                    records::Data::DirectDispatch
                } else {
                    records::Data::FunctionDispatch
                });
            } else if f.helper == Some(Helper::IfValue) {
                data = data.max(records::Data::ValueSelection);
            } else if f.helper == Some(Helper::Equality) {
                data = data.max(records::Data::Equality);
            }
            if f.helper == Some(Helper::Display)
                && let Some(parameter) = f.body.slots.first()
            {
                data.include_display(parameter.ty);
            }
        }
        Ok(data
            .formats(&self.records, &self.generic_origins, || required >= 8)
            .map(|(_, vm)| vm))
    }

    fn base_version(&self) -> u16 {
        if !self.generic_origins.is_empty() {
            return super::VM_GENERICS;
        }
        if self.entry.slots.len() > LEGACY_SLOTS
            || self
                .functions
                .iter()
                .any(|f| f.body.slots.len() > LEGACY_SLOTS)
        {
            return VM_WIDE;
        }
        if !self.records.is_empty() {
            return records::formats(&self.records, self.displays_record()).1;
        }
        if self.has_nested() {
            return VM_NESTED;
        }
        let mut version = self.operation_version();
        if !self.imports.is_empty() {
            version = super::VM_MODULES;
        } else if self.has_display() {
            version = version.max(12);
        }
        let mut max_id = 0;
        let mut longest = 0;
        for b in std::iter::once(&self.entry).chain(self.functions.iter().map(|f| &f.body)) {
            longest = longest.max(b.instructions.len());
            for step in &b.instructions {
                if let Some((id, _)) = &step.origin {
                    max_id = max_id.max(*id);
                }
            }
        }
        if max_id >= LEGACY_NODES {
            version = version.max(9);
        }
        let limit = node_limit(version);
        if max_id >= limit || longest > 2 * limit + 2 {
            VM_WIDE
        } else {
            version
        }
    }

    fn body_exceeds(&self, functions: usize, nodes: usize) -> bool {
        self.functions.len() > functions
            || std::iter::once(&self.entry)
                .chain(self.functions.iter().map(|f| &f.body))
                .any(|body| {
                    // A copied constant has both a payload origin and a use site.
                    body.constant_uses.iter().any(|&(_, _, id)| id >= nodes)
                        || body
                            .instructions
                            .iter()
                            .any(|step| step.origin.as_ref().is_some_and(|(id, _)| *id >= nodes))
                })
    }

    // When the body fits, only a constant's origin can require more IDs.
    fn constant_threshold(&self, version: u16) -> Option<usize> {
        let nodes = node_limit(version);
        (!self.body_exceeds(super::function_limit(ir_capacity(version)), nodes)).then_some(nodes)
    }

    fn byte_limit(&self) -> usize {
        if self.vm_format_version >= super::VM_LARGE_PROJECT {
            return super::MAX_BYTES;
        }
        if self.vm_format_version >= super::VM_STDIN {
            return super::COMPACT_BYTES;
        }
        if self.vm_format_version == super::VM_UTF8 {
            return super::UTF8_BYTES;
        }
        if self.vm_format_version == super::VM_LARGE {
            return super::LARGE_BYTES;
        }
        super::byte_limit(
            self.operation_version() >= 11,
            self.has_display(),
            self.has_nested() || !self.records.is_empty() || self.vm_format_version >= VM_WIDE,
        )
    }

    fn operation_version(&self) -> u16 {
        self.operation_requirements().0
    }

    fn operation_requirements(&self) -> (u16, bool) {
        let mut iteration = super::Iteration::default();
        let version =
            self.functions
                .iter()
                .fold(self.entry.required_version(&mut iteration), |v, f| {
                    v.max(match f.helper {
                        Some(
                            Helper::Display
                            | Helper::Equality
                            | Helper::MatchBinding
                            | Helper::MatchSelect
                            | Helper::IfValue
                            | Helper::Dispatch
                            | Helper::StopCapture,
                        ) => 7,
                        Some(Helper::SliceView) => super::VM_SLICES,
                        Some(h) if h.manager() => 10,
                        Some(_) => 8,
                        None => 1,
                    })
                    .max(f.result.map_or(1, ValueType::vm_version))
                    .max(f.body.required_version(&mut iteration))
                });
        iteration.required(version, 8, 11)
    }
}

impl Fixed {
    fn from_machine(element: &bc::Type, length: usize) -> Result<Self, &'static str> {
        Self::new(Element::from_machine(element)?, length)
    }
}

impl Element {
    fn from_machine(mut ty: &bc::Type) -> Result<Self, &'static str> {
        let mut dims = Vec::new();
        loop {
            match ty {
                bc::Type::Array { element, length } => {
                    dims.push(Some(*length));
                    ty = element;
                }
                bc::Type::DynamicArray { element } => {
                    dims.push(None);
                    ty = element;
                }
                bc::Type::Named(record) => {
                    return Self::new(Leaf::Record { record: *record }, &dims);
                }
                _ => return Self::new(Leaf::Scalar(Scalar::from_machine(ty)?), &dims),
            }
        }
    }

    fn machine(self) -> bc::Type {
        self.ir().into()
    }
}

impl ValueType {
    fn vm_version(self) -> u16 {
        match self {
            Self::Scalar(t) => t.vm_version(),
            Self::Record { .. } => 1,
            Self::Array(_) => 7,
            Self::Dynamic { .. } => 11,
        }
    }
    fn from_machine(ty: &bc::Type) -> Result<Self, &'static str> {
        match ty {
            bc::Type::Named(id) => Ok(Self::Record { record: *id }),
            bc::Type::DynamicArray { element } => Ok(Self::Dynamic {
                dynamic: Element::from_machine(element)?,
            }),
            bc::Type::Array { element, length } => {
                Ok(Self::Array(Fixed::from_machine(element, *length)?))
            }
            _ => Ok(Self::Scalar(Scalar::from_machine(ty)?)),
        }
    }
    fn machine(self) -> bc::Type {
        self.ir().into()
    }
}

impl Scalar {
    fn vm_version(self) -> u16 {
        match self {
            Self::String => 3,
            Self::I64 | Self::F64 | Self::Bool => 1,
            _ => 2,
        }
    }

    fn machine(self) -> bc::Type {
        self.ir().into()
    }
    fn from_machine(ty: &bc::Type) -> Result<Self, &'static str> {
        match ty {
            bc::Type::Bool => Ok(Self::Bool),
            bc::Type::String => Ok(Self::String),
            bc::Type::Integer(t) => Ok(Self::Integer(*t)),
            bc::Type::F32 => Ok(Self::F32),
            bc::Type::F64 => Ok(Self::F64),
            _ => Err("unsupported VM type"),
        }
    }
}

// Keep the reason for each jump. The loader checks destinations without
// parsing the source or lowering the program again.
#[derive(Default)]
struct Branches {
    constants: HashMap<NodeId, (usize, NodeId)>,
    string_indices: std::collections::HashSet<NodeId>,
    logical: HashMap<NodeId, LogicalOp>,
    capture_checks: std::collections::HashSet<NodeId>,
    loops: HashMap<NodeId, LoopJump>,
    borrowed: std::collections::HashSet<NodeId>,
}

enum LoopJump {
    For,
    Break,
    Continue,
}

impl Branches {
    fn collect(program: &Program) -> Self {
        let mut branches = Self::default();
        // VM_CONSTANT_FUNCTIONS also records scalar integers and integer arrays.
        let include_integers = program.function_definitions.iter().any(|f| f.is_const)
            || program
                .constant_definitions
                .iter()
                .any(|c| c.evaluation_steps.is_some());
        crate::ir::visit_program(
            program,
            &mut |e| {
                if let ExprKind::Constant { id, value } = &e.kind
                    && (include_integers || constants::typed(&value.ty))
                {
                    branches.constants.insert(value.id, (*id, e.id));
                }
                if let ExprKind::ConvertInteger {
                    syntax: ConversionSyntax::StringIndex,
                    ..
                } = &e.kind
                {
                    branches.string_indices.insert(e.id);
                }
                if let ExprKind::Logical { op, .. } = &e.kind {
                    branches.logical.insert(e.id, *op);
                }
            },
            &mut |s| {
                if matches!(&s.kind, StatementKind::Binding { borrowed: true, .. }) {
                    branches.borrowed.insert(s.id);
                }
                if matches!(
                    s.kind,
                    StatementKind::If {
                        branch: crate::ir::BranchOrigin::Check,
                        ..
                    }
                ) {
                    branches.capture_checks.insert(s.id);
                }
                let kind = match s.kind {
                    StatementKind::For { .. } => LoopJump::For,
                    StatementKind::Break => LoopJump::Break,
                    StatementKind::Continue => LoopJump::Continue,
                    _ => return,
                };
                branches.loops.insert(s.id, kind);
            },
        );
        branches
    }
}

impl Step {
    fn encode(
        i: &bc::Instruction,
        branches: &Branches,
        slots: &[bc::Slot],
        types: &[crate::ir::TypeDefinition],
    ) -> Result<Self, &'static str> {
        let node = match i.origin {
            InstructionOrigin::Synthetic => None,
            InstructionOrigin::Source { node_id, .. } => Some(node_id),
        };
        let loop_jump = node.and_then(|id| branches.loops.get(&id));
        let binary = |operator, ty| Op::Binary { operator, ty };
        let op = match &i.kind {
            I::Construct {
                type_id,
                has_base,
                fields,
            } => Op::Construct {
                record: *type_id,
                has_base: *has_base,
                fields: fields
                    .iter()
                    .map(|f| match f.origin {
                        bc::FieldOrigin::Explicit => FieldSlot::Explicit(f.field_id),
                        bc::FieldOrigin::Generated => FieldSlot::Generated {
                            generated: f.field_id,
                        },
                        bc::FieldOrigin::Default => FieldSlot::Default {
                            default: f.field_id,
                        },
                    })
                    .collect(),
            },
            I::FieldGet { type_id, field_id } => Op::Field {
                record: *type_id,
                field: *field_id,
            },
            I::BorrowFixed {
                slot,
                element,
                length,
                path,
            } => {
                let array = Fixed::from_machine(element, *length)?;
                if path.is_empty() {
                    Op::BorrowFixed { slot: *slot, array }
                } else {
                    let owner = slots.get(*slot).ok_or("unknown fixed field owner")?;
                    Op::BorrowFixedField {
                        slot: *slot,
                        name: owner.name.clone(),
                        array,
                        path: records::FixedPath::encode(path),
                    }
                }
            }
            I::ArrayIndexCheck => Op::IndexCheck,
            I::ArrayRangeCheck => Op::RangeCheck,
            I::ArrayAllocate {
                element,
                element_width,
            } => {
                let ty = Element::from_machine(element)?;
                if *element_width != crate::ir::element_width(types, &ty.ir()) {
                    return Err("wrong VM element width");
                }
                Op::Allocate(ty)
            }
            I::ArrayReserve { element_width } => Op::Reserve(*element_width),
            I::ArrayCapacity { element } => Op::Capacity(Element::from_machine(element)?),
            I::ArrayOpenSlot => Op::OpenSlot,
            I::ArrayInitialize => Op::Initialize,
            I::DynamicIndex { element } => Op::DynamicIndex(Element::from_machine(element)?),
            I::DynamicArrayLength { element } => Op::DynamicLength(Element::from_machine(element)?),
            I::ArrayReleaseOwner => Op::LastOwner,
            I::ArrayFree => Op::FreeArray,
            I::ArrayRetain => Op::RetainArray,
            I::ConstructArray { element, length } => {
                Op::Array(Fixed::from_machine(element, *length)?)
            }
            I::Index { element, length } => Op::Index(Fixed::from_machine(element, *length)?),
            I::ArrayLength { element, length } => {
                Op::Length(Fixed::from_machine(element, *length)?)
            }
            I::ArrayCheck { slot, path } if path.len() == 1 => Op::CheckElement(*slot),
            I::ArrayAssign { slot, path } if path.len() == 1 => Op::SetElement(*slot),
            I::ArrayCheck { slot, path } => Op::CheckPath {
                slot: *slot,
                depth: path.len(),
            },
            I::ArrayAssign { slot, path } => Op::SetPath {
                slot: *slot,
                depth: path.len(),
            },
            I::PushInteger(n, IntegerType::I64) => {
                Op::I64((*n).try_into().map_err(|_| "integer out of range")?)
            }
            I::PushInteger(n, t) => Op::Integer(Integer {
                ty: Scalar::Integer(*t),
                value: *n,
            }),
            I::PushF32(n) => Op::F32Bits(n.to_bits()),
            I::Negate(ty) => Op::Negate(Scalar::from_machine(ty)?),
            I::PushF64(n) => Op::F64Bits(n.to_bits()),
            I::PushBool(b) => Op::Bool(*b),
            I::PushString(text) => Op::String(text.clone()),
            I::StringByteLength => Op::ByteLength,
            I::StringByteAt => Op::ByteAt,
            I::ConvertInteger {
                from: IntegerType::I64,
                to: IntegerType::U8,
            } if node.is_some_and(|n| branches.string_indices.contains(&n)) => Op::StringIndex,
            I::ConvertNumeric { from, to, mode } => Op::ConvertNumeric {
                from: (*from).into(),
                to: (*to).into(),
                mode: *mode,
            },
            I::ConvertInteger { from, to } => Op::ConvertInteger {
                from: Scalar::Integer(*from),
                to: Scalar::Integer(*to),
            },
            I::Equal(bc::Type::String) => Op::StringEqual,
            I::NotEqual(bc::Type::String) => Op::StringNotEqual,
            I::Load(s) => Op::Load(*s),
            I::Store(s) if node.is_some_and(|id| branches.borrowed.contains(&id)) => Op::Borrow(*s),
            I::Store(s) => Op::Store(*s),
            I::MonotonicNs => Op::MonotonicNs,
            I::ArgumentCount => Op::ArgumentCount,
            I::ArgumentGet => Op::ArgumentGet,
            I::FileReadText => Op::FileRead(FileData::Text),
            I::FileReadBytes => Op::FileRead(FileData::Bytes),
            I::FileWriteNew => Op::FileWriteNew(FileData::Text),
            I::FileWriteBytesNew => Op::FileWriteNew(FileData::Bytes),
            I::ProcessRun {
                request_type,
                outcome_type,
            } => Op::ProcessRun {
                request: *request_type,
                outcome: *outcome_type,
            },
            I::Task {
                operation,
                outcome_type,
            } => Op::ProcessTask {
                operation: super::process::Task::try_from(*operation)?,
                outcome: *outcome_type,
            },
            I::ReadLine => Op::ReadLine,
            I::StringFromUtf8Bytes => Op::DecodeUtf8,
            I::StringConcat => Op::Concat,
            I::StringManage { retain: true } => Op::Retain,
            I::StringManage { retain: false } => Op::Release,
            I::Assign(s) => Op::Assign(*s),
            I::Write { ty, quoted } => Op::Write {
                ty: Scalar::from_machine(ty)?,
                quoted: *quoted,
            },
            I::Flush => Op::Flush,
            I::Print(ty) => Op::Print(Scalar::from_machine(ty)?),
            I::Add(ty) => Op::Add(Scalar::from_machine(ty)?),
            I::Less(bc::Type::Integer(IntegerType::I64)) => Op::LessI64,
            I::Less(t) => Op::Less(Scalar::from_machine(t)?),
            I::Not => Op::Not,
            I::BitNot(ty) => Op::BitNot(Scalar::Integer(*ty)),
            I::Wrapping(op, ty) => binary(BinaryOp::Wrapping(*op), Scalar::Integer(*ty)),
            I::Subtract(ty) => binary(BinaryOp::Subtract, Scalar::from_machine(ty)?),
            I::Multiply(ty) => binary(BinaryOp::Multiply, Scalar::from_machine(ty)?),
            I::Divide(ty) => binary(BinaryOp::Divide, Scalar::from_machine(ty)?),
            I::Equal(ty) => binary(BinaryOp::Equal, Scalar::from_machine(ty)?),
            I::NotEqual(ty) => binary(BinaryOp::NotEqual, Scalar::from_machine(ty)?),
            I::LessEqual(ty) => binary(BinaryOp::LessEqual, Scalar::from_machine(ty)?),
            I::Greater(ty) => binary(BinaryOp::Greater, Scalar::from_machine(ty)?),
            I::GreaterEqual(ty) => binary(BinaryOp::GreaterEqual, Scalar::from_machine(ty)?),
            I::Remainder(ty) => binary(BinaryOp::Remainder, Scalar::Integer(*ty)),
            I::BitAnd(ty) => binary(BinaryOp::BitAnd, Scalar::Integer(*ty)),
            I::BitOr(ty) => binary(BinaryOp::BitOr, Scalar::Integer(*ty)),
            I::BitXor(ty) => binary(BinaryOp::BitXor, Scalar::Integer(*ty)),
            I::ShiftLeft(ty) => binary(BinaryOp::ShiftLeft, Scalar::Integer(*ty)),
            I::ShiftRight(ty) => binary(BinaryOp::ShiftRight, Scalar::Integer(*ty)),
            I::Call {
                function_id,
                argument_count,
            } => Op::Call {
                function: *function_id,
                arguments: *argument_count,
            },
            I::Return { has_value } => Op::Return(*has_value),
            I::Jump(j) => match loop_jump {
                Some(LoopJump::Break) => Op::Break(*j),
                Some(LoopJump::Continue) => Op::Continue(*j),
                _ => Op::Jump(*j),
            },
            I::JumpIfFalse(j) if matches!(loop_jump, Some(LoopJump::For)) => Op::For(*j),
            I::JumpIfFalse(j) if node.is_some_and(|id| branches.capture_checks.contains(&id)) => {
                Op::CaptureCheck(*j)
            }
            I::JumpIfFalse(j) => match node.and_then(|id| branches.logical.get(&id)) {
                Some(LogicalOp::And) => Op::AndThen(*j),
                Some(LogicalOp::Or) => Op::OrElse(*j),
                None => Op::JumpIfFalse(*j),
            },
            I::Halt => Op::Halt,
            _ => return Err("unsupported VM operation"),
        };
        let origin = match i.origin {
            InstructionOrigin::Synthetic => None,
            InstructionOrigin::Source { span, node_id } => {
                Some((node_id.0, SourceRange::encode(span)?))
            }
        };
        Ok(Self {
            op,
            origin,
            if_condition: i.if_condition.map(|id| id.0),
            layout: steps::Layout::Named,
        })
    }
    fn decode(
        self,
        sources: &super::SourceMap,
        slots: &[bc::Slot],
        layouts: &[records::Layout],
    ) -> Result<bc::Instruction, &'static str> {
        // The slot already carries the checked element type and length.
        let path = |slot: usize, depth: usize| {
            let mut ty = &slots.get(slot).ok_or("invalid VM array slot")?.ty;
            let mut path = Vec::new();
            for _ in 0..depth {
                let (element, length) = match ty {
                    bc::Type::Array { element, length } => (element, Some(*length)),
                    bc::Type::DynamicArray { element } => (element, None),
                    _ => return Err("invalid VM array slot"),
                };
                ty = element;
                path.push(bc::ArrayAccess {
                    element: ty.clone(),
                    length,
                });
            }
            Ok(path)
        };
        let kind = match self.op {
            Op::Construct {
                record,
                has_base,
                fields,
            } => I::Construct {
                type_id: record,
                has_base,
                fields: fields
                    .into_iter()
                    .map(|slot| bc::ConstructField {
                        field_id: slot.id(),
                        origin: slot.origin(),
                    })
                    .collect(),
            },
            Op::Field { record, field } => I::FieldGet {
                type_id: record,
                field_id: field,
            },
            Op::BorrowFixed { slot, array } => I::BorrowFixed {
                slot,
                element: array.element.machine(),
                length: array.length,
                path: Vec::new(),
            },
            Op::BorrowFixedField {
                slot, array, path, ..
            } => I::BorrowFixed {
                slot,
                element: array.element.machine(),
                length: array.length,
                path: path.decode(),
            },
            Op::IndexCheck => I::ArrayIndexCheck,
            Op::RangeCheck => I::ArrayRangeCheck,
            Op::Allocate(element) => I::ArrayAllocate {
                element: element.machine(),
                element_width: element.width(layouts)?,
            },
            Op::Reserve(element_width) => I::ArrayReserve { element_width },
            Op::Capacity(element) => I::ArrayCapacity {
                element: element.machine(),
            },
            Op::OpenSlot => I::ArrayOpenSlot,
            Op::Initialize => I::ArrayInitialize,
            Op::DynamicIndex(element) => I::DynamicIndex {
                element: element.machine(),
            },
            Op::DynamicLength(element) => I::DynamicArrayLength {
                element: element.machine(),
            },
            Op::LastOwner => I::ArrayReleaseOwner,
            Op::FreeArray => I::ArrayFree,
            Op::RetainArray => I::ArrayRetain,
            Op::Array(a) => I::ConstructArray {
                element: a.element.machine(),
                length: a.length,
            },
            Op::Length(a) => I::ArrayLength {
                element: a.element.machine(),
                length: a.length,
            },
            Op::Index(a) => I::Index {
                element: a.element.machine(),
                length: a.length,
            },
            Op::CheckPath { slot, depth } => I::ArrayCheck {
                slot,
                path: path(slot, depth)?,
            },
            Op::SetPath { slot, depth } => I::ArrayAssign {
                slot,
                path: path(slot, depth)?,
            },
            Op::CheckElement(slot) => I::ArrayCheck {
                slot,
                path: path(slot, 1)?,
            },
            Op::SetElement(slot) => I::ArrayAssign {
                slot,
                path: path(slot, 1)?,
            },
            Op::I64(n) => I::PushInteger(n.into(), IntegerType::I64),
            Op::Integer(n) => I::PushInteger(n.value, n.checked_type()?),
            Op::F32Bits(bits) => I::PushF32(f32::from_bits(bits)),
            Op::Negate(ty) => I::Negate(ty.machine()),
            Op::Less(ty) => I::Less(ty.machine()),
            Op::Not => I::Not,
            Op::BitNot(t) => I::BitNot(t.integer()?),
            Op::Binary { operator, ty } => match operator {
                BinaryOp::Subtract => I::Subtract(ty.machine()),
                BinaryOp::Multiply => I::Multiply(ty.machine()),
                BinaryOp::Divide => I::Divide(ty.machine()),
                BinaryOp::Equal => I::Equal(ty.machine()),
                BinaryOp::NotEqual => I::NotEqual(ty.machine()),
                BinaryOp::LessEqual => I::LessEqual(ty.machine()),
                BinaryOp::Greater => I::Greater(ty.machine()),
                BinaryOp::GreaterEqual => I::GreaterEqual(ty.machine()),
                BinaryOp::Remainder => I::Remainder(ty.integer()?),
                BinaryOp::BitAnd => I::BitAnd(ty.integer()?),
                BinaryOp::BitOr => I::BitOr(ty.integer()?),
                BinaryOp::BitXor => I::BitXor(ty.integer()?),
                BinaryOp::ShiftLeft => I::ShiftLeft(ty.integer()?),
                BinaryOp::ShiftRight => I::ShiftRight(ty.integer()?),
                BinaryOp::Wrapping(op) => I::Wrapping(op, ty.integer()?),
                BinaryOp::Add | BinaryOp::Less => return Err("invalid binary operator tag"),
            },
            Op::F64Bits(bits) => I::PushF64(f64::from_bits(bits)),
            Op::Bool(b) => I::PushBool(b),
            Op::String(text) => I::PushString(text),
            Op::ByteLength => I::StringByteLength,
            Op::ByteAt => I::StringByteAt,
            Op::ConvertNumeric { from, to, mode } => {
                let (from, to) = super::numeric::checked(from, to, mode)?;
                I::ConvertNumeric { from, to, mode }
            }
            Op::ConvertInteger { from, to } => I::ConvertInteger {
                from: from.integer()?,
                to: to.integer()?,
            },
            Op::StringIndex => I::ConvertInteger {
                from: IntegerType::I64,
                to: IntegerType::U8,
            },
            Op::StringEqual => I::Equal(bc::Type::String),
            Op::StringNotEqual => I::NotEqual(bc::Type::String),
            Op::Load(s) => I::Load(s),
            Op::Borrow(s) | Op::Store(s) => I::Store(s),
            Op::MonotonicNs => I::MonotonicNs,
            Op::ArgumentCount => I::ArgumentCount,
            Op::ArgumentGet => I::ArgumentGet,
            Op::FileRead(FileData::Text) => I::FileReadText,
            Op::FileRead(FileData::Bytes) => I::FileReadBytes,
            Op::FileWriteNew(FileData::Text) => I::FileWriteNew,
            Op::FileWriteNew(FileData::Bytes) => I::FileWriteBytesNew,
            Op::ProcessRun { request, outcome } => I::ProcessRun {
                request_type: request,
                outcome_type: outcome,
            },
            Op::ProcessTask { operation, outcome } => I::Task {
                operation: operation.operation(),
                outcome_type: outcome,
            },
            Op::ReadLine => I::ReadLine,
            Op::DecodeUtf8 => I::StringFromUtf8Bytes,
            Op::Concat => I::StringConcat,
            Op::Retain => I::StringManage { retain: true },
            Op::Release => I::StringManage { retain: false },
            Op::Assign(s) => I::Assign(s),
            Op::Write { ty, quoted } => I::Write {
                ty: ty.machine(),
                quoted,
            },
            Op::Flush => I::Flush,
            Op::Print(ty) => I::Print(ty.machine()),
            Op::Add(ty) => I::Add(ty.machine()),
            Op::LessI64 => I::Less(bc::Type::Integer(IntegerType::I64)),
            Op::Call {
                function,
                arguments,
            } => I::Call {
                function_id: function,
                argument_count: arguments,
            },
            Op::Return(has_value) => I::Return { has_value },
            Op::Jump(j) | Op::Break(j) | Op::Continue(j) => I::Jump(j),
            Op::JumpIfFalse(j)
            | Op::CaptureCheck(j)
            | Op::For(j)
            | Op::AndThen(j)
            | Op::OrElse(j) => I::JumpIfFalse(j),
            Op::Halt => I::Halt,
        };
        let origin = match self.origin {
            None => InstructionOrigin::Synthetic,
            Some((node, range)) => InstructionOrigin::Source {
                node_id: NodeId(node),
                span: range.decode(range.source(sources)?)?,
            },
        };
        Ok(bc::Instruction {
            kind,
            origin,
            if_condition: self.if_condition.map(NodeId),
        })
    }
}

impl Body {
    fn required_version(&self, iteration: &mut super::Iteration) -> u16 {
        let slots = self.slots.iter().map(|s| {
            if s.borrowed && !matches!(s.ty, ValueType::Record { .. }) {
                super::VM_SLICES
            } else {
                s.ty.vm_version()
            }
        });
        let ops = self.instructions.iter().map(|step| match step.op {
            Op::ArgumentCount | Op::ArgumentGet => super::VM_ARGUMENTS,
            Op::FileRead(_) | Op::FileWriteNew(_) => super::VM_FILES,
            Op::ProcessRun { .. } => super::VM_PROCESS,
            Op::ProcessTask { operation, .. } if operation.is_session() => {
                super::VM_PROCESS_SESSIONS
            }
            Op::ProcessTask { .. } => super::VM_PROCESS_TASKS,
            Op::ReadLine => super::VM_STDIN,
            Op::DecodeUtf8 => super::VM_UTF8,
            Op::BorrowFixedField { .. } => super::VM_FIXED_FIELD_SLICES,
            Op::BorrowFixed { .. } => super::VM_SLICES,
            // A protected assignment can check a fixed row without allocating
            // any storage. The procedure and verifier check the image version.
            Op::IndexCheck => 7,
            Op::RetainArray => super::VM_ARRAY_FIELDS,
            Op::Reserve(_) | Op::Capacity(_) | Op::OpenSlot => 13,
            Op::RangeCheck => {
                iteration.range_check = true;
                1
            }
            Op::Borrow(slot)
                if self
                    .slots
                    .get(slot)
                    .is_some_and(|s| matches!(s.ty, ValueType::Array(_))) =>
            {
                iteration.fixed_borrow = true;
                1
            }
            Op::Allocate(_)
            | Op::Initialize
            | Op::DynamicIndex(_)
            | Op::DynamicLength(_)
            | Op::LastOwner
            | Op::FreeArray => 11,
            Op::Borrow(_) | Op::Concat | Op::Retain | Op::Release => 8,
            Op::Array(_)
            | Op::Index(_)
            | Op::Length(_)
            | Op::CheckElement(_)
            | Op::SetElement(_)
            | Op::CheckPath { .. }
            | Op::SetPath { .. } => 7,
            Op::Binary { .. } | Op::Not | Op::BitNot(_) => 6,
            Op::For(_) | Op::Break(_) | Op::Continue(_) => 5,
            Op::AndThen(_) | Op::OrElse(_) => 4,
            Op::String(_)
            | Op::ByteLength
            | Op::ByteAt
            | Op::StringIndex
            | Op::StringEqual
            | Op::StringNotEqual => 3,
            Op::Integer(_) | Op::F32Bits(_) | Op::Negate(_) | Op::Less(_) => 2,
            Op::Add(t) | Op::Print(t) => t.vm_version(),
            _ => 1,
        });
        slots.chain(ops).max().unwrap_or(1)
    }

    fn encode(
        slots: Vec<bc::Slot>,
        parameters: &[crate::ir::Parameter],
        instructions: &[bc::Instruction],
        branches: &Branches,
        types: &[crate::ir::TypeDefinition],
    ) -> Result<Self, &'static str> {
        Ok(Self {
            constant_uses: instructions
                .iter()
                .enumerate()
                .filter_map(|(pc, step)| {
                    let InstructionOrigin::Source { node_id, .. } = step.origin else {
                        return None;
                    };
                    branches
                        .constants
                        .get(&node_id)
                        .map(|&(id, site)| (pc, id, site.0))
                })
                .collect(),
            instructions: instructions
                .iter()
                .map(|i| Step::encode(i, branches, &slots, types))
                .collect::<Result<_, _>>()?,
            slots: slots
                .into_iter()
                .enumerate()
                .map(|(i, s)| {
                    Ok(Slot {
                        ordered: false,
                        borrowed: parameters.get(i).is_some_and(|p| p.borrow.is_some()),
                        name: s.name,
                        ty: ValueType::from_machine(&s.ty)?,
                        mutable: s.mutable,
                    })
                })
                .collect::<Result<_, &'static str>>()?,
        })
    }
    fn decode(
        self,
        sources: &super::SourceMap,
        layouts: &[records::Layout],
    ) -> Result<(Vec<bc::Slot>, Vec<bc::Instruction>), &'static str> {
        let slots: Vec<_> = self
            .slots
            .into_iter()
            .map(|s| bc::Slot {
                name: s.name,
                ty: s.ty.machine(),
                mutable: s.mutable,
            })
            .collect();
        let instructions = self
            .instructions
            .into_iter()
            .map(|i| i.decode(sources, &slots, layouts))
            .collect::<Result<_, _>>()?;
        Ok((slots, instructions))
    }
}

/// A save failure, with the counts used by the verifier when a VM body exceeds its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmSaveError {
    Message(&'static str),
    BodySize {
        /// Index in Program::function_definitions, or None for the top-level entry.
        function: Option<usize>,
        slots: usize,
        slot_limit: usize,
        instructions: usize,
        instruction_limit: usize,
    },
}

impl VmSaveError {
    /// The same message returned by save_vm and save_vm_with_sources.
    pub fn message(self) -> &'static str {
        match self {
            Self::Message(message) => message,
            Self::BodySize { .. } => "invalid VM body size",
        }
    }
}

impl From<&'static str> for VmSaveError {
    fn from(message: &'static str) -> Self {
        Self::Message(message)
    }
}

/// Build VM bytecode from the same checked program as save_ir.
/// The resulting bytes include the source and the VM instructions.
pub fn save_vm(
    program: &Program,
    source: &SourceFile,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    save_vm_from(program, super::sources::Inputs::one(source)?, limit).map_err(VmSaveError::message)
}

/// Save VM instructions with the same source map and checks as save_ir_with_sources.
pub fn save_vm_with_sources(
    program: &Program,
    sources: &super::SourceMap,
    limit: NonZeroU32,
) -> Result<Vec<u8>, &'static str> {
    save_vm_with_sources_detailed(program, sources, limit).map_err(VmSaveError::message)
}

/// Save a VM image and identify the first oversized function or entry on failure.
pub fn save_vm_with_sources_detailed(
    program: &Program,
    sources: &super::SourceMap,
    limit: NonZeroU32,
) -> Result<Vec<u8>, VmSaveError> {
    save_vm_from(program, super::sources::Inputs::from_map(sources)?, limit)
}

// Constant expressions have their own source nodes outside the bytecode.
fn constants_reach(constants: &[crate::ir::ConstantDefinition], nodes: usize) -> bool {
    constants.iter().any(|c| {
        let mut high = false;
        crate::ir::input::visit_expr(&c.value, &mut |e| high |= e.id.0 >= nodes);
        crate::ir::input::visit_expr(&c.initializer, &mut |e| high |= e.id.0 >= nodes);
        high
    })
}

fn save_vm_from(
    program: &Program,
    inputs: super::sources::Inputs<'_>,
    limit: NonZeroU32,
) -> Result<Vec<u8>, VmSaveError> {
    super::save_ir_from(program, inputs.clone(), limit)?;
    let source = inputs.entry;
    let vm = bc::lower(program).map_err(|_| "could not lower to VM")?;
    let branches = Branches::collect(program);
    let mut functions = Vec::new();
    // Lowering keeps function and parameter order. Runtime slots carry no
    // borrow marker, so copy it from the checked IR for the image verifier.
    if vm.functions.len() != program.function_definitions.len() {
        return Err("VM function count does not match IR".into());
    }
    for (f, source_function) in vm.functions.into_iter().zip(&program.function_definitions) {
        if f.name != source_function.name || f.parameter_count != source_function.parameters.len() {
            return Err("VM function does not match IR".into());
        }
        let result = match &f.return_type {
            bc::ReturnType::Value(ty) => Some(ValueType::from_machine(ty)?),
            bc::ReturnType::Void => None,
        };
        functions.push(Procedure {
            is_const: source_function.is_const,
            helper: Helper::encode(f.lowering)?,
            name: f.name,
            declaration: SourceRange::encode(f.declaration)?,
            parameter_count: f.parameter_count,
            result,
            body: Body::encode(
                f.slots,
                &source_function.parameters,
                &f.instructions,
                &branches,
                &program.type_definitions,
            )?,
        });
    }
    let records = records::encode(program)?;
    // Constant expressions use the IR node layout expected by ir_capacity.
    let layout = super::NodeLayout::Named.for_program(&inputs, &records);
    let mut image = VmImage {
        vm_format_version: 1,
        instruction_fields: steps::Layout::Named,
        slot_fields: None,
        semantics_version: 1,
        source_id: source.id().index(),
        source_name: source.name().into(),
        source_text: source.text().into(),
        imports: inputs.imports,
        records,
        generic_origins: generics::encode(program)?,
        constants: constants::encode(layout, program)?,
        array_heap_limit: vm.array_heap_limit,
        string_heap_limit: vm.string_heap_limit,
        call_depth_limit: limit,
        functions,
        entry: Body::encode(
            vm.slots,
            &[],
            &vm.instructions,
            &branches,
            &program.type_definitions,
        )?,
    };
    let function_values = image.function_values();
    let data = image.data_version(None, &function_values)?;
    image.vm_format_version = if data < Some(super::VM_VALUE_SELECTION)
        && image
            .constant_threshold(prior_vm_capacity(data))
            .is_none_or(|limit| constants_reach(&program.constant_definitions, limit))
    {
        image.constants = constants::encode(super::NodeLayout::OrderedBindings, program)?;
        super::VM_EXPANDED_IDS
    } else if let Some(version @ super::VM_UTF8..) = data {
        // Bytecode uses local slots. Count functions and origin IDs,
        // including constants, independently of the IR's binding IDs.
        let more_ids = image
            .constant_threshold(version)
            .is_none_or(|limit| constants_reach(&program.constant_definitions, limit));
        if version >= super::VM_PROCESS || more_ids {
            image.constants = constants::encode(super::NodeLayout::OrderedBindings, program)?;
        }
        match version {
            super::VM_MULTI_FILE if more_ids => super::VM_PROJECT_IDS,
            _ if more_ids => version.max(super::VM_EXTENDED_IDS),
            _ => version,
        }
    } else if image.body_exceeds(super::WIDE_FUNCTIONS, NESTED_NODES)
        || constants_reach(&program.constant_definitions, NESTED_NODES)
    {
        super::VM_LARGE
    } else {
        data.unwrap_or_else(|| image.base_version())
    };
    if image.vm_format_version >= super::VM_CONVERSIONS {
        image.instruction_fields = if image.vm_format_version >= super::VM_ENUM_ARRAYS {
            steps::Layout::Ordered
        } else {
            steps::Layout::OmitNullCondition
        };
        for body in
            std::iter::once(&mut image.entry).chain(image.functions.iter_mut().map(|f| &mut f.body))
        {
            for step in &mut body.instructions {
                step.layout = image.instruction_fields;
            }
        }
    }
    let serialize =
        |image: &VmImage| serde_json::to_vec(image).map_err(|_| "could not encode VM image");
    let mut bytes = serialize(&image)?;
    if bytes.len() > super::WIDE_BYTES && image.vm_format_version < super::VM_LARGE {
        image.vm_format_version = super::VM_LARGE;
        bytes = serialize(&image)?;
    } else if bytes.len() > image.byte_limit() && image.vm_format_version < VM_NESTED {
        image.vm_format_version = VM_WIDE;
        bytes = serialize(&image)?;
    }
    if matches!(
        image.vm_format_version,
        super::VM_MULTI_FILE | super::VM_EXTENDED_IDS
    ) && bytes.len() > super::COMPACT_BYTES
    {
        if bytes.len() > super::MAX_BYTES {
            return Err("image too large".into());
        }
        verify::program(&image, &function_values)?;
        image.vm_format_version = if image.vm_format_version == super::VM_MULTI_FILE {
            super::VM_DENSE_PROJECT
        } else {
            super::VM_DENSE_IDS
        };
        return serialize(&image).map_err(Into::into);
    }
    let oversized = bytes.len() > image.byte_limit();
    if oversized && image.vm_format_version != super::VM_EXPANDED_IDS {
        return Err("image too large".into());
    }
    // Verify the program with its original ID limits before packing the slots.
    verify::program(&image, &function_values)?;
    if oversized {
        drop(bytes);
        image.vm_format_version = super::VM_ORDERED_SLOTS;
        image.slot_fields = Some(SLOT_FIELDS.into());
        for slot in image.all_slots_mut() {
            slot.ordered = true;
        }
        bytes = serialize(&image)?;
        if bytes.len() > super::MAX_BYTES {
            return Err("image too large".into());
        }
    }
    Ok(bytes)
}

/// Validate the stack and all control-flow edges before exposing any instructions.
pub fn load_vm(reader: impl Read) -> Result<Loaded<BytecodeProgram>, &'static str> {
    decode_bounded(reader, decode_vm)
}

fn check_session_calls(
    functions: &[Procedure],
    sources: &crate::source::SourceMap,
) -> Result<(), &'static str> {
    for (name, task) in super::process::session_wrappers(sources)? {
        let f = functions
            .iter()
            .find(|f| f.name == name && f.helper.is_none())
            .ok_or("missing VM process session wrapper")?;
        let steps = &f.body.instructions;
        let n = task.operation().arity();
        let Some(Step {
            op: Op::Call {
                function,
                arguments,
            },
            origin: Some((_, span)),
            ..
        }) = steps.get(n)
        else {
            return Err("missing VM process session call");
        };
        let helper = functions
            .get(*function)
            .ok_or("missing VM process session helper")?;
        let call = helper.body.instructions.get(3 * n).map(|s| &s.op);
        if *arguments != n
            || f.parameter_count != n
            || !f.declaration.contains(span)
            || !(0..n).all(|i| matches!(steps[i].op, Op::Load(slot) if slot == i))
            || helper.declaration != *span
            || !matches!(call, Some(Op::ProcessTask { operation, .. }) if operation.operation() == task.operation())
        {
            return Err("invalid VM process session call");
        }
    }
    Ok(())
}

fn decode_vm(bytes: &[u8]) -> Result<Loaded<BytecodeProgram>, &'static str> {
    super::check_image_size(bytes, |version| {
        (super::VM_LARGE_PROJECT..=super::MAX_VM_FORMAT).contains(&version)
    })?;
    let mut image: VmImage = serde_json::from_slice(bytes).map_err(|_| "invalid VM image")?;
    if bytes.len() > image.byte_limit() {
        return Err("image too large");
    }
    let format_version = image.vm_format_version;
    let ordered = format_version == super::VM_ORDERED_SLOTS;
    if image.slot_fields.take().as_deref() != ordered.then_some(SLOT_FIELDS) {
        return Err("invalid slot fields");
    }
    for slot in image.all_slots_mut() {
        if slot.ordered != ordered {
            return Err("invalid slot layout");
        }
        slot.ordered = false;
    }
    if ordered {
        image.vm_format_version = super::VM_EXPANDED_IDS;
        if super::encoded_size(&image)? <= super::MAX_BYTES {
            return Err("image fits the named slot format");
        }
    } else if matches!(
        format_version,
        super::VM_DENSE_PROJECT | super::VM_DENSE_IDS
    ) {
        super::check_dense_size(&image, bytes.len(), super::COMPACT_BYTES, super::MAX_BYTES)?;
        image.vm_format_version = if format_version == super::VM_DENSE_PROJECT {
            super::VM_MULTI_FILE
        } else {
            super::VM_EXTENDED_IDS
        };
    }
    if !matches!(image.vm_format_version, 1..=super::MAX_VM_FORMAT) || image.semantics_version != 1
    {
        return Err("unsupported version");
    }
    check_limits(
        image.string_heap_limit,
        image.array_heap_limit,
        image.call_depth_limit,
    )?;
    let stop_type = image.stop_type()?;
    let function_values = image.function_values();
    let (layouts, data_version) =
        verify::program(&image, &function_values).map_err(VmSaveError::message)?;
    let check_constants = match image.vm_format_version {
        super::VM_EXPANDED_IDS => image.constant_threshold(prior_vm_capacity(data_version)),
        super::VM_LARGE
            if bytes.len() <= super::WIDE_BYTES
                && !image.body_exceeds(super::WIDE_FUNCTIONS, NESTED_NODES) =>
        {
            Some(NESTED_NODES)
        }
        super::VM_EXTENDED_IDS | super::VM_PROJECT_IDS => {
            data_version.and_then(|version| image.constant_threshold(version))
        }
        _ => None,
    };
    let modular = image.vm_format_version == super::VM_MODULES
        || (image.vm_format_version > super::VM_MODULES && !image.imports.is_empty());
    let sources = super::sources::restore(
        image.source_id,
        image.source_name,
        image.source_text,
        image.imports,
        modular,
    )?;
    let entry = sources.files().next().ok_or("missing image source")?;
    let mut ids = std::collections::HashSet::new();
    if !image.constants.is_empty() {
        for body in std::iter::once(&image.entry).chain(image.functions.iter().map(|f| &f.body)) {
            ids.extend(body.constant_uses.iter().map(|&(_, _, id)| NodeId(id)));
            ids.extend(
                body.instructions
                    .iter()
                    .filter_map(|s| s.origin.as_ref().map(|(id, _)| NodeId(*id))),
            );
        }
    }
    let (vm_constants, _) = constants::restore(
        image.constants,
        &sources,
        &mut ids,
        ir_capacity(image.vm_format_version),
        &image.records,
        &layouts,
    )?;
    let match_helpers =
        constants::check_initializers(&vm_constants, &image.records, |id, site, root| {
            verify::constant_match(image.functions.get(id)?, &image.records, site, root)
        })?;
    if check_constants.is_some_and(|limit| !constants_reach(&vm_constants, limit)) {
        return Err("VM format exceeds the required capacity");
    }
    records::check_closure_sources(
        &image.records,
        &sources,
        image.vm_format_version >= super::VM_FUNCTION_DISPATCH,
        image.functions.iter().map(|f| {
            (
                f.name.as_str(),
                &f.declaration,
                !f.is_const && f.helper.is_none(),
                f.body
                    .slots
                    .iter()
                    .take(f.parameter_count)
                    .map(|s| s.name.as_str()),
            )
        }),
    )?;
    let definitions = records::restore(&image.records, &sources)?;
    if let Some(stop) = stop_type
        && super::attempt::check_types(&definitions, &sources)? != stop
    {
        return Err("wrong VM stop type");
    }
    if data_version == Some(super::VM_PROCESS_SESSIONS)
        || (image.vm_format_version >= super::VM_EXPANDED_IDS
            && super::process::has_session_wrapper(&sources))
    {
        check_session_calls(&image.functions, &sources)?;
    }
    if image.vm_format_version == super::VM_PROCESS_TASKS
        || (image.vm_format_version >= super::VM_WIDE_BUNDLE
            && super::process::has_task_wrapper(&sources))
    {
        let types = super::process::TaskTypes::restore(&definitions, &sources)?;
        for f in &image.functions {
            for step in &f.body.instructions {
                if let Op::ProcessTask { operation, outcome } = step.op {
                    let (argument, result) = types.signature(operation)?;
                    if f.body.slots.first().map(|s| s.ty) != Some(argument) || outcome != result {
                        return Err("invalid VM process task types");
                    }
                }
            }
        }
    }
    let spans = image
        .functions
        .iter()
        .map(|f| {
            let source = f
                .declaration
                .function_source(&sources, entry, f.name == "main")?;
            f.declaration.decode(source)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let generic = image.vm_format_version == super::VM_GENERICS
        || (image.vm_format_version >= super::VM_STATIC_DATA && !image.generic_origins.is_empty());
    let vm_origins = generics::restore(
        image.generic_origins,
        generic,
        &sources,
        &definitions,
        image
            .functions
            .iter()
            .zip(&spans)
            .map(|(f, &span)| (f.name.as_str(), span, f.helper.is_some())),
    )?;
    let mut declarations = Vec::new();
    let mut functions = Vec::new();
    let mut borrows = super::borrows::Declarations::default();
    for (f, declaration) in image.functions.into_iter().zip(spans) {
        if image.vm_format_version >= super::VM_CONSTANT_FUNCTIONS {
            let mut calls = Vec::new();
            let mut valid = !f.body.slots.iter().any(|s| s.borrowed);
            for step in &f.body.instructions {
                match step.op {
                    Op::Call { function, .. } => calls.push(function),
                    // Only ownership helpers introduce borrowed locals.
                    Op::Borrow(_) if f.helper != Some(Helper::Expression) => valid = false,
                    _ => {}
                }
            }
            declarations.push(constants::calls::Declaration {
                marked: f.is_const,
                constants: f.body.constant_uses.iter().map(|&(_, id, _)| id).collect(),
                calls,
                valid,
            });
        }
        if f.helper == Some(Helper::Dispatch) {
            // Slots keep the mode. The generated loads keep the source ranges.
            let mut arguments = HashMap::new();
            for step in &f.body.instructions {
                if let Op::Load(slot) = step.op
                    && f.body.slots.get(slot).is_some_and(|p| p.borrowed)
                {
                    let (_, site) = step
                        .origin
                        .as_ref()
                        .ok_or("missing VM borrowed argument origin")?;
                    if let Some(previous) = arguments.insert(slot, site) {
                        if previous != site {
                            return Err("inconsistent VM borrowed argument origin");
                        }
                    } else {
                        borrows.argument(
                            &sources,
                            declaration,
                            site.decode(site.source(&sources)?)?,
                        )?;
                    }
                }
            }
        } else if image.vm_format_version >= super::VM_BORROWED_RECORDS {
            borrows.check(
                &sources,
                &definitions,
                declaration,
                f.helper.is_none()
                    && !f.is_const
                    && (!records::closure_name(&f.name)
                        || image.vm_format_version >= super::VM_BORROWED_FUNCTION_VALUES),
                vm_origins.get(&f.name),
                f.body.slots[..f.parameter_count]
                    .iter()
                    .map(|s| super::borrows::Parameter {
                        name: &s.name,
                        record: match s.ty {
                            ValueType::Record { record } => Some(record),
                            _ => None,
                        },
                        borrowed: s.borrowed,
                        marker: None,
                    }),
            )?;
        }
        let (slots, instructions) = f.body.decode(&sources, &layouts)?;
        functions.push(bc::BytecodeFunction {
            slots,
            instructions,
            parameter_count: f.parameter_count,
            name: f.name,
            return_type: f
                .result
                .map_or(bc::ReturnType::Void, |s| bc::ReturnType::Value(s.machine())),
            external: None,
            lowering: f.helper.map(Helper::kind),
            declaration,
        });
    }
    let (slots, instructions) = image.entry.decode(&sources, &layouts)?;
    if image.vm_format_version >= super::VM_PROCESS && super::process::has_wrapper(&sources) {
        let types = super::process::Types::restore(&definitions, &sources)?;
        for step in instructions
            .iter()
            .chain(functions.iter().flat_map(|f| &f.instructions))
        {
            if let bc::InstructionKind::ProcessRun {
                request_type,
                outcome_type,
            } = step.kind
                && (request_type != types.request || outcome_type != types.outcome)
            {
                return Err("invalid process run types");
            }
        }
    }
    let program = BytecodeProgram {
        slots,
        instructions,
        functions,
        type_definitions: definitions.iter().map(bc::TypeDefinition::from).collect(),
        string_heap_limit: image.string_heap_limit,
        array_heap_limit: image.array_heap_limit,
    };
    if image.vm_format_version >= super::VM_CONSTANT_FUNCTIONS {
        constants::calls::check(
            &vm_constants,
            &program,
            &definitions,
            declarations,
            &match_helpers,
            &function_values,
        )?;
    } else if vm_constants.iter().any(|c| c.evaluation_steps.is_some()) {
        return Err("constant calls require VM format 58");
    }
    Ok(Loaded {
        format_version,
        semantics_version: image.semantics_version,
        program: program.into(),
        vm_origins,
        vm_constants,
        sources,
        call_depth_limit: image.call_depth_limit,
    })
}

impl Loaded<BytecodeProgram> {
    /// Inspect declarations and length uses retained alongside the lowered instructions.
    pub fn constants(&self) -> &[crate::ir::ConstantDefinition] {
        &self.vm_constants
    }

    /// Look up the template and use sites of a concrete type or function.
    /// Keep the loaded image alongside the executable to inspect these spans.
    pub fn generic_origin(&self, name: &str) -> Option<&crate::ast::GenericOrigin> {
        self.vm_origins.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::image::{load_ir, save_ir};
    use crate::source::{SourceId, SourceMap};

    fn versions(code: &str) -> (u16, u16) {
        let sources = SourceMap::with_anonymous("types.ceru", code);
        let source = sources.get(SourceId::ANONYMOUS).unwrap();
        let program = crate::compile_source_to_ir(source).unwrap();
        let depth = NonZeroU32::new(128).unwrap();
        let ir = save_ir(&program, source, depth).unwrap();
        let vm = save_vm(&program, source, depth).unwrap();
        (
            load_ir(&ir[..]).unwrap().format_version(),
            load_vm(&vm[..]).unwrap().format_version(),
        )
    }

    #[test]
    fn enum_fields_in_unused_parameters_select_the_new_format() {
        let nested = "type Batch { events: [Event; 2] }
                      type Event { state: State }
                      enum State { Ready, Waiting }
                      type Point { x: i64 }
                      const fn ignore(batches: [Batch; 2]) -> i64 { return 1; }
                      const fn first(p: Point) -> i64 { return p.x; }";
        assert_eq!(versions(nested), (69, 62));

        let unrelated = "enum State { Ready, Waiting }
                         type Point { x: i64 }
                         fn unrelated(state: State) -> State { return state; }
                         const fn first(p: Point) -> i64 { return p.x; }
                         const N: i64 = first(Point { x: 9 });
                         print(N);";
        assert_eq!(versions(unrelated), (68, 61));
    }
}
