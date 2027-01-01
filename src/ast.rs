use crate::{
    source::{ConversionSyntax, Span},
    types::IntegerType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Bool,
    String,
    Integer(IntegerType),
    F32,
    F64,
}

impl Type {
    /// 組み込み型の名前を解決します。関数やユーザー定義型で上書きできません。
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "bool" => Some(Self::Bool),
            "string" => Some(Self::String),
            "f32" => Some(Self::F32),
            "f64" => Some(Self::F64),
            name => IntegerType::from_name(name).map(Self::Integer),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeSpec {
    Explicit(TypeRef),
    Infer,
}

/// ソースに書かれた、まだ意味解析で解決していない型です。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeRef {
    pub kind: TypeRefKind,
    pub span: Span,
}

impl TypeRef {
    pub fn is_named(&self, expected: &str) -> bool {
        matches!(&self.kind, TypeRefKind::Named(name) if name == expected)
    }
}

/// 関数型の各引数について、借用の指定と型の位置を記録します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionTypeParameter {
    pub borrow: Option<Span>,
    pub type_ref: TypeRef,
}

/// ソースに書かれた型の形を、入れ子を失わずに保持します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeRefKind {
    Function {
        parameters: Vec<FunctionTypeParameter>,
        result: Box<ReturnTypeRef>,
    },
    Named(String),
    Applied(Box<AppliedType>),
    DynamicArray {
        element: Box<TypeRef>,
    },
    ArrayConstant {
        element: Box<TypeRef>,
        constant: Box<ArrayLengthRef>,
    },
    Array {
        element: Box<TypeRef>,
        length: usize,
    },
}

/// The parser uses the same internal name for tuple types and values.
pub(crate) const TUPLE: &str = "$tuple";

