//! One invocation owns one status/result pair. The host reads pairs in index order.
use super::*;
use crate::{
    ir::{BinaryOp as B, UnaryOp as U},
    mir::{
        InstructionKind, Literal as L, Operation as O,
        ssa::{Operand::Value, TerminatorKind as T},
    },
    runtime::FailureCode as Code,
    types::IntegerType as Int,
};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Shader {
    pub source: String,
    pub sites: Vec<Site>,
    pub lines: Vec<Json>,
}
fn bits(v: &str, t: &Type) -> String {
    if *t == Type::Bool {
        format!("select(0u, 1u, {v})")
    } else {
        format!("bitcast<u32>({v})")
    }
}
fn int(v: i128, t: Int) -> String {
    if t.is_signed() {
        format!("bitcast<i32>({}u)", v as u32)
    } else {
        format!("{v}u")
    }
}
fn order(f: &ssa::Function) -> Result<Vec<usize>> {
    let mut degree = vec![0; f.blocks.len()];
    for b in &f.blocks {
        for e in b.terminator.kind.edges() {
            degree[e.target.0] += 1
        }
    }
    let mut next: Vec<_> = degree
        .iter()
        .enumerate()
        .filter_map(|(b, n)| (*n == 0).then_some(b))
        .collect();
    let mut sorted = Vec::new();
    while let Some(b) = next.pop() {
        sorted.push(b);
        for e in f.blocks[b].terminator.kind.edges() {
            let t = e.target.0;
            degree[t] -= 1;
            if degree[t] == 0 {
                next.push(t)
            }
        }
    }
    if sorted.len() != degree.len() {
        return Err("compute requires acyclic control flow".into());
    }
    Ok(sorted)
}
pub(super) fn emit(f: &ssa::Function, id: ir::FunctionId) -> Result<Shader> {
    let mut out = Shader::default();
    let s = &mut out.source;
    writeln!(
        s,
        "// Cerune compute v1, function {}. Columns of u32 words. Output (tag, bits), success = 1.",
        id.0
    )
    .unwrap();
    writeln!(
        s,
        "@group(0) @binding(0) var<storage, read> columns: array<u32>;
@group(0) @binding(1) var<storage, read_write> results: array<vec2<u32>>;
@compute @workgroup_size({WIDTH})
fn compute_main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  let lane = gid.x;
  let n = arrayLength(&results);
  if (lane >= n || n > {MAX_LANES}u || arrayLength(&columns) != {}u * n) {{ return; }}
  var pc = {}u;",
        f.parameters.len(),
        f.entry.0
    )
    .unwrap();
    for (k, v) in f.values.iter().enumerate() {
        writeln!(s, "  var v{k}: {};", scalar(&v.ty)?).unwrap();
    }
    for (i, p) in f.parameters.iter().enumerate() {
        let Value(v) = p else {
            return Err("non-scalar parameter".into());
        };
        let t = &f.values[v.0].ty;
        let raw = format!("columns[{i}u * n + lane]");
        let expr = if *t == Type::Bool {
            format!("{raw} != 0u")
        } else {
            format!("bitcast<{}>({raw})", scalar(t)?)
        };
        writeln!(s, "  v{} = {expr};", v.0).unwrap();
    }
    for b in order(f)? {
        let block = &f.blocks[b];
        writeln!(out.source, "  if (pc == {b}u) {{").unwrap();
        for i in &block.instructions {
            out.mark(block, i.original_instruction, i.origin);
            out.assign(f, i).map_err(|e| {
                format!(
                    "{e} at instruction {} {:?}",
                    i.original_instruction.0, i.origin
                )
            })?;
        }
        let term = &block.terminator;
        out.mark(block, term.original_instruction, term.origin);
        match &term.kind {
            T::Jump(e) | T::Resolved { edge: e, .. } => out.edge(f, e),
            T::Branch {
                condition,
                then_edge,
                else_edge,
            } => {
                writeln!(out.source, "    if (v{}) {{", condition.0).unwrap();
                out.edge(f, then_edge);
                out.source.push_str("    } else {\n");
                out.edge(f, else_edge);
                out.source.push_str("    }\n");
            }
            T::Return(Some(Value(v))) => {
                writeln!(
                    out.source,
                    "    results[lane] = vec2<u32>(1u, {});\n    return;",
                    bits(&format!("v{}", v.0), &f.values[v.0].ty)
                )
                .unwrap();
            }
            _ => return Err("expected a scalar return".into()),
        }
        out.source.push_str("  }\n");
    }
    out.source.push_str("}\n");
    Ok(out)
}
impl Shader {
    fn mark(&mut self, b: &ssa::Block, id: mir::InstructionId, o: mir::Origin) {
        let src = o.source().map(origin);
        writeln!(
            self.source,
            "    // MIR {}.{} {}",
            b.original_block.0,
            id.0,
            src.as_ref()
                .map_or_else(|| "synthetic".into(), Json::to_string)
        )
        .unwrap();
        self.lines.push(json!({"block":b.original_block.0,"instruction":id.0,"origin":src,"wgsl_line":self.source.lines().count()+1}));
    }
    fn edge(&mut self, f: &ssa::Function, e: &ssa::Edge) {
        for (k, v) in e.arguments.iter().enumerate() {
            writeln!(self.source, "      let arg{k} = v{};", v.0).unwrap();
        }
        for (k, v) in f.blocks[e.target.0].arguments.iter().enumerate() {
            writeln!(self.source, "      v{} = arg{k};", v.0).unwrap();
        }
        writeln!(self.source, "      pc = {}u;", e.target.0).unwrap();
    }
    fn guard(&mut self, i: &ssa::Instruction, test: String, code: Code) -> Result<()> {
        let source = i
            .origin
            .source()
            .ok_or("compute check requires source position")?;
        let tag = self.sites.len() + 2;
        self.sites.push(Site {
            instruction: i.original_instruction,
            source,
            code,
        });
        writeln!(
            self.source,
            "    if ({test}) {{ results[lane] = vec2<u32>({tag}u, 0u); return; }} // {}",
            code.name()
        )
        .unwrap();
        Ok(())
    }
    fn range(
        &mut self,
        i: &ssa::Instruction,
        x: &str,
        from: Int,
        to: Int,
        code: Code,
    ) -> Result<()> {
        let mut tests = vec![];
        if from.minimum() < to.minimum() {
            tests.push(format!("{x} < {}", int(to.minimum(), from)))
        }
        if from.maximum() > to.maximum() {
            tests.push(format!("{x} > {}", int(to.maximum(), from)))
        }
        if !tests.is_empty() {
            self.guard(i, tests.join(" || "), code)?;
        }
        Ok(())
    }
    fn assign(&mut self, f: &ssa::Function, i: &ssa::Instruction) -> Result<()> {
        let InstructionKind::Assign {
            destination: Value(d),
            ref value,
        } = i.kind
        else {
            return Err("compute rejects side effects, calls and storage".into());
        };
        let ty = &f.values[d.0].ty;
        let dest = format!("v{}", d.0);
        let expr = match value {
            O::Literal(L::Boolean(v)) => v.to_string(),
            O::Literal(L::Integer(n)) => {
                let Type::Integer(t) = ty else {
                    return Err("integer type".into());
                };
                int(*n, *t)
            }
            O::Literal(L::Float(text)) => {
                let x = text.parse::<f32>().map_err(|_| "invalid f32")?;
                if !x.is_finite() || x.is_subnormal() {
                    return Err("unsupported f32 literal".into());
                }
                format!("bitcast<f32>({}u)", x.to_bits())
            }
            O::Copy(Value(v)) => format!("v{}", v.0),
            O::Unary {
                op,
                value: Value(v),
            } => {
                let x = format!("v{}", v.0);
                match op {
                    U::Not => format!("!{x}"),
                    U::BitNot => {
                        if let Type::Integer(t) = ty
                            && !t.is_signed()
                        {
                            format!("({x} ^ {}u)", t.maximum())
                        } else {
                            format!("~{x}")
                        }
                    }
                    U::Negate => {
                        if let Type::Integer(t) = ty {
                            self.guard(
                                i,
                                format!("{x} == {}", int(t.minimum(), *t)),
                                Code::IntegerOverflow,
                            )?
                        }
                        format!("-{x}")
                    }
                }
            }
            O::ConvertInteger {
                value: Value(v),
                from,
                to,
                ..
            } => {
                let x = format!("v{}", v.0);
                self.range(i, &x, *from, *to, Code::IntegerConversionOutOfRange)?;
                format!("{}({x})", scalar(ty)?)
            }
            O::Binary {
                op: B::Wrapping(op),
                left: Value(l),
                right: Value(r),
            } => {
                let Type::Integer(t) = ty else {
                    return Err("integer type".into());
                };
                let expr = format!(
                    "(bitcast<u32>(v{}) {} bitcast<u32>(v{}))",
                    l.0,
                    op.symbol(),
                    r.0
                );
                let bits = 32 - t.bit_width();
                if t.is_signed() {
                    format!("(bitcast<i32>({expr} << {bits}u) >> {bits}u)")
                } else {
                    format!("({expr} & {}u)", t.maximum())
                }
            }
            O::Binary {
                op,
                left: Value(l),
                right: Value(r),
            } => {
                let a = format!("v{}", l.0);
                let b = format!("v{}", r.0);
                let op_name = match op {
                    B::Add => "+",
                    B::Subtract => "-",
                    B::Multiply => "*",
                    B::Divide => "/",
                    B::Remainder => "%",
                    B::BitAnd => "&",
                    B::BitOr => "|",
                    B::BitXor => "^",
                    B::Equal => "==",
                    B::NotEqual => "!=",
                    B::Less => "<",
                    B::LessEqual => "<=",
                    B::Greater => ">",
                    B::GreaterEqual => ">=",
                    _ => return Err("unsupported compute shift".into()),
                };
                if let Type::Integer(t) = ty {
                    let check = match op {
                        B::Divide | B::Remainder => {
                            let div = *op == B::Divide;
                            self.guard(
                                i,
                                format!("{b} == {}", int(0, *t)),
                                if div {
                                    Code::DivisionByZero
                                } else {
                                    Code::RemainderByZero
                                },
                            )?;
                            if div && t.is_signed() {
                                self.guard(
                                    i,
                                    format!("{a} == {} && {b} == -1i", int(t.minimum(), *t)),
                                    Code::DivisionOverflow,
                                )?
                            }
                            None
                        }
                        B::Multiply if t.is_signed() => {
                            let mag = |x: &str| {
                                format!(
                                    "select(bitcast<u32>({x}), 0u - bitcast<u32>({x}), {x} < 0i)"
                                )
                            };
                            let limit = format!(
                                "select({}u, {}u, ({a} < 0i) != ({b} < 0i))",
                                t.maximum(),
                                -t.minimum()
                            );
                            Some(format!("{b} != 0i && {} > {limit} / {}", mag(&a), mag(&b)))
                        }
                        // Both high halves nonzero already imply at least 2^32.
                        // Otherwise one cross term vanishes. Compare before adding the carry.
                        B::Multiply if t.bit_width() == 32 => {
                            writeln!(self.source,"    let ah{0} = {a} >> 16u; let al{0} = {a} & 65535u;\n    let bh{0} = {b} >> 16u; let bl{0} = {b} & 65535u;",d.0).unwrap();
                            Some(format!(
                                "(ah{0} != 0u && bh{0} != 0u) || (ah{0} * bl{0} + al{0} * bh{0} > 65535u - ((al{0} * bl{0}) >> 16u))",
                                d.0
                            ))
                        }
                        B::Multiply => Some(format!("{a} * {b} > {}u", t.maximum())),
                        B::Add if t.is_signed() => {
                            Some(format!("((({a} + {b}) ^ {a}) & (({a} + {b}) ^ {b})) < 0i"))
                        }
                        B::Subtract if t.is_signed() => {
                            Some(format!("((({a} - {b}) ^ {a}) & ({a} ^ {b})) < 0i"))
                        }
                        B::Add => Some(format!("{a} > {}u - {b}", t.maximum())),
                        B::Subtract => Some(format!("{a} < {b}")),
                        _ => None,
                    };
                    if let Some(test) = check {
                        self.guard(i, test, Code::IntegerOverflow)?
                    }
                }
                format!("{a} {op_name} {b}")
            }
            _ => return Err(
                "unsupported compute operation (expected scalar arithmetic or integer conversion)"
                    .into(),
            ),
        };
        writeln!(self.source, "    {dest} = {expr};").unwrap();
        if let Type::Integer(t) = ty
            && t.is_signed()
            && t.bit_width() < 32
            && matches!(
                value,
                O::Binary {
                    op: B::Add | B::Subtract,
                    ..
                }
            )
        {
            self.range(i, &dest, Int::I32, *t, Code::IntegerOverflow)?;
        }
        Ok(())
    }
}
