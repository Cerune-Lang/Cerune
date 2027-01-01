use super::*;
use crate::ir::{FunctionDefinition, FunctionId, Parameter, ReturnType};
mod dispatch;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Call {
    pub id: u32,
    pub name: String,
    pub arguments: Vec<Node<Value>>,
    pub result: Option<ValueType>,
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) is_const: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    helper: Option<owners::Helper>,
    id: u32,
    pub(super) name: String,
    parameters: Vec<SavedParameter>,
    result: Option<ValueType>,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
struct SavedParameter {
    #[serde(skip)]
    ordered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    borrow: Option<SourceRange>,
    binding: Binding,
    span: SourceRange,
}

pub(super) const PARAMETER_FIELDS: &str = "borrow,id,name,ty,span";

impl SavedFunction {
    pub(super) fn order_parameters(&mut self) {
        for parameter in &mut self.signature.parameters {
            parameter.ordered = true;
        }
    }

    pub(super) fn check_parameters(&mut self, ordered: bool) -> Result<(), &'static str> {
        for parameter in &mut self.signature.parameters {
            if parameter.ordered != ordered {
                return Err("invalid parameter layout");
            }
            parameter.ordered = false;
        }
        Ok(())
    }
}

impl Serialize for SavedParameter {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !self.ordered {
            return SavedParameter::serialize(self, s);
        }
        let range = |r: &SourceRange| [r.file, r.start, r.end];
        let b = &self.binding;
        (
            self.borrow.as_ref().map(range),
            b.id,
            &b.name,
            b.ty,
            range(&self.span),
        )
            .serialize(s)
    }
}

impl<'de> Deserialize<'de> for SavedParameter {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{
            MapAccess, SeqAccess, Visitor,
            value::{MapAccessDeserializer, SeqAccessDeserializer},
        };
        struct ParameterVisitor;
        impl<'de> Visitor<'de> for ParameterVisitor {
            type Value = SavedParameter;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a function parameter")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                SavedParameter::deserialize(MapAccessDeserializer::new(map))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                let (borrow, id, name, ty, span): (Option<[u32; 3]>, _, _, _, _) =
                    Deserialize::deserialize(SeqAccessDeserializer::new(seq))?;
                let range = |[file, start, end]: [u32; 3]| SourceRange { file, start, end };
                Ok(SavedParameter {
                    ordered: true,
                    borrow: borrow.map(range),
                    binding: Binding { id, name, ty },
                    span: range(span),
                })
            }
        }
        d.deserialize_any(ParameterVisitor)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceRange {
    pub(super) file: u32,
    pub(super) start: u32,
    pub(super) end: u32,
}

impl SourceRange {
    pub(super) fn standard_call<'a>(
        &self,
        imports: &'a [sources::ImportedFile],
        module: &str,
    ) -> Option<&'a str> {
        let text = imports
            .iter()
            .find_map(|f| f.standard_source(self.file_id(), module))?;
        sources::intrinsic(text, self.start as usize..self.end as usize)
    }

    pub(super) fn precedes(&self, other: &Self) -> bool {
        self.file == other.file && self.end <= other.start
    }

    pub(super) fn contains(&self, other: &Self) -> bool {
        self.file == other.file && self.start <= other.start && other.end <= self.end
    }

    // A tag test occupies its whole variant site. A user's condition is
    // strictly inside the if expression, including for a nested else-if.
    pub(super) fn check_selection(
        &self,
        condition: &Self,
        visible: bool,
    ) -> Result<(), &'static str> {
        let valid = if visible {
            self.file == condition.file
                && self.start < condition.start
                && condition.start < condition.end
                && condition.end < self.end
        } else {
            self == condition
        };
        if !valid {
            return Err("selection helper origin does not match branch kind");
        }
        Ok(())
    }

    pub(super) fn encode(span: Span) -> Result<Self, &'static str> {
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
    pub(super) fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub(super) fn file_id(&self) -> usize {
        self.file as usize
    }

    // Each body belongs to its declaration file. A field default inside
    // the body uses the source of the declaring type.
    pub(super) fn function_source<'a>(
        &self,
        sources: &'a SourceMap,
        entry: &'a SourceFile,
        main: bool,
    ) -> Result<&'a SourceFile, &'static str> {
        if main && self.file as usize != entry.id().index() {
            return Err("main must belong to the entry source");
        }
        self.source(sources)
    }

    pub(super) fn source<'a>(
        &self,
        sources: &'a SourceMap,
    ) -> Result<&'a SourceFile, &'static str> {
        sources
            .get(crate::source::SourceId::from_index(self.file as usize))
            .ok_or("unknown declaration source")
    }

    pub(super) fn decode(&self, source: &SourceFile) -> Result<Span, &'static str> {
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

