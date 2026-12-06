use super::ir::{Instruction, Module, Origin};
use crate::{
    ir::{Type, TypeId},
    mir::TypeDefinition,
    types::IntegerType,
};

/// Follow the declared field IDs before allowing the machine emitter to use their slots.
pub(super) fn validate(
    types: &[TypeDefinition],
    request: TypeId,
    outcome: TypeId,
) -> Result<(), &'static str> {
    let field = |id: TypeId, name: &str| {
        types
            .get(id.0)
            .and_then(|d| d.fields.iter().find(|(_, n, _)| n == name))
            .map(|(_, _, t)| t)
            .ok_or("missing database field")
    };
    let named = |t: &Type| match t {
        Type::Named(id) => Ok(*id),
        _ => Err("database field requires a named type"),
    };
    let elements = |id, name| match field(id, name)? {
        Type::DynamicArray { element } => named(element),
        _ => Err("database field requires an array of records"),
    };
    let product = |id: TypeId, n| {
        types
            .get(id.0)
            .filter(|d| d.variants.is_none() && d.fields.len() == n)
            .map(|_| ())
            .ok_or("invalid database record fields")
    };
    let integer = Type::Integer(IntegerType::I64);
    let variant = |id: TypeId, variants: &[&str], fields| {
        let d = types.get(id.0).ok_or("missing database enum")?;
        if !d.variants.as_ref().is_some_and(|tags| tags == variants)
            || d.fields.len() != fields
            || field(id, "$tag")? != &integer
        {
            return Err("invalid database enum tags or fields");
        }
        Ok(())
    };
    let scalar = |id, name, ty: &Type| {
        if field(id, name)? == ty {
            Ok(())
        } else {
            Err("invalid database field type")
        }
    };

    product(request, 2)?;
    variant(
        named(field(request, "finish")?)?,
        &["Commit", "Rollback"],
        1,
    )?;
    let statement = elements(request, "statements")?;
    product(statement, 2)?;
    scalar(statement, "sql", &Type::String)?;
    let value = elements(statement, "parameters")?;
    variant(value, &["Null", "Integer", "Real", "Text", "Blob"], 5)?;
    scalar(value, "$Integer$value", &integer)?;
    scalar(value, "$Real$value", &Type::F64)?;
    scalar(value, "$Text$value", &Type::String)?;
    scalar(
        value,
        "$Blob$value",
        &Type::DynamicArray {
            element: Box::new(Type::Integer(IntegerType::U8)),
        },
    )?;

    product(outcome, 4)?;
    variant(
        named(field(outcome, "transaction")?)?,
        &["NotStarted", "Committed", "RolledBack", "Unknown"],
        1,
    )?;
    let result = elements(outcome, "results")?;
    product(result, 1)?;
    let row = elements(result, "rows")?;
    product(row, 1)?;
    if elements(row, "cells")? != value {
        return Err("database result cells must use the parameter value type");
    }
    let failure = named(field(outcome, "failure")?)?;
    scalar(outcome, "rollback_failure", &Type::Named(failure))?;
    product(failure, 6)?;
    scalar(failure, "present", &Type::Bool)?;
    for name in ["phase", "reason", "denied"] {
        scalar(failure, name, &Type::String)?;
    }
    for name in ["statement_index", "sqlite_code"] {
        scalar(failure, name, &integer)?;
    }
    Ok(())
}

mod calls;
mod pack;
mod rows;
mod run;
use super::{
    host_call::*,
    machine::{EntryKind, Linkage, Opcode, Operand, Section, r8, r32, r64},
    program::{NativeProgram, address},
};

struct Fields<'a> {
    types: &'a [TypeDefinition],
    layouts: Vec<super::layout::Layout>,
    request: TypeId,
    outcome: TypeId,
    statement: TypeId,
    value: TypeId,
    result: TypeId,
    row: TypeId,
    failure: TypeId,
}
impl<'a> Fields<'a> {
    fn new(m: &'a Module, request: TypeId, outcome: TypeId) -> Self {
        let ty = |id: TypeId, name: &str| {
            &m.types[id.0]
                .fields
                .iter()
                .find(|(_, n, _)| n == name)
                .unwrap()
                .2
        };
        let element = |id, n| {
            let Type::DynamicArray { element } = ty(id, n) else {
                unreachable!()
            };
            let Type::Named(t) = **element else {
                unreachable!()
            };
            t
        };
        let statement = element(request, "statements");
        let result = element(outcome, "results");
        let row = element(result, "rows");
        let Type::Named(failure) = ty(outcome, "failure") else {
            unreachable!()
        };
        Self {
            types: &m.types,
            layouts: super::layout::resolve(&m.types).unwrap(),
            request,
            outcome,
            statement,
            value: element(row, "cells"),
            result,
            row,
            failure: *failure,
        }
    }
    fn offset(&self, id: TypeId, name: &str) -> i128 {
        let i = self.types[id.0]
            .fields
            .iter()
            .position(|(_, n, _)| n == name)
            .unwrap();
        -8 * (self.layouts[id.0].fields[i] as i128)
    }
    fn name(&self, op: &str) -> String {
        format!("cerune_db_{}_{}_{}", self.request.0, self.outcome.0, op)
    }
}

