//! Cerune instruction selection and immutable source mapping for one typed Program.
use super::{ir, machine::*};
use crate::diagnostic::Diagnostic;
use sashimi_assembler::program::{Artifact, OriginId, SymbolId};
use std::collections::HashMap;

/// One LIR operation's source and MIR identity; IDs are local to this Program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub source: ir::Origin,
    pub mir: Option<ir::MirOrigin>,
    pub function: Option<usize>,
    pub instruction: usize,
}

/// ASM and Object are rendered from the same immutable typed instructions.
/// SASHIMI OriginId indexes origins(); it is not a Cerune NodeId.
#[derive(Clone, Debug)]
pub struct NativeProgram {
    pub(super) program: Program,
    symbol_ids: HashMap<String, SymbolId>,
    origins: Vec<Origin>,
    pub(super) reuse: Option<Vec<super::ReusedLoad>>,
    comments: std::collections::BTreeMap<usize, String>,
    preamble: String,
    pub(super) host_call_sites: bool,
    pub(super) trace_rows: Option<crate::codegen::trace::RowTable>,
    provenance: Provenance,
}
impl NativeProgram {
    pub(super) fn new(target: super::Target) -> Self {
        Self {
            program: Program::new(super::machine::target(target)),
            symbol_ids: HashMap::new(),
            origins: vec![],
            reuse: None,
            comments: Default::default(),
            preamble: String::new(),
            trace_rows: None,
            host_call_sites: false,
            provenance: Provenance::synthetic(),
        }
    }
    pub fn program(&self) -> &Program {
        &self.program
    }
    pub fn origins(&self) -> &[Origin] {
        &self.origins
    }
    pub fn assemble(&self) -> Result<Artifact, Diagnostic> {
        sashimi_assembler::program::assemble_program(&self.program).map_err(|e| self.diagnostic(e))
    }
    pub fn render_asm(&self) -> Result<String, Diagnostic> {
        let text = sashimi_assembler::program::render_asm(&self.program)
            .map_err(|e| self.diagnostic(e))?;
        let mut out = self.preamble.clone();
        // Read SASHIMI's entry delimiters only to place Cerune's source comments.
        // No instruction, operand or directive is parsed or used to produce Object.
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# entry ") {
                let id: usize = rest.split_whitespace().next().unwrap().parse().unwrap();
                if let Some(comment) = self.comments.get(&id) {
                    out.push_str(comment);
                }
            } else {
                if !line.starts_with('.') && !line.ends_with(':') {
                    out.push_str("  ");
                }
                out.push_str(line);
                out.push('\n');
            }
        }
        Ok(out)
    }
    fn diagnostic(&self, error: sashimi_assembler::program::ProgramDiagnostic) -> Diagnostic {
        for id in &error.origins {
            if let Some(Origin {
                source: ir::Origin::Source { span, .. },
                ..
            }) = self.origins.get(id.0 as usize)
            {
                return Diagnostic::new(error.to_string(), *span);
            }
        }
        Diagnostic::without_span(error.to_string())
    }
    pub(super) fn source(&mut self, origin: Origin) {
        let synthetic = matches!(origin.source, ir::Origin::Synthetic);
        let id = OriginId(self.origins.len() as u64);
        self.origins.push(origin);
        self.provenance = Provenance {
            origins: vec![id],
            synthetic,
        };
        self.push(EntryKind::Marker);
    }
    pub(super) fn provenance(&self) -> Provenance {
        self.provenance.clone()
    }
    pub(super) fn synthetic(&mut self) {
        self.provenance = Provenance::synthetic();
    }
    pub(super) fn push(&mut self, kind: EntryKind) {
        self.program.push(kind, self.provenance.clone());
    }
    pub(super) fn emit(&mut self, opcode: Opcode, operands: impl Into<Vec<Operand>>) {
        self.push(EntryKind::Instruction(Instruction::new(opcode, operands)));
    }
    pub(super) fn symbol(&mut self, name: &str, linkage: Linkage) -> SymbolId {
        // Runtime fragments may append declarations directly to the typed Program.
        // Index each new declaration once, keeping its original SymbolId.
        for index in self.symbol_ids.len()..self.program.symbols.len() {
            let symbol = &self.program.symbols[index];
            let previous = self.symbol_ids.insert(symbol.name.clone(), SymbolId(index));
            assert!(previous.is_none(), "duplicate symbol {}", symbol.name);
        }
        if let Some(&id) = self.symbol_ids.get(name) {
            assert_eq!(
                self.program.symbols[id.0].linkage, linkage,
                "conflicting linkage for {name}"
            );
            return id;
        }
        self.program.declare(name, linkage)
    }
    /// A callback needs the address itself. A FILE * variable needs one further load.
    pub(super) fn load_external_address(&mut self, name: &str, dst: u8) {
        let symbol = self.symbol(name, Linkage::External);
        match self.program.target {
            sashimi_assembler::Target::X86_64UnknownLinuxGnu => {
                self.emit(Opcode::Mov64, [Operand::GotPcRelative(symbol), r64(dst)]);
            }
            sashimi_assembler::Target::X86_64PcWindowsMsvc => {
                self.emit(Opcode::Lea64, [Operand::RipRelative(symbol), r64(dst)]);
            }
        }
    }
    pub(super) fn load_external_pointer(&mut self, name: &str, dst: u8) {
        self.load_external_address(name, dst);
        self.emit(Opcode::Mov64, [memory(dst, None, 0), r64(dst)]);
    }
    pub(super) fn rename_symbol(&mut self, from: &str, to: &str, linkage: Linkage) {
        if let Some(symbol) = self
            .program
            .symbols
            .iter_mut()
            .find(|s| s.name == from && s.linkage == linkage)
        {
            symbol.name = to.to_owned();
            if let Some(id) = self.symbol_ids.remove(from) {
                self.symbol_ids.insert(to.to_owned(), id);
            }
        }
    }
    pub(super) fn label(&mut self, name: &str) {
        let s = self.symbol(name, Linkage::Local);
        self.push(EntryKind::Label(s));
    }
    pub(super) fn global_label(&mut self, name: &str) {
        let s = self.symbol(name, Linkage::Global);
        self.push(EntryKind::Label(s));
    }
    pub(super) fn comment(&mut self, text: &str) {
        if self.program.entries.is_empty() {
            self.preamble.push_str(&format!("# {text}\n"));
            return;
        }
        self.comments
            .insert(self.program.entries.len(), format!("# {text}\n"));
        self.push(EntryKind::Marker);
    }
}