impl Signature {
    pub(super) fn check_reference(
        &self,
        references: &mut generics::References,
        records: &[records::Record],
    ) -> Result<(), &'static str> {
        references.check_target(
            records,
            &self.name,
            self.source_closure(),
            self.result,
            self.parameters
                .iter()
                .map(|p| (p.binding.ty, p.borrow.is_some())),
        )
    }

    pub(super) fn parameter_names(&self) -> impl Iterator<Item = &str> {
        self.parameters.iter().map(|p| p.binding.name.as_str())
    }

    pub(super) fn captures_stops(&self) -> bool {
        self.helper == Some(owners::Helper::StopCapture)
    }

    pub(super) fn source_closure(&self) -> bool {
        self.helper.is_none() && !self.is_const
    }

    pub(super) fn displays_record(&self) -> bool {
        self.helper == Some(owners::Helper::Display)
            && self
                .parameters
                .first()
                .is_some_and(|p| matches!(p.binding.ty, ValueType::Record { .. }))
    }

    pub(super) fn is_main(&self) -> bool {
        self.name == "main"
    }
}
impl SavedFunction {
    pub(super) fn encode(layout: NodeLayout, f: &FunctionDefinition) -> Result<Self, &'static str> {
        if f.external.is_some() {
            return Err(r#"images do not support extern "C" declarations"#);
        }
        let result = match &f.return_type {
            ReturnType::Value(ty) => Some(ValueType::from_ir(ty)?),
            ReturnType::Void => None,
        };
        let mut parameters = Vec::new();
        for p in &f.parameters {
            parameters.push(SavedParameter {
                ordered: false,
                borrow: p.borrow.map(SourceRange::encode).transpose()?,
                binding: Binding::encode(p.id, &p.name, &p.ty)?,
                span: SourceRange::encode(p.span)?,
            });
        }
        Ok(Self {
            signature: Signature {
                is_const: f.is_const,
                helper: owners::Helper::encode(f.lowering)?,
                id: f.id.0.try_into().map_err(|_| "function id exceeds u32")?,
                name: f.name.clone(),
                parameters,
                result,
            },
            span: SourceRange::encode(f.span)?,
            body: encode_body(layout, &f.body)?,
        })
    }
}

