//! Private round-trip experiment for scalar IR programs.
mod branches;
mod functions;
use super::{
    AssignmentTarget, BinaryOp, BindingId, Expr, ExprKind, NodeId, Program, Statement,
    StatementKind, Type,
};
use crate::{
    ir_executor,
    source::{SourceFile, SourceMap, Span},
    types::IntegerType,
};
use functions::{Call, SavedFunction, Signature, checked_span};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    num::NonZeroU32,
};

const MAX_BYTES: usize = 16 * 1024;
const MAX_NODES: usize = 64;
const I64: Type = Type::Integer(IntegerType::I64);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    format_version: u16,
    semantics_version: u16,
    source_name: String,
    source_text: String,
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
#[serde(deny_unknown_fields)]
struct Node<T> {
    id: u32,
    file: u32,
    start: u32,
    end: u32,
    op: T,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    If {
        condition: Node<Value>,
        then_body: Vec<Node<Operation>>,
        else_body: Vec<Node<Operation>>,
    },
    Return(Node<Value>),
    Assign {
        target: Binding,
        value: Node<Value>,
    },
    PrintI64(Node<Value>),
    PrintBool(Node<Value>),
    Bind {
        declaration: Binding,
        mutable: bool,
        value: Node<Value>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Scalar {
    I64,
    Bool,
}

impl Scalar {
    fn from_ir(ty: &Type) -> Result<Self, &'static str> {
        match ty {
            &I64 => Ok(Self::I64),
            Type::Bool => Ok(Self::Bool),
            _ => Err("unsupported scalar type"),
        }
    }

    fn ir(self) -> Type {
        match self {
            Self::I64 => I64,
            Self::Bool => Type::Bool,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    id: u32,
    name: String,
    ty: Scalar,
}

impl Binding {
    fn encode(id: BindingId, name: &str, ty: &Type) -> Result<Self, &'static str> {
        Ok(Self {
            id: u32::try_from(id.0).map_err(|_| "binding id exceeds u32")?,
            name: name.into(),
            ty: Scalar::from_ir(ty)?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Value {
    Call(Call),
    I64(i64),
    AddI64(Box<[Node<Value>; 2]>),
    Bool(bool),
    Read(Binding),
}

fn node<T>(id: NodeId, span: Span, op: T) -> Result<Node<T>, &'static str> {
    let field = |n: usize| u32::try_from(n).map_err(|_| "origin exceeds u32");
    Ok(Node {
        id: field(id.0)?,
        file: field(span.source_id().index())?,
        start: field(span.start())?,
        end: field(span.end())?,
        op,
    })
}

fn encode_value(expr: &Expr) -> Result<Node<Value>, &'static str> {
    let op = match &expr.kind {
        ExprKind::Call {
            function_id,
            function_name,
            arguments,
        } => Value::Call(Call {
            id: u32::try_from(function_id.0).map_err(|_| "function id exceeds u32")?,
            name: function_name.clone(),
            result: Scalar::from_ir(&expr.ty)?,
            arguments: arguments
                .iter()
                .map(encode_value)
                .collect::<Result<_, _>>()?,
        }),
        ExprKind::Variable { id, name } => Value::Read(Binding::encode(*id, name, &expr.ty)?),
        ExprKind::Boolean(b) if expr.ty == Type::Bool => Value::Bool(*b),
        ExprKind::Integer(n) if expr.ty == I64 => {
            Value::I64(i64::try_from(*n).map_err(|_| "literal exceeds i64")?)
        }
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } if expr.ty == I64 => Value::AddI64(Box::new([encode_value(left)?, encode_value(right)?])),
        _ => return Err("unsupported expression"),
    };
    node(expr.id, expr.span, op)
}

fn encode_body(body: &[Statement]) -> Result<Vec<Node<Operation>>, &'static str> {
    let mut statements = Vec::new();
    for statement in body {
        let op = match &statement.kind {
            StatementKind::If {
                condition,
                then_body,
                else_body,
            } => Operation::If {
                condition: encode_value(condition)?,
                then_body: encode_body(then_body)?,
                else_body: encode_body(else_body)?,
            },
            StatementKind::Return { value: Some(value) } => Operation::Return(encode_value(value)?),
            StatementKind::Print { value } => match Scalar::from_ir(&value.ty)? {
                Scalar::I64 => Operation::PrintI64(encode_value(value)?),
                Scalar::Bool => Operation::PrintBool(encode_value(value)?),
            },
            StatementKind::Binding {
                borrowed: false,
                id,
                mutable,
                name,
                ty,
                value,
            } => Operation::Bind {
                declaration: Binding::encode(*id, name, ty)?,
                mutable: *mutable,
                value: encode_value(value)?,
            },
            StatementKind::Assignment { target, value }
                if target.projections.is_empty() && target.root_ty == target.ty =>
            {
                Operation::Assign {
                    target: Binding::encode(target.id, &target.name, &target.ty)?,
                    value: encode_value(value)?,
                }
            }
            _ => return Err("unsupported statement"),
        };
        statements.push(node(statement.id, statement.span, op)?);
    }
    Ok(statements)
}

fn encode(
    program: &Program,
    source: &SourceFile,
    limit: NonZeroU32,
) -> Result<Image, &'static str> {
    if source.id().index() != 1
        || !program.type_definitions.is_empty()
        || !program.constant_definitions.is_empty()
    {
        return Err("expected a single source with scalar types and no constant definitions");
    }
    Ok(Image {
        format_version: 5,
        semantics_version: 1,
        source_name: source.name().into(),
        source_text: source.text().into(),
        string_heap_limit: program.string_heap_limit,
        array_heap_limit: program.array_heap_limit,
        call_depth_limit: limit,
        functions: program
            .function_definitions
            .iter()
            .map(SavedFunction::encode)
            .collect::<Result<_, _>>()?,
        entry: Entry::TopLevel(encode_body(&program.statements)?),
    })
}

struct Decoder<'a> {
    format_version: u16,
    source: &'a SourceFile,
    ids: HashSet<NodeId>,
    signatures: &'a [Signature],
    binding_ids: HashSet<BindingId>,
    bindings: HashMap<BindingId, (Binding, bool)>,
}

