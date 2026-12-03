//! Private round-trip experiment for top-level print and checked i64 addition.
use super::{BinaryOp, Expr, ExprKind, NodeId, Program, Statement, StatementKind, Type};
use crate::{
    ir_executor,
    source::{SourceFile, SourceMap, Span},
    types::IntegerType,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io::Read, num::NonZeroU32};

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
    entry: Entry,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Entry {
    TopLevel(Vec<Node<Print>>),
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
#[serde(deny_unknown_fields)]
struct Print {
    print_i64: Node<Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Value {
    I64(i64),
    AddI64(Box<[Node<Value>; 2]>),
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
    if expr.ty != I64 {
        return Err("expected i64");
    }
    let op = match &expr.kind {
        ExprKind::Integer(n) => Value::I64(i64::try_from(*n).map_err(|_| "literal exceeds i64")?),
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } => Value::AddI64(Box::new([encode_value(left)?, encode_value(right)?])),
        _ => return Err("unsupported expression"),
    };
    node(expr.id, expr.span, op)
}

fn encode(
    program: &Program,
    source: &SourceFile,
    limit: NonZeroU32,
) -> Result<Image, &'static str> {
    if source.id().index() != 1
        || !program.function_definitions.is_empty()
        || !program.type_definitions.is_empty()
        || !program.constant_definitions.is_empty()
    {
        return Err("expected one source and top-level statements only");
    }
    let mut prints = Vec::new();
    for statement in &program.statements {
        let StatementKind::Print { value } = &statement.kind else {
            return Err("unsupported statement");
        };
        prints.push(node(
            statement.id,
            statement.span,
            Print {
                print_i64: encode_value(value)?,
            },
        )?);
    }
    Ok(Image {
        format_version: 1,
        semantics_version: 1,
        source_name: source.name().into(),
        source_text: source.text().into(),
        string_heap_limit: program.string_heap_limit,
        array_heap_limit: program.array_heap_limit,
        call_depth_limit: limit,
        entry: Entry::TopLevel(prints),
    })
}

struct Origins<'a> {
    source: &'a SourceFile,
    ids: HashSet<NodeId>,
}

impl Origins<'_> {
    fn check<T>(&mut self, node: &Node<T>) -> Result<(NodeId, Span), &'static str> {
        let id = NodeId(node.id as usize);
        if id.0 >= MAX_NODES || !self.ids.insert(id) {
            return Err("invalid or duplicate NodeId");
        }
        let range = node.start as usize..node.end as usize;
        if node.file as usize != self.source.id().index()
            || self.source.text().get(range.clone()).is_none()
        {
            return Err("invalid source reference or UTF-8 span");
        }
        Ok((
            id,
            Span::in_source(self.source.id(), range.start, range.end),
        ))
    }

    fn value(&mut self, node: Node<Value>) -> Result<Expr, &'static str> {
        let (id, span) = self.check(&node)?;
        let kind = match node.op {
            Value::I64(n) => ExprKind::Integer(n.into()),
            Value::AddI64(pair) => {
                let [left, right] = *pair;
                ExprKind::Binary {
                    op: BinaryOp::Add,
                    left: Box::new(self.value(left)?),
                    right: Box::new(self.value(right)?),
                }
            }
        };
        Ok(Expr {
            id,
            span,
            ty: I64,
            kind,
        })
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
    if (image.format_version, image.semantics_version) != (1, 1) {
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
    let mut origins = Origins {
        source: sources.get(source).unwrap(),
        ids: HashSet::new(),
    };
    let Entry::TopLevel(prints) = image.entry;
    let mut statements = Vec::new();
    for print in prints {
        let (id, span) = origins.check(&print)?;
        statements.push(Statement {
            id,
            span,
            kind: StatementKind::Print {
                value: origins.value(print.op.print_i64)?,
            },
        });
    }
    Ok((
        Program {
            string_heap_limit: image.string_heap_limit,
            array_heap_limit: image.array_heap_limit,
            constant_definitions: vec![],
            type_definitions: vec![],
            function_definitions: vec![],
            statements,
        },
        sources,
        image.call_depth_limit,
    ))
}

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

#[test]
fn saved_ir_preserves_output_stop_and_origins() {
    use std::fs::File;
    for (case, text) in [("sum", SUM), ("overflow", OVERFLOW)] {
        let (image, program) = compiled(text);
        let expected = ir_executor::run_with_call_limit(&program, image.call_depth_limit);
        let path = std::env::temp_dir().join(format!(
            "cerune-image-{case}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        serde_json::to_writer(File::create_new(&path).unwrap(), &image).unwrap();
        let restored = load(File::open(&path).unwrap());
        std::fs::remove_file(path).unwrap();
        let (restored, sources, limit) = restored.unwrap();
        assert_eq!(limit, image.call_depth_limit);
        assert_eq!(restored, program);
        let actual = ir_executor::run_with_call_limit(&restored, limit);
        assert_eq!(actual, expected);
        if case == "sum" {
            assert_eq!(actual.unwrap(), "7\n42\n");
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
        ("/format_version", json!(2)),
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