fn jump(o: &mut NativeProgram, op: Opcode, name: &str) {
    let s = o.symbol(name, Linkage::Local);
    o.emit(op, [Operand::Symbol(s)]);
}
fn load(o: &mut NativeProgram, base: i128, offset: i128, dest: i128) {
    mov(o, slot(base), r64(10));
    copy(o, address(10, None, offset), slot(dest));
}
fn store(o: &mut NativeProgram, base: i128, offset: i128, src: Operand) {
    mov(o, slot(base), r64(10));
    copy(o, src, address(10, None, offset));
}
fn symbol_address(o: &mut NativeProgram, name: &str, dest: i128) {
    let source = local(o, name);
    o.emit(Opcode::Lea64, [source, r64(0)]);
    mov(o, r64(0), slot(dest));
}
fn array_element(o: &mut NativeProgram, owner: i128, index: i128, dest: i128) {
    mov(o, slot(owner), r64(10));
    mov(o, slot(index), r64(0));
    o.emit(Opcode::SignedMul64, [address(10, None, 40), r64(0)]);
    mov(o, address(10, None, 0), r64(10));
    o.emit(Opcode::Sub64, [r64(0), r64(10)]);
    mov(o, r64(10), slot(dest));
}
fn index_address(o: &mut NativeProgram, base: i128, index: i128, stride: i128, dest: i128) {
    mov(o, imm(stride), r64(0));
    o.emit(Opcode::SignedMul64, [slot(index), r64(0)]);
    o.emit(Opcode::Add64, [slot(base), r64(0)]);
    mov(o, r64(0), slot(dest));
}
fn each(o: &mut NativeProgram, index: i128, count: i128, body: impl FnOnce(&mut NativeProgram)) {
    let n = o.program.entries.len();
    let top = format!(".Ldb_loop_{n}");
    let end = format!(".Ldb_done_{n}");
    mov(o, imm(0), slot(index));
    o.label(&top);
    mov(o, slot(index), r64(0));
    o.emit(Opcode::Cmp64, [slot(count), r64(0)]);
    jump(o, Opcode::JumpAe, &end);
    body(o);
    o.emit(Opcode::Add64, [imm(1), slot(index)]);
    jump(o, Opcode::Jump, &top);
    o.label(&end);
}

pub(super) fn used(module: &Module) -> bool {
    module
        .instructions
        .iter()
        .chain(module.functions.iter().flat_map(|f| &f.instructions))
        .any(|i| matches!(i, Instruction::DatabaseRun { .. }))
}
pub(super) fn append(module: &Module, out: &mut super::program::NativeProgram) {
    use super::machine::{EntryKind, Linkage, Section};
    out.push(EntryKind::Section(Section::Data));
    out.push(EntryKind::Align(3));
    for name in ["cerune_db_context_value", "cerune_db_selected_config"] {
        out.label(name);
        out.push(EntryKind::Data64(0));
    }
    calls::append(&mut out.program, Linkage::Local);
    rows::strings(out);
    run::support(out, module);
    let pairs: std::collections::BTreeSet<_> = module
        .functions
        .iter()
        .flat_map(|f| &f.instructions)
        .chain(&module.instructions)
        .filter_map(|i| {
            if let Instruction::DatabaseRun {
                request_type,
                outcome_type,
                ..
            } = i
            {
                Some((request_type.0, outcome_type.0))
            } else {
                None
            }
        })
        .collect();
    for (request, outcome) in pairs {
        let fields = Fields::new(module, TypeId(request), TypeId(outcome));
        pack::append(out, &fields);
        rows::append(out, &fields);
        run::append(out, &fields);
    }
}

fn site_name(origin: Origin) -> Option<String> {
    let Origin::Source { node_id, span } = origin else {
        return None;
    };
    Some(format!(
        ".Ldb_site_{}_{}_{}_{}",
        span.source_id().index(),
        node_id.0,
        span.start(),
        span.end()
    ))
}
pub(super) fn set_site(o: &mut NativeProgram, origin: Origin, reg: u8) {
    if let Some(name) = site_name(origin) {
        let s = local(o, &name);
        o.emit(Opcode::Lea64, [s, r64(reg)]);
    } else {
        mov(o, imm(0), r64(reg));
    }
}
pub(super) fn emit(o: &mut NativeProgram, m: &Module, i: &Instruction, origin: Origin, top: bool) {
    let Instruction::DatabaseRun {
        request_offset,
        outcome_offset,
        request_type,
        outcome_type,
    } = i
    else {
        unreachable!()
    };
    let regs = if m.target.is_linux() {
        [7, 6, 2]
    } else {
        [1, 2, 8]
    };
    for (off, r) in [(*request_offset, regs[0]), (*outcome_offset, regs[1])] {
        o.emit(Opcode::Lea64, [address(5, None, off as i128), r64(r)]);
    }
    set_site(o, origin, regs[2]);
    if !top {
        let ready = format!(".Ldb_origin_ready_{}", o.program.entries.len());
        o.emit(Opcode::Test64, [r64(15), r64(15)]);
        jump(o, Opcode::JumpE, &ready);
        mov(o, r64(15), r64(regs[2]));
        o.label(&ready);
    }
    let name = format!("cerune_db_{}_{}_run", request_type.0, outcome_type.0);
    let s = o.symbol(&name, Linkage::Local);
    o.emit(Opcode::Call, [Operand::Symbol(s)]);
}