impl Decoder<'_> {
    fn check<T>(&mut self, node: &Node<T>) -> Result<(NodeId, Span), &'static str> {
        let id = NodeId(node.id as usize);
        if id.0 >= MAX_NODES || !self.ids.insert(id) {
            return Err("invalid or duplicate NodeId");
        }
        Ok((
            id,
            checked_span(self.source, node.file, node.start, node.end)?,
        ))
    }

    fn register(&mut self, binding: Binding, mutable: bool) -> Result<BindingId, &'static str> {
        let id = BindingId(binding.id as usize);
        if id.0 >= MAX_NODES {
            return Err("binding id exceeds experiment limit");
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

    fn typed_value(&mut self, node: Node<Value>, expected: Scalar) -> Result<Expr, &'static str> {
        let expr = self.value(node)?;
        if expr.ty != expected.ir() {
            return Err("expression type mismatch");
        }
        Ok(expr)
    }

    fn value(&mut self, node: Node<Value>) -> Result<Expr, &'static str> {
        let (id, span) = self.check(&node)?;
        let (ty, kind) = match node.op {
            Value::Call(call) => self.call(call)?,
            Value::I64(n) => (I64, ExprKind::Integer(n.into())),
            Value::Bool(b) => (Type::Bool, ExprKind::Boolean(b)),
            Value::Read(reference) => {
                let (binding, _) = self.resolve(&reference)?;
                (
                    reference.ty.ir(),
                    ExprKind::Variable {
                        id: binding,
                        name: reference.name,
                    },
                )
            }
            Value::AddI64(pair) => {
                let [left, right] = *pair;
                (
                    I64,
                    ExprKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(self.typed_value(left, Scalar::I64)?),
                        right: Box::new(self.typed_value(right, Scalar::I64)?),
                    },
                )
            }
        };
        Ok(Expr { id, span, ty, kind })
    }

    fn statement(
        &mut self,
        node: Node<Operation>,
        result: Option<Scalar>,
    ) -> Result<Statement, &'static str> {
        let (id, span) = self.check(&node)?;
        if self.format_version == 1 && !matches!(node.op, Operation::PrintI64(_)) {
            return Err("unsupported version 1 statement");
        }
        let kind = match node.op {
            Operation::If {
                condition,
                then_body,
                else_body,
            } => {
                if self.format_version < 5 {
                    return Err("if requires format 5");
                }
                StatementKind::If {
                    condition: self.typed_value(condition, Scalar::Bool)?,
                    then_body: self.branch(then_body, result)?,
                    else_body: self.branch(else_body, result)?,
                }
            }
            Operation::Return(expr) => StatementKind::Return {
                value: Some(self.typed_value(expr, result.ok_or("return outside function")?)?),
            },
            Operation::PrintI64(value) => StatementKind::Print {
                value: self.typed_value(value, Scalar::I64)?,
            },
            Operation::PrintBool(value) => StatementKind::Print {
                value: self.typed_value(value, Scalar::Bool)?,
            },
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
            Operation::Bind {
                declaration,
                mutable,
                value,
            } => {
                let value = self.typed_value(value, declaration.ty)?;
                let name = declaration.name.clone();
                let ty = declaration.ty.ir();
                StatementKind::Binding {
                    borrowed: false,
                    id: self.register(declaration, mutable)?,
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

fn load(reader: impl Read) -> Result<(Program, SourceMap, NonZeroU32), &'static str> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "read failed")?;
    if bytes.len() > MAX_BYTES {
        return Err("image too large");
    }
    let image: Image = serde_json::from_slice(&bytes).map_err(|_| "invalid image")?;
    if !matches!(image.format_version, 1..=5) || image.semantics_version != 1 {
        return Err("unsupported version");
    }
    if image.string_heap_limit > super::DEFAULT_STRING_HEAP_LIMIT
        || image.array_heap_limit > super::DEFAULT_ARRAY_HEAP_LIMIT
        || image.call_depth_limit.get() > 128
    {
        return Err("unsupported resource limits");
    }
    let mut sources = SourceMap::new();
    let source = sources.add(image.source_name, image.source_text);
    if image.format_version < 4 && !image.functions.is_empty() {
        return Err("functions require format 4");
    }
    let (signatures, bodies): (Vec<_>, Vec<_>) = image
        .functions
        .into_iter()
        .map(|f| (f.signature, (f.span, f.body)))
        .unzip();
    functions::check_signatures(&signatures)?;
    let mut decoder = Decoder {
        signatures: &signatures,
        binding_ids: HashSet::new(),
        format_version: image.format_version,
        source: sources.get(source).unwrap(),
        ids: HashSet::new(),
        bindings: HashMap::new(),
    };
    let function_definitions = signatures
        .iter()
        .zip(bodies)
        .map(|(signature, (span, body))| decoder.function(signature, span, body))
        .collect::<Result<_, _>>()?;
    let Entry::TopLevel(body) = image.entry;
    let statements = body
        .into_iter()
        .map(|node| decoder.statement(node, None))
        .collect::<Result<_, _>>()?;
    Ok((
        Program {
            string_heap_limit: image.string_heap_limit,
            array_heap_limit: image.array_heap_limit,
            constant_definitions: vec![],
            type_definitions: vec![],
            function_definitions,
            statements,
        },
        sources,
        image.call_depth_limit,
    ))
}

const NEXT: &str = "fn next(value: i64) -> i64 { return value + 1; }\nprint(next(41));";
const REASSIGN: &str = "mut value: i64 = 40;\nvalue = value + 2;\nprint(value);\n";
const BINDING_SUM: &str = "value: i64 = 40;\nprint(value + 2);\n";
const SUM: &str = "print(7);\nprint(40 + 2);\n";
const OVERFLOW: &str = "// 加算\r\nprint(7);\r\nprint(9223372036854775807 + 1);\r\nprint(9);\r\n";

fn compiled(text: &str) -> (Image, Program) {
    let mut map = SourceMap::new();
    let id = map.add("sum.ceru", text);
    let file = map.get(id).unwrap();
    let mut program = crate::compile_source_to_ir(file).unwrap();
    program.string_heap_limit = 31;
    program.array_heap_limit = 47;
    let image = encode(&program, file, NonZeroU32::new(3).unwrap()).unwrap();
    (image, program)
}

fn reload_file(case: &str, image: &Image) -> (Program, SourceMap, NonZeroU32) {
    use std::fs::File;
    let path = std::env::temp_dir().join(format!(
        "cerune-image-{case}-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    serde_json::to_writer(File::create_new(&path).unwrap(), image).unwrap();
    let restored = load(File::open(&path).unwrap());
    std::fs::remove_file(path).unwrap();
    restored.unwrap()
}

#[test]
fn saved_ir_preserves_output_stop_and_origins() {
    for (case, text, stdout) in [
        ("sum", SUM, Some("7\n42\n")),
        ("call", NEXT, Some("42\n")),
        (
            "argument-order",
            "fn first(a: i64, b: i64) -> i64 { return a; }\nfn mark(n: i64) -> i64 { print(n); return n; }\nprint(first(mark(1), mark(2)));",
            Some("1\n2\n1\n"),
        ),
        (
            "forward",
            "fn choose(x: bool) -> bool { return later(x); }\nfn later(x: bool) -> bool { return x; }\nprint(choose(true));",
            Some("true\n"),
        ),
        ("binding", BINDING_SUM, Some("42\n")),
        ("reassign", REASSIGN, Some("42\n")),
        (
            "copy_before_assignment",
            "mut flag: bool = false; saved: bool = flag; flag = true; print(saved); print(flag); flag = saved; print(flag);",
            Some("false\ntrue\nfalse\n"),
        ),
        (
            "references",
            "on: bool = true; mut a: i64 = 40; b: i64 = a; print(on); print(b + 2);",
            Some("true\n42\n"),
        ),
        ("overflow", OVERFLOW, None),
    ] {
        let (image, program) = compiled(text);
        let expected = ir_executor::run_with_call_limit(&program, image.call_depth_limit);
        let (restored, sources, limit) = reload_file(case, &image);
        assert_eq!(limit, image.call_depth_limit);
        assert_eq!(restored, program);
        let actual = ir_executor::run_with_call_limit(&restored, limit);
        assert_eq!(actual, expected);
        if let Some(stdout) = stdout {
            assert_eq!(actual.unwrap(), stdout);
        } else {
            let error = actual.unwrap_err();
            assert_eq!(error.output(), "7\n");
            let failure = error.runtime_failure().unwrap();
            assert_eq!(failure.code.name(), "integer-overflow");
            let (file, pos) = sources.resolve(failure.span).unwrap();
            assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 3, 7));
            assert_eq!(sources.slice(failure.span), Some("9223372036854775807 + 1"));
        }
    }
}

#[test]
fn execution_uses_saved_operations_even_when_the_source_text_changes() {
    let (mut image, _) = compiled(SUM);
    image.source_text = image.source_text.replace("40 + 2", "10 + 1");
    let bytes = serde_json::to_vec(&image).unwrap();
    let (program, _, limit) = load(bytes.as_slice()).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(&program, limit).unwrap(),
        "7\n42\n"
    );
}

#[test]
fn malformed_images_are_rejected_before_execution() {
    use serde_json::json;
    let (image, _) = compiled(OVERFLOW);
    let original = serde_json::to_value(&image).unwrap();
    for (field, invalid) in [
        ("/format_version", json!(6)),
        ("/semantics_version", json!(2)),
        ("/entry", json!({"function": 0})),
        ("/call_depth_limit", json!(0)),
        ("/call_depth_limit", json!(129)),
        ("/array_heap_limit", json!(u64::MAX)),
        ("/string_heap_limit", json!(u64::MAX)),
        ("/entry/top_level/0/id", json!(64)),
        (
            "/entry/top_level/1/id",
            original.pointer("/entry/top_level/0/id").unwrap().clone(),
        ),
        ("/entry/top_level/0/file", json!(2)),
        ("/entry/top_level/0/start", json!(4)),
        ("/entry/top_level/0/end", json!(0)),
        ("/entry/top_level/0/end", json!(4096)),
        ("/entry/top_level/0/op/print_i64/op", json!({"i64": "7"})),
    ] {
        let mut invalid_image = original.clone();
        *invalid_image.pointer_mut(field).unwrap() = invalid;
        assert!(
            load(&serde_json::to_vec(&invalid_image).unwrap()[..]).is_err(),
            "{field}"
        );
    }
    assert_eq!(
        load(&vec![b' '; MAX_BYTES + 1][..]).unwrap_err(),
        "image too large"
    );
}

#[test]
fn binding_references_must_match_a_preceding_declaration() {
    use serde_json::json;
    let (image, _) = compiled("flag: bool = true; value: i64 = 40; print(value + 2);");
    let original = serde_json::to_value(image).unwrap();
    let flag = original
        .pointer("/entry/top_level/0/op/bind/declaration")
        .unwrap();
    let value = original
        .pointer("/entry/top_level/1/op/bind/declaration")
        .unwrap();
    for (field, replacement, expected) in [
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/id",
            json!(63),
            "unknown binding id",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/id",
            flag["id"].clone(),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/ty",
            json!("bool"),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read/name",
            json!("other"),
            "binding reference name mismatch",
        ),
        (
            "/entry/top_level/2/op/print_i64/op/add_i64/0/op/read",
            flag.clone(),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/1/op/bind/value/op",
            json!({"read": value}),
            "unknown binding id",
        ),
        (
            "/entry/top_level/0/op/bind/value/op",
            json!({"read": value}),
            "unknown binding id",
        ),
        (
            "/entry/top_level/1/op/bind/value/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/1/op/bind/declaration/id",
            flag["id"].clone(),
            "duplicate binding id",
        ),
        (
            "/entry/top_level/1/op/bind/declaration/id",
            json!(64),
            "binding id exceeds experiment limit",
        ),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = replacement;
        let bytes = serde_json::to_vec(&damaged).unwrap();
        assert_eq!(load(bytes.as_slice()).unwrap_err(), expected, "{field}");
    }
}

