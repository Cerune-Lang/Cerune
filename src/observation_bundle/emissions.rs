//! Save additional outputs one backend at a time. The source has already been
//! checked, and assembly and object code follow the chosen Native transformations.
use crate::backend_cli::{self, Backend};
use cerune_lang::{
    bytecode::{self, BytecodeProgram, InstructionOrigin},
    codegen::{c, llvm, qbe, wat, x86_64},
    ir,
    modules::Compilation,
    runtime::arguments::Limits,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, BufWriter, Write},
    num::NonZeroU32,
};

pub(super) type Create<'a> = dyn FnMut(&str) -> io::Result<File> + 'a;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Output {
    Bytecode,
    Text(Backend),
    Asm,
    Obj,
    ObjOrigins,
}

fn registered_outputs() -> impl Iterator<Item = (&'static str, Output)> {
    std::iter::once(("bytecode", Output::Bytecode))
        .chain(backend_cli::ALL.map(|(name, backend)| (name, Output::Text(backend))))
        .chain([
            ("asm", Output::Asm),
            ("obj", Output::Obj),
            ("obj-origins", Output::ObjOrigins),
        ])
}

pub(crate) fn names() -> String {
    registered_outputs()
        .map(|(name, _)| name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn parse(args: Vec<String>) -> Result<(Vec<String>, BTreeSet<Output>), String> {
    let mut selected = BTreeSet::new();
    let mut rest = Vec::new();
    let mut input_seen = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--string-heap-limit" | "--array-heap-limit" | "--call-depth-limit" => {
                rest.push(arg);
                rest.extend(args.next());
            }
            _ if !input_seen => {
                input_seen = true;
                rest.push(arg);
            }
            "--emit" => {
                let name = args.next().ok_or("missing name after --emit")?;
                let Some((_, output)) = registered_outputs().find(|(n, _)| *n == name) else {
                    return Err(format!("unknown --emit {name}; expected {}", names()));
                };
                if let Output::Text(backend) = output {
                    backend
                        .require()
                        .map_err(|e| format!("--emit {name}: {e}"))?;
                }
                if !selected.insert(output) {
                    return Err(format!("duplicate --emit {name}"));
                }
            }
            "-o" | "--output" | "--target" | "--pass" => {
                rest.push(arg);
                rest.extend(args.next());
            }
            _ => rest.push(arg),
        }
    }
    Ok((rest, selected))
}

// All three forms claim program.o. Resolve conflicts before reading the source.
pub(crate) fn validate_object(outputs: &BTreeSet<Output>, full: bool) -> Result<(), String> {
    let plain = outputs.contains(&Output::Obj);
    let annotated = outputs.contains(&Output::ObjOrigins);
    if (plain && annotated) || (full && (plain || annotated)) {
        return Err("choose at most one of --object, --emit obj, --emit obj-origins".into());
    }
    Ok(())
}

pub(super) struct Selection<'a> {
    pub source: &'a Compilation,
    pub hir: &'a ir::Program,
    pub target: x86_64::Target,
    pub call_depth_limit: NonZeroU32,
    pub plain_assembly: Option<String>,
    pub object_bytes: Option<Vec<u8>>,
}

