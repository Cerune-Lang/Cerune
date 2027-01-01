#[cfg(test)]
pub(crate) use aggregates::visit_program as visit_program_mut;
mod aggregates;
pub mod image;
mod input;
pub(crate) use input::{visit_body, visit_program};
mod constant_records;
mod constant_usage;
mod ownership;
pub(crate) mod string_usage;

pub const DEFAULT_STRING_HEAP_LIMIT: u64 = 64 * 1024 * 1024;
pub const DEFAULT_ARRAY_HEAP_LIMIT: u64 = 64 * 1024 * 1024;
pub mod builder;
pub mod text;

use crate::{
    source::{ConversionSyntax, Span},
    types::IntegerType,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Bool,
    String,
    Integer(IntegerType),
    F32,
    F64,
    Named(TypeId),
    Array { element: Box<Type>, length: usize },
    DynamicArray { element: Box<Type> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// 実行ごとの、生存する動的文字列のバイト数の上限です。
    pub string_heap_limit: u64,
    /// 要素領域の共通計算幅による、生存する動的配列の予算です。
    pub array_heap_limit: u64,
    pub constant_definitions: Vec<ConstantDefinition>,
    pub type_definitions: Vec<TypeDefinition>,
    pub function_definitions: Vec<FunctionDefinition>,
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantDefinition {
    /// Instructions evaluated for an initializer that refers to a const fn.
    pub evaluation_steps: Option<usize>,
    /// この定数を配列型の長さとして参照した位置です。
    pub array_length_uses: Vec<Span>,
    pub id: usize,
    pub name: String,
    pub ty: Type,
    pub initializer: Expr,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub usize);

/// One step from a record binding to a fixed array. The order follows
/// the source, so `scene.graph.edges` visits `graph` before `edges`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedField {
    pub type_id: TypeId,
    pub field_id: FieldId,
    pub field_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

/// 一回のコンパイル中で、Cerune IRの文と式を一意に識別します。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnType {
    Void,
    Value(Type),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDefinition {
    /// Declared with `const fn`. Ordinary calls still execute at run time.
    pub is_const: bool,
    /// The registered C symbol name before source modules are qualified.
    pub external: Option<String>,
    pub lowering: Option<LoweringKind>,
    pub generic_origin: Option<crate::ast::GenericOrigin>,
    pub id: FunctionId,
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: ReturnType,
    pub body: Vec<Statement>,
    pub span: Span,
}

/// 呼び出し境界の論理的な所有です。ABI上の値コピーや参照渡しとは区別します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgumentOwnership {
    /// 呼び出し側が準備した所有値を受け取り、calleeが解放または返却します。
    Owned,
    /// All arguments use the caller's storage for the duration of the call.
    Borrowed,
    /// Source calls can mix owned values with read-only slices and records.
    Mixed { borrowed_indices: Vec<usize> },
}

impl ArgumentOwnership {
    pub fn borrows(&self, parameter: usize) -> bool {
        match self {
            Self::Owned => false,
            Self::Borrowed => true,
            Self::Mixed { borrowed_indices } => borrowed_indices.binary_search(&parameter).is_ok(),
        }
    }
}

impl FunctionDefinition {
    // The compiler only emits this body for one target without captures.
    // Both image readers check the target, captures and argument order.
    fn direct_dispatch(&self) -> bool {
        self.lowering == Some(LoweringKind::FunctionDispatch)
            && matches!(self.body.as_slice(), [only] if matches!(only.kind,
                StatementKind::Return { value: Some(_) } | StatementKind::Call { .. }))
    }

    /// 所有展開と表示に使う契約です。実行器は本文の明示操作を実行します。
    pub fn argument_ownership(&self) -> ArgumentOwnership {
        match self.lowering {
            None | Some(LoweringKind::FunctionDispatch) => {
                let borrowed_indices: Vec<_> = self
                    .parameters
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| p.borrow.map(|_| i))
                    .collect();
                if borrowed_indices.is_empty() {
                    ArgumentOwnership::Owned
                } else if borrowed_indices.len() == self.parameters.len() {
                    ArgumentOwnership::Borrowed
                } else {
                    ArgumentOwnership::Mixed { borrowed_indices }
                }
            }
            Some(LoweringKind::OwnershipRelease | LoweringKind::OwnershipReplace) => {
                ArgumentOwnership::Owned
            }
            Some(
                LoweringKind::AggregateEquality
                | LoweringKind::AggregateDisplay
                | LoweringKind::MatchBinding
                | LoweringKind::StopCapture
                | LoweringKind::MatchSelect
                | LoweringKind::IfValue
                | LoweringKind::OwnershipExpression
                | LoweringKind::SliceView
                | LoweringKind::OwnershipRetain,
            ) => ArgumentOwnership::Borrowed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoweringKind {
    FunctionDispatch,
    StopCapture,
    SliceView,
    AggregateEquality,
    AggregateDisplay,
    MatchBinding,
    MatchSelect,
    IfValue,
    OwnershipExpression,
    OwnershipRetain,
    OwnershipRelease,
    OwnershipReplace,
}

/// Source conditions are observable even when a helper returns the chosen value.
/// Other helpers branch on implementation details such as enum tags and ownership.
pub(crate) fn traces_source_conditions(lowering: Option<LoweringKind>) -> bool {
    matches!(
        lowering,
        None | Some(LoweringKind::IfValue | LoweringKind::StopCapture)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub borrow: Option<Span>,
    pub id: BindingId,
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDefinition {
    pub generic_origin: Option<crate::ast::GenericOrigin>,
    /// 宣言順の選択肢名です。添字が内部タグ値に対応します。
    pub variants: Option<Vec<String>>,
    pub id: TypeId,
    pub name: String,
    pub fields: Vec<FieldDefinition>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDefinition {
    pub id: FieldId,
    pub name: String,
    pub ty: Type,
    pub default: Option<Expr>,
    pub span: Span,
}

/// ソース上の名前がどの束縛を指すかを一意に識別します。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BindingId(pub usize);

/// The condition may become a temporary read when `attempt` inserts checks.
/// Keep its original node for the branch event. An internal check has no event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchOrigin {
    Condition,
    Protected(NodeId),
    Check,
}

impl BranchOrigin {
    pub(crate) fn node(self, condition: &Expr) -> Option<NodeId> {
        match self {
            Self::Condition => Some(condition.id),
            Self::Protected(id) => Some(id),
            Self::Check => None,
        }
    }
}

/// Cerune IRの文と、その文が由来するソース範囲を表します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub id: NodeId,
    pub kind: StatementKind,
    pub span: Span,
}

/// Cerune IRの文の種類を表します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementKind {
    /// 共通IRの要素コピーの一段。未初期化の末尾へ順に所有値を格納します。
    ArrayInitialize {
        array: Expr,
        value: Expr,
    },
    /// A successful capacity check allows the next initialize instruction to write one more element.
    ArrayOpenSlot {
        value: Expr,
    },
    ArrayRetain {
        value: Expr,
    },
    /// 最後の所有を外した後、要素を解放済みの領域を回収します。
    ArrayFree {
        value: Expr,
    },
    ArrayIndexCheck {
        length: Expr,
        index: Expr,
    },
    ArrayRangeCheck {
        length: Expr,
        start: Expr,
        end: Expr,
    },
    /// 不変の動的文字列の共有／解放。静的文字列には作用しません。
    StringManage {
        value: Expr,
        retain: bool,
    },
    Binding {
        /// trueは内部の読み取り用束縛。所有元の寿命内だけ使い、独立した保持を要求しません。
        borrowed: bool,
        id: BindingId,
        mutable: bool,
        name: String,
        ty: Type,
        value: Expr,
    },
    Assignment {
        target: AssignmentTarget,
        value: Expr,
    },
    /// 複合値の表示を構成する、改行なしの値出力です。
    Write {
        value: Expr,
        quoted: bool,
    },
    FileWriteNew {
        name: Expr,
        text: Expr,
        max_bytes: Expr,
    },
    FileWriteBytesNew {
        name: Expr,
        bytes: Expr,
        max_bytes: Expr,
    },
    Flush,
    Print {
        value: Expr,
    },
    Call {
        function_id: FunctionId,
        function_name: String,
        arguments: Vec<Expr>,
    },
    Return {
        value: Option<Expr>,
    },
    If {
        branch: BranchOrigin,
        condition: Expr,
        then_body: Vec<Statement>,
        else_body: Vec<Statement>,
    },
    While {
        condition: Expr,
        body: Vec<Statement>,
    },
    For {
        initializer: Box<Statement>,
        condition: Expr,
        update: Box<Statement>,
        body: Vec<Statement>,
    },
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentTarget {
    pub id: BindingId,
    pub name: String,
    pub root_ty: Type,
    pub projections: Vec<AssignmentProjection>,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentProjection {
    DynamicIndex {
        index: Expr,
        element: Type,
        span: Span,
    },
    Index {
        index: Expr,
        element: Type,
        length: usize,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub id: NodeId,
    pub ty: Type,
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    fn indexed_path(&self) -> bool {
        let mut part = self;
        while let ExprKind::FieldAccess { base, .. } = &part.kind {
            part = base;
        }
        matches!(part.kind, ExprKind::Index { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    /// The adjacent slice window needs the length of an already evaluated
    /// argument. Replaced by ArrayLength on its read binding before execution.
    BorrowedLength {
        source: NodeId,
    },
    /// 所有展開前の反復生成。値と個数を一度評価してから各要素をコピーします。
    ArrayRepeat {
        value: Box<Expr>,
        count: Box<Expr>,
    },
    /// 所有展開前の明示コピー。展開後は確保・通常のループ・要素格納になります。
    ArrayCopy {
        value: Box<Expr>,
        range: Option<(Box<Expr>, Box<Expr>)>,
    },
    ArrayTryPush {
        source: Box<Expr>,
        item: Box<Expr>,
    },
    ArrayAppend {
        source: Box<Expr>,
        /// 借用引数なら元の配列での開始・終了の添字。通常の配列なら None。
        range: Option<(Box<Expr>, Box<Expr>)>,
        item: Box<Expr>,
    },
    ArrayReserve {
        array: Box<Expr>,
        total: Box<Expr>,
        element_width: u64,
    },
    ArrayAllocate {
        length: Box<Expr>,
        element_width: u64,
    },
    /// 一時値からの所有引き継ぎ用。最後の所有なら要素解放へ進みます。
    ArrayReleaseOwner {
        value: Box<Expr>,
    },
    /// 空文字列はEOFの内部表現です。公開enumへの変換は標準モジュールで観測できます。
    MonotonicNs,
    ArgumentCount,
    ArgumentGet {
        index: Box<Expr>,
    },
    DatabaseRun {
        request: Box<Expr>,
    },
    FfiCall {
        operation: crate::runtime::ffi::Operation,
        arguments: Vec<Expr>,
    },
    Task {
        operation: crate::runtime::task::Operation,
        arguments: Vec<Expr>,
    },
    Tcp {
        operation: crate::runtime::net::Operation,
        arguments: Vec<Expr>,
    },
    ProcessRun {
        request: Box<Expr>,
    },
    FileReadText {
        name: Box<Expr>,
        max_bytes: Box<Expr>,
    },
    FileReadBytes {
        name: Box<Expr>,
        max_bytes: Box<Expr>,
    },
    ReadLine {
        max_bytes: Box<Expr>,
    },
    /// 左から右へ評価し、新しい不変のバイト列を確保・コピーします。
    StringConcat {
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// 共通lowering前の、matchに由来する局所束縛と値分岐です。
    Let {
        binding: BindingId,
        name: String,
        value: Box<Expr>,
        body: Box<Expr>,
    },
    Conditional {
        syntax: crate::source::SelectionSyntax,
        condition: Box<Expr>,
        then_value: Box<Expr>,
        else_value: Box<Expr>,
    },
    Constant {
        id: usize,
        value: Box<Expr>,
    },
    ArrayCapacity {
        value: Box<Expr>,
    },
    /// 配列式を一度評価してから、最外側の要素数を返します。
    ArrayLength {
        value: Box<Expr>,
    },
    /// Raw unsigned byte as i64; -1 for a negative or out-of-range index.
    StringByteAt {
        value: Box<Expr>,
        index: Box<Expr>,
    },
    StringByteLength {
        value: Box<Expr>,
    },
    /// Packs the validated half-open range of a byte array into an owned string.
    StringFromUtf8Bytes {
        bytes: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
    },
    /// 浮動小数点を含む変換です。値を保つ変換と明示した切り捨てを区別します。
    ConvertNumeric {
        mode: crate::types::ConversionMode,
        from: crate::types::NumericType,
        to: crate::types::NumericType,
        syntax: ConversionSyntax,
        value: Box<Expr>,
    },
    /// 左辺で結果が決まらない場合だけ右辺を評価します。
    Logical {
        op: LogicalOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// 数値を変えずに整数型を変換します。範囲外なら失敗します。
    ConvertInteger {
        value: Box<Expr>,
        from: IntegerType,
        to: IntegerType,
        syntax: ConversionSyntax,
    },
    Boolean(bool),
    /// 不変のUTF-8文字列値です。元の表記は式のSpanから追跡します。
    String(String),
    Integer(i128),
    Float {
        text: String,
    },
    BorrowFixed {
        id: BindingId,
        name: String,
        path: Vec<FixedField>,
        length: usize,
    },
    Variable {
        id: BindingId,
        name: String,
    },
    Construct {
        type_id: TypeId,
        type_name: String,
        /// 先に評価してコピーします。存在する場合、既定値は使いません。
        base: Option<Box<Expr>>,
        fields: Vec<FieldValue>,
    },
    FieldAccess {
        type_id: TypeId,
        field_id: FieldId,
        field_name: String,
        base: Box<Expr>,
    },
    Array(Vec<Expr>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        function_id: FunctionId,
        function_name: String,
        arguments: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        value: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldValue {
    pub id: FieldId,
    pub name: String,
    pub value: Expr,
    pub origin: FieldValueOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldValueOrigin {
    Generated { span: Span },
    Explicit { span: Span },
    Default { definition_span: Span },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    Wrapping(crate::types::WrappingOp),
    ShiftLeft,
    ShiftRight,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOp {
    And,
    Or,
}

impl Type {
    pub(crate) fn contains_dynamic_array(&self) -> bool {
        match self {
            Self::DynamicArray { .. } => true,
            Self::Array { element, .. } => element.contains_dynamic_array(),
            _ => false,
        }
    }
}
impl Program {
    pub(crate) fn first_dynamic_array_span(&self) -> Option<Span> {
        for d in &self.type_definitions {
            for f in &d.fields {
                if f.ty.contains_dynamic_array() {
                    return Some(f.span);
                }
            }
        }
        for f in &self.function_definitions {
            if f.parameters.iter().any(|p| p.ty.contains_dynamic_array())
                || matches!(&f.return_type, ReturnType::Value(t) if t.contains_dynamic_array())
            {
                return Some(f.span);
            }
        }
        let span = std::cell::Cell::new(None);
        let mut copy = self.clone();
        aggregates::visit_program(
            &mut copy,
            &mut |e| {
                if span.get().is_none() && e.ty.contains_dynamic_array() {
                    span.set(Some(e.span));
                }
            },
            &mut |_| {},
        );
        span.get()
    }
}

impl Program {
    pub(crate) fn first_argument_span(&self) -> Option<Span> {
        let mut span = None;
        input::visit_program(
            self,
            &mut |e| {
                if span.is_none()
                    && matches!(
                        e.kind,
                        ExprKind::ArgumentCount | ExprKind::ArgumentGet { .. }
                    )
                {
                    span = Some(e.span);
                }
            },
            &mut |_| {},
        );
        span
    }
    pub(crate) fn first_binary_file_span(&self) -> Option<Span> {
        self.file_span(false)
    }
    pub(crate) fn first_file_span(&self) -> Option<Span> {
        self.file_span(true)
    }
    fn file_span(&self, include_text: bool) -> Option<Span> {
        let mut read = None;
        let mut write = None;
        input::visit_program(
            self,
            &mut |e| {
                if read.is_none()
                    && (matches!(e.kind, ExprKind::FileReadBytes { .. })
                        || include_text && matches!(e.kind, ExprKind::FileReadText { .. }))
                {
                    read = Some(e.span);
                }
            },
            &mut |s| {
                if write.is_none()
                    && (matches!(s.kind, StatementKind::FileWriteBytesNew { .. })
                        || include_text && matches!(s.kind, StatementKind::FileWriteNew { .. }))
                {
                    write = Some(s.span);
                }
            },
        );
        read.or(write)
    }
    pub(crate) fn first_input_span(&self) -> Option<Span> {
        input::first_span(self)
    }
}

impl Program {
    pub(crate) fn check_database_route(
        &self,
        route: &str,
    ) -> Result<(), crate::diagnostic::Diagnostic> {
        if let Some(span) = self.first_database_span() {
            return Err(crate::diagnostic::Diagnostic::new(
                format!("{route} does not yet support db.run"),
                span,
            ));
        }
        Ok(())
    }
    pub(crate) fn visit_database_runs(&self, mut visit: impl FnMut(&Expr)) {
        input::visit_program(
            self,
            &mut |e| {
                if matches!(e.kind, ExprKind::DatabaseRun { .. }) {
                    visit(e)
                }
            },
            &mut |_| {},
        );
    }
    pub(crate) fn first_clock_span(&self) -> Option<Span> {
        let mut first = None;
        crate::ir::visit_program(
            self,
            &mut |e| {
                if matches!(e.kind, ExprKind::MonotonicNs) {
                    first.get_or_insert(e.span);
                }
            },
            &mut |_| {},
        );
        first
    }
    pub fn first_task_span(&self) -> Option<Span> {
        let mut first = None;
        crate::ir::visit_program(
            self,
            &mut |e| {
                if matches!(e.kind, ExprKind::Task { .. }) {
                    first.get_or_insert(e.span);
                }
            },
            &mut |_| {},
        );
        first
    }
    pub fn first_ffi_span(&self) -> Option<Span> {
        if let Some(function) = self
            .function_definitions
            .iter()
            .find(|f| f.external.is_some())
        {
            return Some(function.span);
        }
        let mut first = None;
        crate::ir::visit_program(
            self,
            &mut |e| {
                if matches!(e.kind, ExprKind::FfiCall { .. }) {
                    first.get_or_insert(e.span);
                }
            },
            &mut |_| {},
        );
        first
    }

    pub fn first_tcp_call(&self) -> Option<(&'static str, Span)> {
        let mut site = None;
        crate::ir::visit_program(
            self,
            &mut |e| {
                if let crate::ir::ExprKind::Tcp { operation, .. } = &e.kind {
                    site.get_or_insert((operation.name(), e.span));
                }
            },
            &mut |_| {},
        );
        site
    }
    /// Returns the source span of the first database operation in traversal order.
    pub fn first_database_span(&self) -> Option<Span> {
        let mut first = None;
        self.visit_database_runs(|e| {
            first.get_or_insert(e.span);
        });
        first
    }

    pub fn first_process_span(&self) -> Option<Span> {
        let mut span = None;
        input::visit_program(
            self,
            &mut |e| {
                if span.is_none() && matches!(e.kind, ExprKind::ProcessRun { .. }) {
                    span = Some(e.span);
                }
            },
            &mut |_| {},
        );
        span
    }
}

pub(crate) fn element_width(types: &[TypeDefinition], ty: &Type) -> u64 {
    element_width_by(ty, |id| {
        types[id.0]
            .fields
            .iter()
            .map(|f| element_width(types, &f.ty))
            .sum()
    })
}

// Saved programs have already checked and measured the fields of each type.
// Use the same element sizes for those tables and for lowering from source.
fn element_width_by(ty: &Type, record: impl Fn(TypeId) -> u64 + Copy) -> u64 {
    match ty {
        Type::DynamicArray { .. } | Type::String => 16,
        Type::Array { element, length } => element_width_by(element, record) * *length as u64,
        Type::Named(id) => record(*id),
        _ => 8,
    }
}
