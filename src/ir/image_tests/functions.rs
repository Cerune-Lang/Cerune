use super::*;
use crate::ir::{FunctionDefinition, FunctionId, Parameter, ReturnType};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Call {
    pub id: u32,
    pub name: String,
    pub arguments: Vec<Node<Value>>,
    pub result: Scalar,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedFunction {
    pub signature: Signature,
    pub span: SourceRange,
    pub body: Vec<Node<Operation>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Signature {
    id: u32,
    name: String,
    parameters: Vec<SavedParameter>,
    result: Scalar,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedParameter {
    binding: Binding,
    span: SourceRange,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceRange {
    file: u32,
    start: u32,
    end: u32,
}

impl SourceRange {
    fn encode(span: Span) -> Result<Self, &'static str> {
        Ok(Self {
            file: span
                .source_id()
                .index()
                .try_into()
                .map_err(|_| "file exceeds u32")?,
            start: span.start().try_into().map_err(|_| "span exceeds u32")?,
            end: span.end().try_into().map_err(|_| "span exceeds u32")?,
        })
    }
    fn decode(&self, source: &SourceFile) -> Result<Span, &'static str> {
        checked_span(source, self.file, self.start, self.end)
    }
}

pub(super) fn checked_span(
    source: &SourceFile,
    file: u32,
    start: u32,
    end: u32,
) -> Result<Span, &'static str> {
    let range = start as usize..end as usize;
    if file as usize != source.id().index() || source.text().get(range.clone()).is_none() {
        return Err("invalid source reference or UTF-8 span");
    }
    Ok(Span::in_source(source.id(), range.start, range.end))
}

impl SavedFunction {
    pub(super) fn encode(f: &FunctionDefinition) -> Result<Self, &'static str> {
        if f.external.is_some() || f.lowering.is_some() || f.generic_origin.is_some() {
            return Err("expected a source function");
        }
        let ReturnType::Value(ty) = &f.return_type else {
            return Err("expected a scalar return type");
        };
        let mut parameters = Vec::new();
        for p in &f.parameters {
            parameters.push(SavedParameter {
                binding: Binding::encode(p.id, &p.name, &p.ty)?,
                span: SourceRange::encode(p.span)?,
            });
        }
        Ok(Self {
            signature: Signature {
                id: f.id.0.try_into().map_err(|_| "function id exceeds u32")?,
                name: f.name.clone(),
                parameters,
                result: Scalar::from_ir(ty)?,
            },
            span: SourceRange::encode(f.span)?,
            body: encode_body(&f.body)?,
        })
    }
}

pub(super) fn check_signatures(signatures: &[Signature]) -> Result<(), &'static str> {
    let mut names = HashSet::new();
    for (index, f) in signatures.iter().enumerate() {
        if index >= MAX_NODES || f.id as usize != index {
            return Err("invalid function id");
        }
        if !names.insert(&f.name) {
            return Err("duplicate function name");
        }
        let mut parameters = HashSet::new();
        if f.parameters
            .iter()
            .any(|p| !parameters.insert(&p.binding.name))
        {
            return Err("duplicate parameter name");
        }
    }
    Ok(())
}