impl Selection<'_> {
    pub fn save(
        mut self,
        outputs: &BTreeSet<Output>,
        base: &str,
        assembly_key: &str,
        create: &mut Create<'_>,
    ) -> Result<String, String> {
        let mut m: serde_json::Value = serde_json::from_str(base).map_err(|e| e.to_string())?;
        if m.get("artifact_inputs").is_none() {
            m["artifact_inputs"] = json!({"hir":"sources", "mir":"hir", "assembly":"mir"});
        }
        let assembly_input = m["artifact_inputs"][assembly_key]
            .as_str()
            .ok_or("missing assembly input")?
            .to_owned();
        let limits = Limits::default();
        let calls = self.call_depth_limit;
        m["schema"] = json!("cerune-observation-v11");
        m["argument_count_limit"] = json!(limits.max_count);
        m["argument_byte_limit"] = json!(limits.max_bytes);
        let mut names = Vec::new();
        for (name, output) in registered_outputs() {
            if !outputs.contains(&output) {
                continue;
            }
            names.push(name);
            let diagnostic = |e| format!("--emit {name}: {}", self.source.render(&e));
            let mut save =
                |key: &str, file: &str, input: &str, bytes: &[u8]| -> Result<(), String> {
                    create(file)
                        .and_then(|mut f| f.write_all(bytes))
                        .map_err(|e| format!("failed to write {file}: {e}"))?;
                    m["artifacts"][key] = json!(file);
                    m["artifact_inputs"][key] = json!(input);
                    Ok(())
                };
            match output {
                Output::Bytecode => {
                    let program = bytecode::lower(self.hir).map_err(diagnostic)?;
                    save(
                        "bytecode",
                        "program.cebc",
                        "hir",
                        bytecode::format_program(&program).as_bytes(),
                    )?;
                    let file = "program.bytecode-map.json";
                    create(file)
                        .and_then(|f| write_bytecode_map(f, &program))
                        .map_err(|e| format!("failed to write {file}: {e}"))?;
                    m["artifacts"]["bytecode_map"] = json!(file);
                    m["artifact_inputs"]["bytecode_map"] = json!("bytecode");
                }
                Output::Text(Backend::C) => {
                    let text = c::emit_c_with_target(self.hir, self.target, Some(calls))
                        .map_err(diagnostic)?;
                    save("c", "program.c", "hir", text.as_bytes())?;
                }
                Output::Text(Backend::Llvm) => {
                    let target = llvm::Target::parse(self.target.triple())
                        .ok_or("unsupported LLVM target")?;
                    let (plain, annotated) = llvm::emit_llvm_pair(self.hir, target, limits, calls)
                        .map_err(diagnostic)?;
                    save("llvm", "program.ll", "hir", plain.as_bytes())?;
                    save(
                        "llvm_origins",
                        "program.origins.ll",
                        "hir",
                        annotated.as_bytes(),
                    )?;
                }
                Output::Text(Backend::Qbe) => {
                    let target =
                        qbe::Target::parse(self.target.triple()).ok_or("unsupported QBE target")?;
                    let text =
                        qbe::emit_qbe_with_runtime_limits(self.hir, Some(target), limits, calls)
                            .map_err(diagnostic)?;
                    save("qbe", "program.qbe.ssa", "hir", text.as_bytes())?;
                }
                Output::Text(Backend::Wat) => {
                    let text = wat::emit_wat_with_runtime_limits(self.hir, limits, calls)
                        .map_err(diagnostic)?;
                    save("wat", "program.wat", "hir", text.as_bytes())?;
                }
                Output::Asm => {
                    let text = self.plain_assembly.take().ok_or("missing plain assembly")?;
                    save(
                        "plain_assembly",
                        "program.s",
                        &assembly_input,
                        text.as_bytes(),
                    )?;
                }
                Output::Obj | Output::ObjOrigins => {
                    let bytes = self.object_bytes.as_deref().ok_or("missing object bytes")?;
                    save("object", "program.o", &assembly_input, bytes)?;
                    // Only link a listing produced from these exact instructions.
                    if output == Output::ObjOrigins {
                        m["object_assembly"] = json!(assembly_key);
                    } else if outputs.contains(&Output::Asm) {
                        m["object_assembly"] = json!("plain_assembly");
                    }
                }
            }
        }
        m["emissions"] = json!(names);
        serde_json::to_string_pretty(&m)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    }
}

// PCs start at zero in every function, including the top-level entry.
// Stream the mapping so a large program never needs a second copy of all rows.
fn write_bytecode_map(file: File, program: &BytecodeProgram) -> io::Result<()> {
    let mut out = BufWriter::new(file);
    out.write_all(br#"{"schema":"cerune-bytecode-map-v1","instructions":["#)?;
    let mut first = true;
    let functions = program
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| (Some(i), &f.instructions))
        .chain([(None, &program.instructions)]);
    for (function, body) in functions {
        for (pc, instruction) in body.iter().enumerate() {
            if !first {
                out.write_all(b",")?;
            }
            first = false;
            let source = match instruction.origin {
                InstructionOrigin::Synthetic => serde_json::Value::Null,
                InstructionOrigin::Source { node_id, span } => json!({
                    "node":node_id.0,"file":span.source_id().index(),
                    "start":span.start(),"end":span.end()
                }),
            };
            serde_json::to_writer(
                &mut out,
                &json!({
                    "function":function, "pc":pc, "source":source,
                    "if_condition":instruction.if_condition.map(|n|n.0)
                }),
            )?;
        }
    }
    out.write_all(b"]}\n")?;
    out.flush()
}