pub(super) fn check_signatures(signatures: &[Signature], version: u16) -> Result<(), &'static str> {
    let mut names = HashSet::new();
    for (index, f) in signatures.iter().enumerate() {
        validate_name(&f.name)?;
        if index >= function_limit(version) || f.id as usize != index {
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
    pub(super) fn call(
        &mut self,
        call: Call,
    ) -> Result<(FunctionId, String, Vec<Expr>), &'static str> {
        if self.format_version < 4 {
            return Err("calls require format 4");
        }
        let id = FunctionId(call.id as usize);
        // Constant declarations precede both function tables. Check every
        // call against its restored signature before evaluating any of them.
        if self.constant_calls {
            self.require_type(call.result.ok_or("expected a constant result")?)?;
            let arguments = call
                .arguments
                .into_iter()
                .map(|arg| self.value(arg))
                .collect::<Result<_, _>>()?;
            return Ok((id, call.name, arguments));
        }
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
        if let Some(record) = self.capture_record
            && signature.helper == Some(owners::Helper::Expression)
        {
            self.capture_helpers.insert(call.id, record);
        }
        let mut arguments = Vec::new();
        for (arg, p) in call.arguments.into_iter().zip(&signature.parameters) {
            arguments.push(self.typed_value(arg, p.binding.ty)?);
        }
        Ok((id, call.name, arguments))
    }

    pub(super) fn function(
        &mut self,
        signature: &Signature,
        range: SourceRange,
        body: Vec<Node<Operation>>,
    ) -> Result<FunctionDefinition, &'static str> {
        if let Some(result) = signature.result {
            self.require_type(result)?;
        }
        if self.format_version < 6 && signature.result.is_none() {
            return Err("function requires format 6");
        }
        // Literal-only programs have no ownership pass. Validate the borrowed
        // comparison pair before decoding the body.
        if signature.helper == Some(owners::Helper::Equality) {
            let [left, right] = signature.parameters.as_slice() else {
                return Err("expected two comparison parameters");
            };
            if left.borrow.is_some() || right.borrow.is_some() {
                return Err("unexpected comparison window");
            }
            owners::Helper::check(
                signature.id as usize,
                &signature.name,
                signature.helper,
                signature.result,
                &[left.binding.ty, right.binding.ty],
                self.layouts,
            )?;
        } else if signature.name.starts_with("$equal") {
            return Err("unmarked equality helper");
        }
        if signature.is_main() && (!signature.parameters.is_empty() || signature.result.is_some()) {
            return Err("invalid main signature");
        }
        if self.format_version >= IR_FUNCTION_DISPATCH {
            self.capture_record = if signature.helper == Some(owners::Helper::Dispatch) {
                signature
                    .parameters
                    .first()
                    .and_then(|p| match p.binding.ty {
                        ValueType::Record { record }
                            if self.records.get(record)?.is_function_value() =>
                        {
                            Some(record)
                        }
                        _ => None,
                    })
            } else {
                self.capture_helpers.remove(&signature.id)
            };
        }
        owners::check_windows(
            signature.helper,
            signature
                .parameters
                .iter()
                .map(|p| (p.binding.name.as_str(), p.binding.ty, p.borrow.is_some())),
        )?;
        let span = range.decode(self.source)?;
        let mut parameters = Vec::new();
        for (i, p) in signature.parameters.iter().enumerate() {
            let borrow = p
                .borrow
                .as_ref()
                .map(|range| range.decode(self.source))
                .transpose()?;
            if let Some(marker) = borrow
                && (marker.start() != p.span.start as usize
                    || marker.end() >= p.span.end as usize
                    || self.source.text().get(marker.start()..marker.end()) != Some("borrow"))
            {
                return Err("invalid borrow marker");
            }
            if borrow.is_some() && matches!(p.binding.ty, ValueType::Record { .. }) {
                if self.format_version < IR_BORROWED_RECORDS {
                    return Err("borrowed records require IR format 73");
                }
            } else if borrow.is_some()
                && signature.parameters.get(i + 1).is_none_or(|next| {
                    next.span != p.span || next.binding.name != format!("$window_{}", p.binding.id)
                })
            {
                return Err("slice window does not match its parameter");
            }
            parameters.push(Parameter {
                borrow,
                id: self.register(p.binding.clone(), false)?,
                name: p.binding.name.clone(),
                ty: p.binding.ty.ir(),
                span: p.span.decode(
                    self.capture_source(p.span.file, p.span.start, p.span.end)
                        .unwrap_or(self.source),
                )?,
            });
        }
        if self.format_version == 4
            && !matches!(body.last().map(|s| &s.op), Some(Operation::Return(_)))
        {
            return Err("missing final return");
        }
        self.protected_return = signature.captures_stops()
            || signature.parameter_names().last() == Some("$capture_failures");
        if self.protected_return && self.stop.is_none() {
            return Err("protected return requires IR format 71");
        }
        self.in_function = true;
        let body = body
            .into_iter()
            .map(|s| self.statement(s, signature.result))
            .collect::<Result<Vec<_>, _>>()?;
        self.in_function = false;
        self.protected_return = false;
        self.capture_record = None;
        // The executor attributes a clock event to the caller of the bundled function.
        if matches!(self.source.kind(), crate::source::SourceKind::Standard { identifier, .. } if identifier == "std:time")
        {
            let valid = matches!(body.as_slice(), [s] if matches!(&s.kind,
                StatementKind::Return { value: Some(e) } if matches!(e.kind, ExprKind::MonotonicNs)
                    && span.start() <= e.span.start() && e.span.end() <= span.end()));
            if !valid || signature.helper.is_some() || !parameters.is_empty() {
                return Err("invalid clock function");
            }
        }
        if self.format_version >= 5
            && signature.result.is_some()
            && !super::branches::returns(&body)
        {
            return Err("function may finish without returning");
        }
        self.bindings.clear();
        Ok(FunctionDefinition {
            is_const: signature.is_const,
            external: None,
            id: FunctionId(signature.id as usize),
            name: signature.name.clone(),
            parameters,
            return_type: signature
                .result
                .map_or(ReturnType::Void, |t| ReturnType::Value(t.ir())),
            body,
            span,
            generic_origin: None,
            lowering: signature.helper.map(owners::Helper::kind),
        })
    }
}