impl Decoder<'_> {
    pub(super) fn call(&mut self, call: Call) -> Result<(Type, ExprKind), &'static str> {
        if self.format_version < 4 {
            return Err("calls require format 4");
        }
        let id = FunctionId(call.id as usize);
        let signature = self.signatures.get(id.0).ok_or("unknown function id")?;
        if signature.name != call.name {
            return Err("function name mismatch");
        }
        if signature.result != call.result {
            return Err("call result type mismatch");
        }
        if signature.parameters.len() != call.arguments.len() {
            return Err("argument count mismatch");
        }
        let mut arguments = Vec::new();
        for (arg, p) in call.arguments.into_iter().zip(&signature.parameters) {
            arguments.push(self.typed_value(arg, p.binding.ty)?);
        }
        Ok((
            call.result.ir(),
            ExprKind::Call {
                function_id: id,
                function_name: call.name,
                arguments,
            },
        ))
    }

    pub(super) fn function(
        &mut self,
        signature: &Signature,
        range: SourceRange,
        body: Vec<Node<Operation>>,
    ) -> Result<FunctionDefinition, &'static str> {
        let span = range.decode(self.source)?;
        let mut parameters = Vec::new();
        for p in &signature.parameters {
            parameters.push(Parameter {
                borrow: None,
                id: self.register(p.binding.clone(), false)?,
                name: p.binding.name.clone(),
                ty: p.binding.ty.ir(),
                span: p.span.decode(self.source)?,
            });
        }
        if self.format_version == 4
            && !matches!(body.last().map(|s| &s.op), Some(Operation::Return(_)))
        {
            return Err("missing final return");
        }
        let body = body
            .into_iter()
            .map(|s| self.statement(s, Some(signature.result)))
            .collect::<Result<Vec<_>, _>>()?;
        if self.format_version >= 5 && !super::branches::returns(&body) {
            return Err("function may finish without returning");
        }
        self.bindings.clear();
        Ok(FunctionDefinition {
            external: None,
            id: FunctionId(signature.id as usize),
            name: signature.name.clone(),
            parameters,
            return_type: ReturnType::Value(signature.result.ir()),
            body,
            span,
            generic_origin: None,
            lowering: None,
        })
    }
}

#[test]
fn overflow_in_called_function_preserves_prior_output_and_callee_origin() {
    let (image, original) = compiled(
        "fn next(value: i64) -> i64 {\n    return value + 1;\n}\nprint(7);\nprint(next(9223372036854775807));\nprint(9);",
    );
    let (restored, sources, limit) = reload_file("call-overflow", &image);
    assert_eq!(restored, original);
    let failure = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert_eq!(
        failure,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
    assert_eq!(failure.output(), "7\n");
    let stop = failure.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "integer-overflow");
    let (file, pos) = sources.resolve(stop.span).unwrap();
    assert_eq!((file.name(), pos.line(), pos.column()), ("sum.ceru", 2, 12));
    assert_eq!(sources.slice(stop.span), Some("value + 1"));
}

#[test]
fn loaded_calls_use_the_saved_depth_limit() {
    let (image, original) =
        compiled("fn again(x: i64) -> i64 { return again(x); }\nprint(7); print(again(1));");
    let (restored, _, limit) = reload_file("recursive-call", &image);
    assert_eq!(limit.get(), 3);
    let stop = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
    assert!(stop.call_failure().is_some());
    assert_eq!(stop.output(), "7\n");
    assert_eq!(
        stop,
        ir_executor::run_with_call_limit(&original, limit).unwrap_err()
    );
}

#[test]
fn check_call_signatures_and_function_scopes_before_execution() {
    use serde_json::json;
    let (image, _) = compiled(NEXT);
    let original = serde_json::to_value(image).unwrap();
    let parameter = &original["functions"][0]["signature"]["parameters"][0]["binding"];
    for (field, invalid, reason) in [
        ("/format_version", json!(3), "functions require format 4"),
        ("/functions/0/signature/id", json!(1), "invalid function id"),
        (
            "/entry/top_level/0/op/print_i64/op/call/id",
            json!(1),
            "unknown function id",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/name",
            json!("other"),
            "function name mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments",
            json!([]),
            "argument count mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments/0/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/result",
            json!("bool"),
            "call result type mismatch",
        ),
        (
            "/functions/0/body/0/op/return/op",
            json!({"bool": true}),
            "expression type mismatch",
        ),
        (
            "/functions/0/body",
            json!([]),
            "function may finish without returning",
        ),
        (
            "/entry/top_level/0/op/print_i64/op/call/arguments/0/op",
            json!({"read":parameter}),
            "unknown binding id",
        ),
        (
            "/functions/0/signature/parameters/0/span/file",
            json!(2),
            "invalid source reference or UTF-8 span",
        ),
        (
            "/entry/top_level/0/op",
            json!({"return":original["entry"]["top_level"][0]["op"]["print_i64"]}),
            "return outside function",
        ),
    ] {
        let mut damaged = original.clone();
        *damaged.pointer_mut(field).unwrap() = invalid;
        assert_eq!(
            load(serde_json::to_vec(&damaged).unwrap().as_slice()).unwrap_err(),
            reason,
            "{field}"
        );
    }
}