pub(super) fn xmm(n: usize) -> Operand {
    Register::xmm(n.try_into().expect("XMM number"))
        .expect("XMM register")
        .into()
}
pub(super) fn address(base: u8, index: Option<(u8, Scale)>, displacement: i128) -> Operand {
    Memory::new(
        Register::gpr(base, Width::Qword).expect("base"),
        index.map(|(n, s)| (Register::gpr(n, Width::Qword).expect("index"), s)),
        displacement.try_into().expect("validated LIR displacement"),
    )
    .expect("LIR address")
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn symbol_lookup_tracks_runtime_declarations_and_trace_renames() {
        let mut out = NativeProgram::new(super::super::Target::X86_64UnknownLinuxGnu);
        let external = out.program.declare("_Exit", Linkage::External);
        let entry = out.symbol("main", Linkage::Global);
        let helper = out.program.declare("helper", Linkage::Local);
        assert_eq!(out.symbol("helper", Linkage::Local), helper);
        out.rename_symbol("_Exit", "trace_exit", Linkage::External);
        out.rename_symbol("main", "trace_program", Linkage::Global);
        assert_eq!(out.symbol("trace_exit", Linkage::External), external);
        assert_eq!(out.symbol("trace_program", Linkage::Global), entry);
        assert_eq!(out.symbol("main", Linkage::Global), SymbolId(3));
    }

    #[test]
    fn encoding_failure_uses_the_source_span_not_a_machine_entry_number() {
        let hir = crate::compile_to_ir("print(7);").unwrap();
        let mir = crate::mir::lower(&hir).unwrap();
        let lir =
            super::super::lower_mir(&mir, super::super::Target::X86_64UnknownLinuxGnu).unwrap();
        let mut program = super::super::build_program_from_lir(&lir, false).unwrap();
        let entry = program
            .program
            .entries
            .iter_mut()
            .find(|e| !e.provenance.synthetic && matches!(e.kind, EntryKind::Instruction(_)))
            .unwrap();
        let id = entry.provenance.origins[0];
        entry.kind = EntryKind::Instruction(Instruction::new(Opcode::Mov64, [r32(0), r64(1)]));
        let ir::Origin::Source { span, .. } = program.origins[id.0 as usize].source else {
            panic!("source");
        };
        let error = program.assemble().unwrap_err();
        assert_eq!(error.primary_span(), Some(span));
        assert_eq!(program.render_asm().unwrap_err(), error);
    }
}