pub(crate) fn is_tuple_type(name: &str) -> bool {
    name.strip_prefix("$tuple_")
        .and_then(|id| id.parse::<usize>().ok())
        .is_some()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedType {
    pub name: String,
    pub arguments: Vec<TypeRef>,
    /// Parentheses of a written tuple type. The outer `TypeRef` can point
    /// to an alias use in a different file.
    pub tuple_span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayLengthRef {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub items: Vec<Item>,
}

impl Program {
    pub fn statement(&self, index: usize) -> &Stmt {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::TypeAlias(_)
                | Item::TypeDefinition(_)
                | Item::FunctionDefinition(_)
                | Item::ConstantDefinition(_) => None,
                Item::Statement(statement) => Some(statement),
            })
            .nth(index)
            .expect("statement index must exist")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    ConstantDefinition(ConstantDefinition),
    TypeDefinition(TypeDefinition),
    TypeAlias(TypeAlias),
    FunctionDefinition(FunctionDefinition),
    Statement(Stmt),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantDefinition {
    pub name: String,
    pub name_span: Span,
    pub type_ref: TypeRef,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDefinition {
    /// True for functions declared with `const fn`.
    pub is_const: bool,
    /// Original host registration name, before module qualification.
    pub external: Option<String>,
    pub generic_parameters: Vec<GenericParameter>,
    pub name: String,
    pub name_span: Span,
    pub parameters: Vec<Parameter>,
    pub return_type: ReturnTypeRef,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericParameter {
    /// A type constraint and its location in the declaration.
    pub constraint: Option<(TypeConstraint, Span)>,
    pub name: String,
    pub span: Span,
    /// trueは正のi64配列長、falseは型パラメーターです。
    pub length: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeConstraint {
    Integer,
    Float,
    Number,
    Record,
}

impl TypeConstraint {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Integer => "Integer",
            Self::Float => "Float",
            Self::Number => "Number",
            Self::Record => "Record",
        }
    }

    pub fn accepts(self, ty: Type) -> bool {
        match ty {
            Type::Integer(_) => matches!(self, Self::Integer | Self::Number),
            Type::F32 | Type::F64 => matches!(self, Self::Float | Self::Number),
            Type::Bool | Type::String => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenericArgument {
    /// 名前の意味は対応する仮引数（型または長さ）で決まります。
    Type(TypeRef),
    Length {
        value: usize,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericOrigin {
    /// Declaration order matches arguments and each use's argument_spans.
    pub parameters: Vec<GenericParameter>,
    pub template: String,
    pub definition: Span,
    pub arguments: Vec<String>,
    /// Source sites that select this instance, including calls and function values.
    pub calls: Vec<GenericUse>,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GenericUse {
    /// True when the spans point to value arguments used to infer types and lengths.
    pub inferred: bool,
    /// True for a function value such as `fn key::<Row>`. Its body runs at `invoke`.
    pub function_value: bool,
    pub span: Span,
    pub argument_spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericCall {
    pub name: String,
    pub name_span: Span,
    pub generic_arguments: Vec<GenericArgument>,
    pub arguments: Vec<Expr>,
}

/// Names of source-level operations that occupy the function namespace.
/// Module resolution and the single-file checker must agree on this list.
pub(crate) fn is_builtin_function(name: &str) -> bool {
    is_array_constructor(name)
        || is_array_copy(name)
        || matches!(
            name,
            "byte_len"
                | "concat"
                | "array_capacity"
                | "array_len"
                | "array_try_push"
                | "array_reserve"
        )
}

/// These operations produce a new dynamic array with the first argument's element type.
pub(crate) fn is_array_copy(name: &str) -> bool {
    matches!(name, "array_copy" | "array_copy_range" | "array_append")
}

pub(crate) fn is_array_constructor(name: &str) -> bool {
    matches!(name, "array_empty" | "array_repeat")
}

impl GenericCall {
    pub(crate) fn is_array_constructor(&self) -> bool {
        is_array_constructor(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// The `borrow` marker on a read-only slice or named record parameter.
    pub borrow: Option<Span>,
    pub name: String,
    pub name_span: Span,
    pub type_ref: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnTypeRef {
    Void(Span),
    Value(TypeRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeAlias {
    pub name: String,
    pub name_span: Span,
    pub generic_parameters: Vec<GenericParameter>,
    pub target: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDefinition {
    pub generic_parameters: Vec<GenericParameter>,
    /// enumの選択肢です。通常の構造体ではNoneです。
    pub variants: Option<Vec<VariantDefinition>>,
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldDefinition>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantDefinition {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldDefinition>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    pub guard: Option<Expr>,
    pub result: Option<Box<Expr>>,
    pub variant: String,
    pub variant_span: Span,
    pub type_arguments: Vec<TypeRef>,
    pub fields: Vec<PatternField>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternField {
    pub name: String,
    pub name_span: Span,
    pub binding: TuplePatternItem,
}

impl MatchArm {
    pub(crate) fn bindings(&self) -> Vec<(&str, Span)> {
        let mut names = Vec::new();
        for field in &self.fields {
            field.binding.collect_names(&mut names);
        }
        names
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDefinition {
    pub name: String,
    pub name_span: Span,
    pub type_ref: TypeRef,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IterationMode {
    Snapshot,
    Borrow,
    BorrowRange(Box<[Expr; 2]>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuplePattern {
    pub span: Span,
    pub items: Vec<TuplePatternItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuplePatternItem {
    Name(String, Span),
    Tuple(TuplePattern),
}

impl TuplePattern {
    pub(crate) fn bindings(&self) -> Vec<(&str, Span)> {
        let mut names = Vec::new();
        for item in &self.items {
            item.collect_names(&mut names);
        }
        names
    }
}

impl TuplePatternItem {
    pub fn span(&self) -> Span {
        match self {
            Self::Name(_, span) => *span,
            Self::Tuple(pattern) => pattern.span,
        }
    }

    fn collect_names<'a>(&'a self, names: &mut Vec<(&'a str, Span)>) {
        match self {
            Self::Name(name, span) if name != "_" => names.push((name, *span)),
            Self::Name(..) => {}
            Self::Tuple(pattern) => {
                for item in &pattern.items {
                    item.collect_names(names);
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind {
    TupleBinding {
        mutable: bool,
        pattern: Box<TuplePattern>,
        /// The optional question mark returns the failure before unpacking.
        operator: Option<Span>,
        type_spec: TypeSpec,
        value: Expr,
    },
    /// A variant pattern binds its fields for the remaining statements in arm.body.
    /// The optional prefix is recorded in SourceSyntax.
    BindingElse {
        value: Expr,
        arm: Box<MatchArm>,
        otherwise: Vec<Stmt>,
        else_span: Span,
    },

    /// A typed declaration whose initializer ends in a question mark.
    Propagate {
        mutable: bool,
        name: String,
        ty: TypeRef,
        value: Expr,
        operator: Span,
    },
    ForEach {
        index: Option<IterationBinding>,
        element: IterationBinding,
        mode: IterationMode,
        value: Box<Expr>,
        body: Vec<Stmt>,
        header_span: Span,
    },
    Match {
        value: Expr,
        arms: Vec<MatchArm>,
    },
    /// 共通フロントエンドが作る、束縛の範囲を保つブロックです。
    Block(Vec<Stmt>),
    Binding {
        mutable: bool,
        name: String,
        type_spec: TypeSpec,
        value: Expr,
    },
    Assignment {
        target: AssignmentTarget,
        value: Expr,
    },
    Flush,
    Print {
        value: Expr,
    },
    Call {
        value: Expr,
    },
    /// Evaluate the arguments now and call the function on block exit.
    Defer {
        value: Expr,
    },
    Return {
        value: Option<Expr>,
    },
    If {
        condition: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    For {
        initializer: Box<Stmt>,
        condition: Expr,
        update: Box<Stmt>,
        body: Vec<Stmt>,
    },
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IterationBinding {
    pub mutable: bool,
    pub name: String,
    pub type_spec: TypeSpec,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentTarget {
    pub name: String,
    pub name_span: Span,
    pub projections: Vec<AssignmentProjection>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentProjection {
    Index { index: Expr, span: Span },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    pub(crate) fn tuple_element(&self, i: usize, span: Span) -> Expr {
        // All projections that extract a leaf originate at that leaf's name.
        let mut path = self.clone();
        let mut part_expr = &mut path;
        loop {
            part_expr.span = span;
            let ExprKind::FieldAccess {
                base,
                field_name_span,
                ..
            } = &mut part_expr.kind
            else {
                break;
            };
            *field_name_span = span;
            part_expr = base;
        }
        Expr {
            span,
            kind: ExprKind::FieldAccess {
                base: Box::new(path),
                field_name: format!("_{i}"),
                field_name_span: span,
            },
        }
    }

    /// The binding kept live while reading a path such as `rows[i].values`.
    pub(crate) fn borrow_root(&self) -> &Self {
        let mut root = self;
        while let ExprKind::FieldAccess { base, .. } | ExprKind::Index { base, .. } = &root.kind {
            root = base;
        }
        root
    }
}

/// 型が決まる前の10進整数リテラルを保持します。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegerLiteral {
    digits: String,
    explicit_type: Option<IntegerType>,
}

impl IntegerLiteral {
    /// 符号を含まない10進数字から整数リテラルを作ります。
    pub fn decimal(digits: impl Into<String>) -> Self {
        Self {
            digits: digits.into(),
            explicit_type: None,
        }
    }

    pub fn with_type(digits: impl Into<String>, ty: IntegerType) -> Self {
        Self {
            digits: digits.into(),
            explicit_type: Some(ty),
        }
    }

    pub const fn explicit_type(&self) -> Option<IntegerType> {
        self.explicit_type
    }

    /// 符号や型接尾辞を含まない10進数字を返します。
    pub fn digits(&self) -> &str {
        &self.digits
    }
}

/// Source of a `borrow` argument. A range selects an array slice.
/// For a whole value the parameter type determines whether this is
/// an array view or a read-only record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorrowedSlice {
    pub source: Expr,
    pub bounds: Option<Box<[Expr; 2]>>,
}

impl BorrowedSlice {
    pub(crate) fn operands_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        std::iter::once(&mut self.source)
            .chain(self.bounds.iter_mut().flat_map(|bounds| bounds.iter_mut()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    FunctionRef {
        name: String,
        name_span: Span,
        /// The explicit arguments in `fn name::<T, N>`, empty for closures and ordinary names.
        generic_arguments: Vec<GenericArgument>,
        /// Leading parameters bound by value when constructing the closure.
        captured: usize,
    },
    BorrowSlice(Box<BorrowedSlice>),
    Match {
        value: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    /// matchのコピー束縛と分岐を表す、共通フロントエンド内の式です。
    Let {
        name: String,
        type_ref: TypeRef,
        value: Box<Expr>,
        body: Box<Expr>,
    },
    Conditional {
        syntax: crate::source::SelectionSyntax,
        condition: Box<Expr>,
        then_value: Box<Expr>,
        else_value: Box<Expr>,
    },
    GenericCall(Box<GenericCall>),
    Logical {
        op: LogicalOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Convert {
        mode: crate::types::ConversionMode,
        target: TypeRef,
        value: Box<Expr>,
        syntax: ConversionSyntax,
    },
    Boolean(bool),
    String(String),
    Integer(IntegerLiteral),
    Float {
        text: String,
        explicit_type: Option<Type>,
    },
    Variable(String),
    Construct {
        type_name: String,
        type_name_span: Span,
        type_arguments: Vec<TypeRef>,
        /// 更新式の先頭で一度だけ評価する、同じ型の元の値です。
        base: Option<Box<Expr>>,
        fields: Vec<FieldValue>,
    },
    FieldAccess {
        base: Box<Expr>,
        field_name: String,
        field_name_span: Span,
    },
    Array(Vec<Expr>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        name: String,
        name_span: Span,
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
    /// タグ・非選択領域など、共通フロントエンドが合成した値です。
    pub generated: bool,
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
    pub span: Span,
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
