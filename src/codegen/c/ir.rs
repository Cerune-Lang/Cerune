#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    DynamicArray { element: Box<Type> },
    Bool,
    String,
    I64,
    U64,
    Float,
    Double,
    Named(usize),
    Array { element: Box<Type>, length: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub database_element_widths: std::collections::BTreeMap<usize, u64>,
    pub process_target: Option<super::Target>,
    pub call_limit: Option<std::num::NonZeroU32>,
    pub array_heap_limit: Option<u64>,
    pub string_heap_limit: Option<u64>,
    pub uses_write: bool,
    pub uses_strings: bool,
    pub temporaries: Vec<Type>,
    pub array_types: Vec<Type>,
    pub array_assignment_types: Vec<Type>,
    pub type_definitions: Vec<TypeDefinition>,
    pub functions: Vec<Function>,
    pub explicit_main: Option<usize>,
    pub statements: Vec<Statement>,
}

impl Module {
    pub(super) fn definition(&self, id: usize) -> &TypeDefinition {
        self.type_definitions
            .iter()
            .find(|d| d.id == id)
            .expect("C IR type definition")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// 暗黙のmain呼出しと関数末尾の復帰が指す宣言位置。
    pub declaration: crate::source::Span,
    pub source_function: bool,
    pub trace_conditions: bool,
    pub temporaries: Vec<Type>,
    pub id: usize,
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: Option<Type>,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDefinition {
    pub variants: Option<Vec<String>>,
    pub id: usize,
    pub name: String,
    pub fields: Vec<FieldDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDefinition {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    FileWriteBytesNew {
        origin: Origin,
        name: Expr,
        bytes: Expr,
        max_bytes: Expr,
    },
    FileWriteNew {
        origin: Origin,
        name: Expr,
        text: Expr,
        max_bytes: Expr,
    },
    ArrayInitialize {
        array: Expr,
        value: Expr,
    },
    ArrayOpenSlot {
        value: Expr,
    },
    ArrayManage {
        value: Expr,
        retain: bool,
    },
    ArrayIndexCheck {
        origin: Origin,
        length: Expr,
        index: Expr,
    },
    ArrayRangeCheck {
        origin: Origin,
        length: Expr,
        start: Expr,
        end: Expr,
    },
    StringManage {
        value: Expr,
        retain: bool,
    },
    Flush {
        origin: Origin,
    },
    Write {
        origin: Origin,
        kind: &'static str,
        value: Expr,
    },
    Binding {
        name: String,
        ty: Type,
        value: Expr,
    },
    Assignment {
        target: AssignmentTarget,
        value: Expr,
    },
    Print {
        origin: Origin,
        format: PrintFormat,
        value: Expr,
    },
    Call {
        origin: Origin,
        evaluation: Vec<(usize, Expr)>,
        function_id: usize,
        function_name: String,
        arguments: Vec<Expr>,
    },
    Return {
        origin: Origin,
        value: Option<Expr>,
    },
    If {
        if_condition: Option<Origin>,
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
    pub name: String,
    pub projections: Vec<ArrayProjection>,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayProjection {
    pub origin: Origin,
    pub index: Expr,
    pub element: Type,
    pub length: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintFormat {
    U64,
    Bool,
    String,
    I64,
    F32,
    F64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub origin: Origin,
    pub ty: Type,
    pub kind: ExprKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub node_id: crate::ir::NodeId,
    pub span: crate::source::Span,
}

impl From<&crate::ir::Expr> for Origin {
    fn from(expr: &crate::ir::Expr) -> Self {
        Self {
            node_id: expr.id,
            span: expr.span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    DatabaseRun {
        request: Box<Expr>,
    },
    Tcp {
        operation: crate::runtime::net::Operation,
        arguments: Vec<Expr>,
    },
    ProcessRun {
        request: Box<Expr>,
    },
    FileReadBytes {
        name: Box<Expr>,
        max_bytes: Box<Expr>,
    },
    FileReadText {
        name: Box<Expr>,
        max_bytes: Box<Expr>,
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
    ArrayCapacity {
        value: Box<Expr>,
    },
    ArrayReleaseOwner {
        value: Box<Expr>,
    },
    MonotonicNs,
    ArgumentCount,
    ArgumentGet {
        index: Box<Expr>,
    },
    ReadLine {
        max_bytes: Box<Expr>,
    },
    StringConcat {
        left: Box<Expr>,
        right: Box<Expr>,
    },
    StringFromUtf8Bytes {
        bytes: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
    },
    ArrayLength {
        value: Box<Expr>,
        length: Option<usize>,
    },
    StringByteAt {
        value: Box<Expr>,
        index: Box<Expr>,
    },
    StringByteLength {
        value: Box<Expr>,
    },
    /// 複数の作用や失敗を、ソース順に一度ずつ評価します。
    Sequence {
        bindings: Vec<(usize, Expr)>,
        value: Box<Expr>,
    },
    Temporary(usize),
    String(String),
    ConvertNumeric {
        conversion: crate::codegen::NumericConversion,
        value: Box<Expr>,
    },
    IntegerBinary {
        scratch: usize,
        op: crate::codegen::IntegerBinaryOp,
        ty: crate::types::IntegerType,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Logical {
        op: LogicalOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    CheckIntegerRange {
        value: Box<Expr>,
        ty: crate::types::IntegerType,
        code: crate::runtime::FailureCode,
    },
    Boolean(bool),
    Integer(i128),
    Float {
        text: String,
        suffix_f32: bool,
    },
    BorrowFixed {
        name: String,
        length: usize,
    },
    Variable(String),
    Construct {
        type_id: usize,
        fields: Vec<FieldValue>,
        base: Option<Box<Expr>>,
        copy_temp: Option<usize>,
    },
    FieldAccess {
        field_name: String,
        base: Box<Expr>,
    },
    Array(Vec<Expr>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        result_temp: Option<usize>,
        function_id: usize,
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
    pub name: String,
    pub value: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    CheckedI64Negate,
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    CheckedI64Add,
    CheckedI64Subtract,
    CheckedI64Multiply,
    CheckedI64Divide,
    Add,
    Subtract,
    Multiply,
    Divide,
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
