//! Explicit Linux x86-64 scalar exports. Only selected functions enter the object.
use super::{NativeProgram, Target, data, emit, failure::Reporter, ir::Instruction, machine::*};
use crate::{
    ast, codegen::exports, diagnostic::Diagnostic, ir, mir, modules::Compilation, source::Span,
};
use std::collections::BTreeSet;

pub(super) mod abi;
mod interface;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
    /// Return a scalar directly. Generation fails if an input could trigger a diagnostic.
    Direct,
    /// Append a result pointer and return null or a borrowed diagnostic string.
    Checked,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub target: Target,
    pub abi: Abi,
    pub annotate_origins: bool,
    pub reuse_loads: bool,
    pub ssa: bool,
}
impl Options {
    pub fn new(target: Target, abi: Abi) -> Self {
        Self {
            target,
            abi,
            annotate_origins: false,
            reuse_loads: false,
            ssa: false,
        }
    }
}

#[derive(Debug)]
pub struct Export {
    name: String,
    symbol: String,
    function_id: ir::FunctionId,
    span: Span,
    parameters: Vec<ir::Type>,
    result: ir::Type,
    abi: Abi,
}

impl Export {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn symbol(&self) -> &str {
        &self.symbol
    }
    pub fn function_id(&self) -> ir::FunctionId {
        self.function_id
    }
    pub fn span(&self) -> Span {
        self.span
    }
    pub fn parameters(&self) -> &[ir::Type] {
        &self.parameters
    }
    pub fn result(&self) -> &ir::Type {
        &self.result
    }
    pub(super) fn checked(&self) -> bool {
        self.abi == Abi::Checked
    }
}

#[derive(Debug)]
pub struct Library {
    program: ir::Program,
    exports: Vec<Export>,
    native: NativeProgram,
    options: Options,
}

impl Library {
    /// All checked declarations remain observable here, including unselected functions.
    pub fn program(&self) -> &ir::Program {
        &self.program
    }
    pub fn exports(&self) -> &[Export] {
        &self.exports
    }
    pub fn native_program(&self) -> &NativeProgram {
        &self.native
    }
}

/// Compile entry-module pub functions to one typed program. No linker runs here.
pub fn emit_library(
    compilation: &Compilation,
    selected: &[&str],
    options: Options,
) -> Result<Library, Diagnostic> {
    let (program, exports) = select_exports(compilation, selected, options)?;
    let mir = mir::lower(&program).map_err(|e| e.diagnostic())?;
    let native = if options.ssa {
        let ssa = mir::ssa::construct(&mir).map_err(|e| e.diagnostic())?;
        build_ssa(&ssa, &exports, options)?
    } else {
        build(&super::lower_mir(&mir, options.target)?, &exports, options)?
    };
    Ok(Library {
        program,
        exports,
        native,
        options,
    })
}

/// The two SSA programs include all functions in the compilation. Only the
/// selected exports appear in the native code and the public ABI manifest.
pub struct OptimizedLibrary {
    pub library: Library,
    pub before: mir::ssa::Program,
    pub after: mir::ssa::Optimized,
}

/// Apply one explicitly selected pass. Use `after.record()` for the transformation
/// history and `library.export_manifest()` for the calling convention.
pub fn emit_library_with_pass(
    compilation: &Compilation,
    selected: &[&str],
    options: Options,
    pass: mir::ssa::Pass,
) -> Result<OptimizedLibrary, Diagnostic> {
    if !options.ssa {
        return Err(Diagnostic::without_span(
            "Native library optimization requires ssa=true",
        ));
    }
    let (program, exports) = select_exports(compilation, selected, options)?;
    let mir = mir::lower(&program).map_err(|e| e.diagnostic())?;
    let before = mir::ssa::construct(&mir).map_err(|e| e.diagnostic())?;
    // Export checks include failures discovered during instruction selection.
    // Check before the pass can erase an effect or a potentially failing operation.
    build_ssa(&before, &exports, options)?;
    let after = pass.apply(&before).map_err(|e| e.diagnostic())?;
    let native = build_ssa(after.program(), &exports, options)?;
    let library = Library {
        program,
        exports,
        native,
        options,
    };
    Ok(OptimizedLibrary {
        library,
        before,
        after,
    })
}

fn build_ssa(
    ssa: &mir::ssa::Program,
    exports: &[Export],
    options: Options,
) -> Result<NativeProgram, Diagnostic> {
    let lowered = mir::ssa::lower(ssa).map_err(|e| e.diagnostic())?;
    let module = super::lower_mir(&lowered.program, options.target)?;
    build(&module, exports, options)
}

