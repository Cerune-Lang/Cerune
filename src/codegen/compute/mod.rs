//! A named scalar function applied to equally sized, read-only columns.
//! No implicit device selection, mutation of host arrays or execution of main.
mod execute;
mod wgsl;
use crate::{
    ir::{self, Type},
    mir::{
        self,
        ssa::{self, Operand, fold},
    },
    runtime::FailureCode,
};
pub use execute::{Backend, Device, Options, PreparedGpu, Run};
use serde_json::{Value as Json, json};

const WIDTH: usize = 64;
const MAX_LANES: usize = 1 << 20;
const MAX_WORDS: usize = 4 << 20;
type Result<T> = std::result::Result<T, String>;

pub struct Kernel<'a> {
    original: &'a ssa::Program,
    optimized: Option<ssa::Optimized>,
    id: ir::FunctionId,
    inputs: Vec<Type>,
    output: Type,
    shader: wgsl::Shader,
}
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
struct Site {
    instruction: mir::InstructionId,
    source: mir::SourceOrigin,
    code: FailureCode,
}
fn origin(s: mir::SourceOrigin) -> Json {
    json!({"node":s.node_id.0,"source":s.span.source_id().index(),"start":s.span.start(),"end":s.span.end()})
}
impl Site {
    fn report(&self) -> Json {
        json!({"instruction":self.instruction.0,"origin":origin(self.source),"reason":self.code.name()})
    }
}
fn scalar(t: &Type) -> Result<&'static str> {
    match t {
        Type::Bool => Ok("bool"),
        Type::F32 => Ok("f32"),
        Type::Integer(i) if i.bit_width() <= 32 => Ok(if i.is_signed() { "i32" } else { "u32" }),
        _ => Err(format!("unsupported compute type {t:?}")),
    }
}
impl<'a> Kernel<'a> {
    pub fn compile(program: &'a ssa::Program, name: &str, fold_constants: bool) -> Result<Self> {
        Self::compile_with_pass(
            program,
            name,
            fold_constants.then_some(ssa::Pass::ConstFold),
        )
    }

    pub fn compile_with_pass(
        program: &'a ssa::Program,
        name: &str,
        pass: Option<ssa::Pass>,
    ) -> Result<Self> {
        ssa::validate(program).map_err(|e| format!("{e:?}"))?;
        let mut matched = program
            .original
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.name == name && f.external.is_none() && f.lowering.is_none());
        let (index, sig) = matched
            .next()
            .ok_or_else(|| format!("unknown local compute function {name}"))?;
        if matched.next().is_some() {
            return Err(format!("ambiguous compute function {name}"));
        }
        let id = ir::FunctionId(index);
        let ir::ReturnType::Value(output) = &sig.return_type else {
            return Err("compute requires a scalar result".into());
        };
        scalar(output)?;
        let f = &program.functions[index];
        if !(1..=16).contains(&f.parameters.len())
            || f.blocks.len() > 64
            || f.values.len() > 512
            || f.blocks.iter().map(|b| b.instructions.len()).sum::<usize>() > 256
        {
            return Err("compute requires 1..16 parameters, at most 64 blocks, 256 instructions and 512 values".into());
        }
        for v in &f.values {
            scalar(&v.ty)?;
        }
        let inputs = f
            .parameters
            .iter()
            .map(|p| match p {
                Operand::Value(v) => Ok(f.values[v.0].ty.clone()),
                _ => Err("compute requires scalar parameters".to_string()),
            })
            .collect::<Result<_>>()?;
        let optimized = pass
            .map(|p| p.apply(program))
            .transpose()
            .map_err(|e| format!("{e:?}"))?;
        let selected = optimized.as_ref().map_or(program, ssa::Optimized::program);
        let shader = wgsl::emit(&selected.functions[index], id)?;
        Ok(Self {
            original: program,
            optimized,
            id,
            inputs,
            output: output.clone(),
            shader,
        })
    }
    pub fn wgsl(&self) -> &str {
        &self.shader.source
    }
    pub fn folded(&self) -> Option<&fold::Folded> {
        match self.optimized.as_ref() {
            Some(ssa::Optimized::Folded(f)) => Some(f),
            _ => None,
        }
    }
    pub fn optimized(&self) -> Option<&ssa::Optimized> {
        self.optimized.as_ref()
    }
    pub fn manifest(&self) -> Json {
        use mir::text::type_name;
        let sites: Vec<_> = self
            .shader
            .sites
            .iter()
            .enumerate()
            .map(|(i, s)| json!({"tag":i+2,"fault":s.report()}))
            .collect();
        json!({"format":"cerune-compute-v1","function":self.original.original.functions[self.id.0].name,"function_id":self.id.0,
            "pass":self.optimized.as_ref().map(|p|p.pass().name()),
            "inputs":self.inputs.iter().map(type_name).collect::<Vec<_>>(),"output":type_name(&self.output),
            "entry":"compute_main","workgroup_size":WIDTH,"instructions":self.shader.lines,
            "failures":sites})
    }
}