// Matching an expression calls earlier helpers. Nested displays call later
// ones. Check the actual calls rather than guessing the order from the ids.
// Source functions have no outgoing edges here: they consume call depth.
pub(super) fn check_helper_calls(calls: &[Vec<usize>]) -> Result<(), &'static str> {
    // Remove each caller once, even for a long chain in increasing ID order.
    let mut incoming = vec![0usize; calls.len()];
    for &target in calls.iter().flatten() {
        *incoming
            .get_mut(target)
            .ok_or("recursive or unknown helper call")? += 1;
    }
    let mut ready: Vec<_> = (0..calls.len()).filter(|&id| incoming[id] == 0).collect();
    while let Some(id) = ready.pop() {
        for &target in &calls[id] {
            incoming[target] -= 1;
            if incoming[target] == 0 {
                ready.push(target);
            }
        }
    }
    if incoming.iter().any(|&count| count != 0) {
        return Err("recursive or unknown helper call");
    }
    Ok(())
}

pub(super) fn check_helpers(
    program: &Program,
    version: u16,
    records: &[records::Record],
) -> Result<(), &'static str> {
    use crate::ir::LoweringKind::{FunctionDispatch, IfValue, MatchBinding, MatchSelect};
    let functions = &program.function_definitions;
    let ownership_expanded = version >= IR_FUNCTION_DISPATCH
        && functions
            .iter()
            .any(|f| f.lowering == Some(crate::ir::LoweringKind::OwnershipExpression));
    let mut calls = vec![Vec::new(); functions.len()];
    let mut site = 0;
    for f in functions {
        if f.lowering == Some(crate::ir::LoweringKind::StopCapture) {
            if version < IR_STOP_CAPTURE || f.name != format!("$attempt{}", f.id.0) {
                return Err("invalid stop capture helper");
            }
        } else if f.name.starts_with("$attempt") {
            return Err("unmarked stop capture helper");
        }
        if f.lowering == Some(FunctionDispatch) {
            if version < IR_FUNCTION_DISPATCH {
                return Err("function dispatch requires IR format 70");
            }
            if f.name != crate::generics::dispatch_name(site) {
                return Err("unexpected invoke site number");
            }
            site += 1;
            dispatch::check(f, functions, records, ownership_expanded)?;
        } else if f.name.starts_with("$invoke_") {
            return Err("unmarked function dispatch");
        }
        if matches!(f.lowering, Some(MatchBinding | MatchSelect | IfValue)) {
            if version < IR_VARIANTS {
                return Err("match helper requires format 22");
            }
            // A managed expression first binds its result, then returns that slot.
            let returns_value = |prefix: &[Statement], last: &Statement| {
                let StatementKind::Return { value: Some(value) } = &last.kind else {
                    return false;
                };
                match prefix {
                    [] => true,
                    [temp] => {
                        let StatementKind::Binding {
                            id,
                            mutable: false,
                            value: init,
                            ..
                        } = &temp.kind
                        else {
                            return false;
                        };
                        matches!(init.kind, ExprKind::Call { function_id, .. }
                            if program.function_definitions[function_id.0].lowering==Some(crate::ir::LoweringKind::OwnershipExpression))
                            && matches!(value.kind, ExprKind::Variable { id:read,.. } if read==*id)
                    }
                    _ => false,
                }
            };
            let arm_returns = |arm: &[Statement]| {
                arm.split_last()
                    .is_some_and(|(last, prefix)| returns_value(prefix, last))
            };
            let shape = match (f.lowering, f.body.as_slice()) {
                (Some(MatchBinding), [binding, ret @ ..]) => {
                    let StatementKind::Binding {
                        id, mutable: false, ..
                    } = binding.kind
                    else {
                        return Err("invalid match binding");
                    };
                    // The selected string can outlive its match input. The IR
                    // also keeps the lexical cleanup after the return.
                    let releases_bound = |s: &Statement| {
                        let value = match &s.kind {
                            StatementKind::StringManage {
                                value,
                                retain: false,
                            } => value,
                            StatementKind::Call {
                                function_id,
                                arguments,
                                ..
                            } if arguments.len() == 1
                                && program.function_definitions[function_id.0].lowering
                                    == Some(crate::ir::LoweringKind::OwnershipRelease) =>
                            {
                                &arguments[0]
                            }
                            _ => return false,
                        };
                        matches!(value.kind, ExprKind::Variable {id: read,..} if read == id)
                    };
                    match ret {
                        [temp, release, last, cleanup] if version >= IR_UTF8 => {
                            releases_bound(release)
                                && releases_bound(cleanup)
                                && returns_value(std::slice::from_ref(temp), last)
                        }
                        _ => arm_returns(ret),
                    }
                }
                (Some(MatchSelect | IfValue), [branch]) => match &branch.kind {
                    StatementKind::If {
                        condition,
                        then_body,
                        else_body,
                        ..
                    } => {
                        if version >= IR_VALUE_SELECTION {
                            SourceRange::encode(f.span)?.check_selection(
                                &SourceRange::encode(condition.span)?,
                                f.lowering == Some(IfValue),
                            )?;
                        }
                        [then_body, else_body]
                            .into_iter()
                            .all(|arm| arm_returns(arm))
                    }
                    _ => false,
                },
                _ => false,
            };
            if !shape || f.parameters.iter().any(|p| !p.name.starts_with("$capture")) {
                return Err("invalid match body");
            }
            let result = match &f.return_type {
                ReturnType::Value(t) => Some(ValueType::from_ir(t)?),
                ReturnType::Void => None,
            };
            owners::Helper::check(
                f.id.0,
                &f.name,
                owners::Helper::encode(f.lowering)?,
                result,
                &[],
                &[],
            )?;
        } else if f.lowering.is_none() && f.name.starts_with("$if_value") {
            return Err("unmarked if expression helper");
        } else if f.lowering.is_none() && f.name.starts_with("$match_") {
            return Err("unmarked match helper");
        }
        if f.lowering.is_none() {
            continue;
        }
        let mut statements = Vec::new();
        let mut flush = false;
        let targets = &mut calls[f.id.0];
        crate::ir::visit_body(
            &f.body,
            &mut |e| {
                if let ExprKind::Call { function_id, .. } = e.kind {
                    targets.push(function_id.0);
                }
            },
            &mut |s| {
                flush |= matches!(s.kind, StatementKind::Flush);
                if let StatementKind::Call { function_id, .. } = s.kind {
                    statements.push(function_id.0);
                }
            },
        );
        if flush {
            return Err("unexpected flush in generated helper");
        }
        targets.extend(statements);
    }
    check_helper_calls(&calls)
}