fn select_exports(
    compilation: &Compilation,
    selected: &[&str],
    options: Options,
) -> Result<(ir::Program, Vec<Export>), Diagnostic> {
    if !options.target.is_linux() {
        return Err(Diagnostic::without_span(
            "Native library exports require x86_64-unknown-linux-gnu",
        ));
    }
    if selected.is_empty() {
        return Err(Diagnostic::without_span(
            "select at least one Native library export",
        ));
    }
    exports::validate_declarations(compilation)?;
    for item in &compilation.program.items {
        if let ast::Item::Statement(s) = item {
            return Err(Diagnostic::new(
                "Native libraries cannot contain top-level execution",
                s.span,
            ));
        }
    }
    for d in compilation.function_declarations() {
        if d.is_entry() && d.name() == "main" {
            return Err(Diagnostic::new(
                "Native libraries cannot declare main",
                d.name_span(),
            ));
        }
        if d.is_entry() && d.is_generic() && selected.contains(&d.name()) {
            return Err(Diagnostic::new(
                "select a non-generic function for Native export",
                d.name_span(),
            ));
        }
    }
    let program = compilation.to_ir()?;
    let mut exports = Vec::new();
    for selected_function in exports::select(compilation, &program, selected) {
        let (declaration, f) = selected_function?;
        let name = declaration.name();
        let span = declaration.name_span();
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(Diagnostic::new(
                "Native export names require ASCII letters, digits or underscores",
                span,
            ));
        }
        if f.external.is_some() || f.lowering.is_some() || f.generic_origin.is_some() {
            return Err(Diagnostic::new(
                "Native exports require a source function with a body",
                span,
            ));
        }
        for p in &f.parameters {
            if p.borrow.is_some() || !mir::ssa::is_scalar(&p.ty) {
                return Err(Diagnostic::new(
                    "Native exports require scalar parameters passed by value",
                    p.span,
                ));
            }
        }
        let result = match &f.return_type {
            ir::ReturnType::Value(ty) if mir::ssa::is_scalar(ty) => ty.clone(),
            _ => {
                return Err(Diagnostic::new(
                    "Native exports require a scalar result",
                    span,
                ));
            }
        };
        let symbol = match options.abi {
            Abi::Direct => format!("cerune_export_{name}"),
            Abi::Checked => format!("cerune_checked_{name}"),
        };
        exports.push(Export {
            name: name.to_owned(),
            symbol,
            span,
            function_id: f.id,
            parameters: f.parameters.iter().map(|p| p.ty.clone()).collect(),
            result,
            abi: options.abi,
        });
    }
    super::check_executor_calls(&program)?;
    Ok((program, exports))
}

fn build(
    module: &super::ir::Module,
    exports: &[Export],
    options: Options,
) -> Result<NativeProgram, Diagnostic> {
    let mut constants = BTreeSet::new();
    for export in exports {
        let f = &module.functions[export.function_id.0];
        for (i, instruction) in f.instructions.iter().enumerate() {
            if !scalar_instruction(instruction) {
                let span = match f.origins[i] {
                    super::ir::Origin::Source { span, .. } => span,
                    _ => export.span,
                };
                return Err(Diagnostic::new(
                    "Native exports require a scalar function without calls, allocation or I/O",
                    span,
                ));
            }
            match instruction {
                Instruction::LoadF32Constant(id) => {
                    constants.insert((32, *id));
                }
                Instruction::LoadF64Constant(id) => {
                    constants.insert((64, *id));
                }
                _ => {}
            }
        }
    }
    let mut output = NativeProgram::new(options.target);
    output.reuse = options.reuse_loads.then(Vec::new);
    data::append_values(
        &mut output.program,
        &[],
        module.float_constants.iter().filter(|c| {
            use super::ir::FloatConstant::*;
            let key = match c {
                F32 { id, .. } => (32, *id),
                F64 { id, .. } => (64, *id),
            };
            constants.contains(&key)
        }),
    );
    let mut reporter = Reporter::new(options.target);
    reporter.return_errors = options.abi == Abi::Checked;
    if reporter.return_errors {
        abi::null_output_message(&mut output);
    }
    output.push(EntryKind::Section(Section::Text));
    for export in exports {
        let f = &module.functions[export.function_id.0];
        emit::emit_function(
            f,
            module,
            options.annotate_origins,
            &mut reporter,
            &mut output,
            Some(export),
        );
        if !export.checked()
            && let Some((_, _, provenance)) = reporter.data.first()
        {
            let span = provenance
                .origins
                .first()
                .and_then(|id| match output.origins()[id.0 as usize].source {
                    super::ir::Origin::Source { span, .. } => Some(span),
                    _ => None,
                })
                .unwrap_or(export.span);
            return Err(Diagnostic::new(
                "this function can fail at runtime, use the checked Native ABI",
                span,
            ));
        }
    }
    reporter.append_data(&mut output);
    if output
        .program()
        .symbols
        .iter()
        .any(|s| s.linkage == Linkage::External)
    {
        return Err(Diagnostic::without_span(
            "Native library exports must be self-contained",
        ));
    }
    Ok(output)
}

// Only compiler-produced, validated LIR reaches this point. New operations require
// a review before a host can invoke them with no runtime state.
fn scalar_instruction(i: &Instruction) -> bool {
    use Instruction::*;
    matches!(
        i,
        ObserveOnly
            | Unreachable
            | CompareU64(_)
            | ConvertNumeric { .. }
            | BitNot { .. }
            | IntegerBinary { .. }
            | CheckIntegerRange { .. }
            | Label { .. }
            | JumpIfZero(_)
            | Jump(_)
            | ResolvedJump { .. }
            | MovI64ImmediateToRax(_)
            | LoadI64FromStack(_)
            | StoreI64ToStack(_)
            | LoadF32FromStack(_)
            | StoreF32ToStack(_)
            | LoadF64FromStack(_)
            | StoreF64ToStack(_)
            | StoreParameter { .. }
            | Return
            | LoadF32Constant(_)
            | LoadF64Constant(_)
            | NegI64
            | TrapIfOverflow(_)
            | NotBool
            | NegF32
            | NegF64
            | MoveRaxToRcx
            | LoadI64ScratchToRax(_)
            | I64Binary(_)
            | CompareI64(_)
            | SignExtendRax
            | TrapIfInvalidI64Division(_)
            | DivideRaxByRcx
            | CopyXmm0ToXmm1F32
            | CopyXmm0ToXmm1F64
            | LoadF32ScratchToXmm0(_)
            | LoadF64ScratchToXmm0(_)
            | F32Binary(_)
            | F64Binary(_)
            | CompareF32(_)
            | CompareF64(_)
    )
}