#[test]
fn version_one_accepts_its_original_print_programs() {
    // Keep these bytes independent of the current writer.
    let legacy = br#"{
        "format_version":1,"semantics_version":1,"source_name":"sum.ceru","source_text":"print(4 + 2);",
        "string_heap_limit":31,"array_heap_limit":47,"call_depth_limit":3,
        "entry":{"top_level":[{"id":0,"file":1,"start":0,"end":13,"op":{"print_i64":
            {"id":1,"file":1,"start":6,"end":11,"op":{"add_i64":[
                {"id":2,"file":1,"start":6,"end":7,"op":{"i64":4}},
                {"id":3,"file":1,"start":10,"end":11,"op":{"i64":2}}
            ]}}
        }}]}
    }"#;
    let (program, _, limit) = load(&legacy[..]).unwrap();
    assert_eq!(program, compiled("print(4 + 2);").1);
    assert_eq!(
        ir_executor::run_with_call_limit(&program, limit).unwrap(),
        "6\n"
    );
    let (mut image, _) = compiled(BINDING_SUM);
    image.format_version = 1;
    let bytes = serde_json::to_vec(&image).unwrap();
    assert_eq!(
        load(bytes.as_slice()).unwrap_err(),
        "unsupported version 1 statement"
    );
}

#[test]
fn validate_assignment_against_the_declaration_and_format_version() {
    use serde_json::json;
    let (image, _) = compiled(REASSIGN);
    let original = serde_json::to_value(image).unwrap();
    for (field, replacement, reason) in [
        (
            "/entry/top_level/0/op/bind/mutable",
            json!(false),
            "assignment to immutable binding",
        ),
        (
            "/entry/top_level/1/op/assign/target/id",
            json!(63),
            "unknown binding id",
        ),
        (
            "/entry/top_level/1/op/assign/target/name",
            json!("other"),
            "binding reference name mismatch",
        ),
        (
            "/entry/top_level/1/op/assign/target/ty",
            json!("bool"),
            "binding reference type mismatch",
        ),
        (
            "/entry/top_level/1/op/assign/value/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        ("/format_version", json!(2), "assignment requires format 3"),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = replacement;
        let bytes = serde_json::to_vec(&damaged).unwrap();
        assert_eq!(load(bytes.as_slice()).unwrap_err(), reason, "{field}");
    }
    let (mut older, expected) = compiled(BINDING_SUM);
    older.format_version = 2;
    let bytes = serde_json::to_vec(&older).unwrap();
    assert_eq!(load(bytes.as_slice()).unwrap().0, expected);
}

#[test]
fn failing_assignment_stops_at_the_rhs_and_keeps_prior_output() {
    let (image, original) =
        compiled("mut n: i64 = 9223372036854775807;\nprint(n);\nn = n + 1;\nprint(0);");
    let bytes = serde_json::to_vec(&image).unwrap();
    let (restored, sources, limit) = load(bytes.as_slice()).unwrap();
    let stop = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert_eq!(
        stop,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
    assert_eq!(stop.output(), "9223372036854775807\n");
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "integer-overflow");
    let (file, pos) = sources.resolve(failure.span).unwrap();
    assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 3, 5));
    assert_eq!(sources.slice(failure.span), Some("n + 1"));
}
