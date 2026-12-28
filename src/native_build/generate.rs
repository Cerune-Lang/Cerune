//! Produce the object and observations, without invoking a linker.
use super::json;
use cerune_lang::{
    codegen::x86_64::{self as native, Target},
    ir, mir,
    modules::Compilation,
    runtime::arguments::Limits,
};
use sashimi_assembler::program::{Artifact, Entry, EntryKind, Linkage, Program};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

pub(super) struct Generated {
    pub files: Files,
    pub clock: bool,
    pub file_connection: serde_json::Value,
}

// Keep the typed instructions and object until we can open the destination.
// Rendering both as complete strings would cost over 1 GiB for Ribuné.
pub(super) struct Files {
    stages: Vec<(&'static str, Vec<u8>)>,
    program: native::NativeProgram,
    artifact: Artifact,
    pub(super) runtime: Vec<u8>,
    index: String,
    sources: Option<String>,
}

impl Files {
    pub(super) fn write(
        self,
        output: &Path,
        archives: Vec<(&'static str, Vec<u8>)>,
    ) -> io::Result<Vec<&'static str>> {
        let mut names = Vec::new();
        let mut create = |name: &'static str| {
            names.push(name);
            File::create_new(output.join(name))
        };
        for (name, bytes) in self.stages {
            create(name)?.write_all(&bytes)?;
        }
        write_listings(&self.program, &self.artifact, &mut create)?;
        create("runtime.json")?.write_all(&self.runtime)?;
        create("source-index.json")?.write_all(self.index.as_bytes())?;
        if let Some(sources) = self.sources {
            create("sources.json")?.write_all(sources.as_bytes())?;
        }
        create("program.o")?.write_all(&self.artifact.object)?;
        for (name, bytes) in archives {
            create(name)?.write_all(&bytes)?;
        }
        Ok(names)
    }
}

pub(crate) fn write_listings(
    program: &native::NativeProgram,
    artifact: &Artifact,
    mut create: impl FnMut(&'static str) -> io::Result<File>,
) -> io::Result<()> {
    buffered(create("program.machine.txt")?, |out| {
        write_machine(out, program.program())
    })?;
    buffered(create("program.object-map.txt")?, |out| {
        write_object_map(out, artifact)
    })?;
    buffered(create("program.origins.json")?, |out| {
        write_origins(out, program.origins())
    })
}

fn buffered<W: Write>(
    sink: W,
    emit: impl FnOnce(&mut BufWriter<W>) -> io::Result<()>,
) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(64 * 1024, sink);
    emit(&mut out)?;
    out.flush()
}

// Keep each record together so a reader can follow an instruction and its
// origins on the same line. Stream the slices, including large literals.
fn write_rows(out: &mut impl Write, indent: &str, rows: &[impl std::fmt::Debug]) -> io::Result<()> {
    for row in rows {
        writeln!(out, "{indent}{row:?},")?;
    }
    Ok(())
}

fn write_machine(out: &mut impl Write, program: &Program) -> io::Result<()> {
    let Program {
        target,
        symbols,
        entries,
    } = program;
    writeln!(out, "Program {{\n    target: {target:?},\n    symbols: [")?;
    write_rows(out, "        ", symbols)?;
    writeln!(out, "    ],\n    entries: [")?;
    const BYTES_PER_LINE: usize = 16;
    for entry in entries {
        let Entry { kind, provenance } = entry;
        if let EntryKind::Data(bytes) = kind
            && bytes.len() > BYTES_PER_LINE
        {
            writeln!(out, "        Entry {{ kind: Data([")?;
            for chunk in bytes.chunks(BYTES_PER_LINE) {
                write!(out, "            {}", chunk[0])?;
                for byte in &chunk[1..] {
                    write!(out, ", {byte}")?;
                }
                writeln!(out, ",")?;
            }
            writeln!(out, "        ]), provenance: {provenance:?} }},")?;
        } else {
            writeln!(out, "        {entry:?},")?;
        }
    }
    writeln!(out, "    ],\n}}")
}

fn write_object_map(out: &mut impl Write, artifact: &Artifact) -> io::Result<()> {
    // Object offsets are not linked virtual addresses.
    writeln!(
        out,
        "cerune-object-map-v1\npositions: object-section-offsets\nentries: ["
    )?;
    write_rows(out, "    ", &artifact.entries)?;
    writeln!(out, "]\nsymbols: [")?;
    write_rows(out, "    ", &artifact.symbols)?;
    writeln!(out, "]\nreferences: [")?;
    write_rows(out, "    ", &artifact.references)?;
    writeln!(out, "]")
}

fn write_origins(out: &mut impl Write, origins: &[native::NativeOrigin]) -> io::Result<()> {
    out.write_all(br#"{"schema":"cerune-native-origins-v1","origins":["#)?;
    for (id, origin) in origins.iter().enumerate() {
        if id > 0 {
            out.write_all(b",")?;
        }
        write!(out, "{{\"id\":{id},\"source\":")?;
        match origin.source {
            native::ir::Origin::Synthetic => out.write_all(b"null")?,
            native::ir::Origin::Source { node_id, span } => write!(
                out,
                "{{\"node\":{},\"file\":{},\"start\":{},\"end\":{}}}",
                node_id.0,
                span.source_id().index(),
                span.start(),
                span.end()
            )?,
        }
        write!(
            out,
            ",\"mir\":{},\"function\":",
            json(&format!("{:?}", origin.mir))
        )?;
        match origin.function {
            Some(index) => write!(out, "{index}")?,
            None => out.write_all(b"null")?,
        }
        write!(out, ",\"lir_instruction\":{}}}", origin.instruction)?;
    }
    out.write_all(b"]}\n")
}

pub(super) fn prepare(
    source: &Compilation,
    hir: &ir::Program,
    target: Target,
    mode: crate::SsaMode,
    sources: bool,
    limits: Limits,
    call_depth_limit: std::num::NonZeroU32,
) -> Result<Generated, String> {
    let mut stages = Vec::new();
    let mut text = |name, value: String| stages.push((name, value.into_bytes()));
    text("program.ceir", ir::text::emit(hir));
    let baseline = mir::lower(hir).map_err(|e| source.render(&e.diagnostic()))?;
    text("program.mir.txt", mir::text::emit(&baseline));
    let lowered;
    let selected = if mode.enabled() {
        let ssa = mir::ssa::construct(&baseline).map_err(|e| source.render(&e.diagnostic()))?;
        text(
            "program.ssa.txt",
            mir::ssa::text::emit(&ssa).map_err(|e| source.render(&e.diagnostic()))?,
        );
        text(
            "program.ssa-map.txt",
            mir::ssa::mapping::emit(&ssa).map_err(|e| source.render(&e.diagnostic()))?,
        );
        let ssa = if let Some(pass) = mode.pass() {
            let optimized = pass
                .apply(&ssa)
                .map_err(|e| source.render(&e.diagnostic()))?;
            for (name, contents) in crate::ssa_cli::artifacts(&optimized, source)? {
                text(name, contents);
            }
            optimized.into_program()
        } else {
            ssa
        };
        lowered = mir::ssa::lower(&ssa).map_err(|e| source.render(&e.diagnostic()))?;
        text(
            "program.ssa-lowered.mir.txt",
            if let Some(pass) = mode.pass() {
                mir::text::emit_optimized(&lowered.program, pass)
            } else {
                mir::text::emit(&lowered.program)
            },
        );
        text("program.ssa-lowered-map.txt", lowered.mapping.clone());
        &lowered.program
    } else {
        &baseline
    };
    let lir = native::lower_mir_with_runtime_limits(selected, target, limits, call_depth_limit)
        .map_err(|e| source.render(&e))?;
    text(
        "program.lir.txt",
        native::lir::emit(&lir).map_err(|e| source.render(&e))?,
    );
    let file_connection = super::file_connection::record(target, lir.uses_file_io());
    let program = native::build_program_from_lir(&lir, true).map_err(|e| source.render(&e))?;
    text(
        "program.origins.s",
        program.render_asm().map_err(|e| source.render(&e))?,
    );
    let artifact = program.assemble().map_err(|e| source.render(&e))?;
    let externals = program
        .program()
        .symbols
        .iter()
        .filter(|s| s.linkage == Linkage::External)
        .map(|s| json(&s.name))
        .collect::<Vec<_>>()
        .join(",");
    let runtime = format!(
        "{{\"schema\":\"cerune-native-runtime-v1\",\"policy\":\"target-system-runtime\",\"target\":{},\"external_symbols\":[{externals}],\"cerune_runtime\":\"in-object\",\"system_libraries_bundled\":false,\"requirements\":{},\"file_connection\":{}}}\n",
        json(target.triple()),
        json(match target {
            Target::X86_64UnknownLinuxGnu =>
                "x86-64 Linux with the glibc, libm and ELF loader required by the selected Clang toolchain; no minimum glibc version or cross-system portability is promised",
            Target::X86_64PcWindowsMsvc =>
                "x64 Windows with Win32 APIs and the MSVC/UCRT runtime selected by the Clang toolchain; no runtime redistributables are bundled",
        }),
        file_connection
    ).into_bytes();
    let index = source
        .sources
        .files()
        .map(|file| {
            format!(
                "{{\"id\":{},\"name\":{},\"utf8_bytes\":{},\"kind\":{}}}",
                if source.modular { file.id().index() } else { 0 },
                json(file.name()),
                file.text().len(),
                match file.kind() {
                    cerune_lang::source::SourceKind::User => json("user"),
                    cerune_lang::source::SourceKind::Standard {
                        identifier,
                        version,
                    } => format!("{{\"module\":{},\"version\":{version}}}", json(identifier)),
                }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let index = format!("{{\"schema\":\"cerune-source-index-v1\",\"files\":[{index}]}}\n");
    let sources = sources.then(|| source.source_manifest());
    let clock = program
        .program()
        .symbols
        .iter()
        .any(|s| s.linkage == Linkage::External && s.name == "cerune_clock_v1_read");
    Ok(Generated {
        clock,
        files: Files {
            stages,
            program,
            artifact,
            runtime,
            index,
            sources,
        },
        file_connection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_wraps_after_sixteen_bytes_and_keeps_one_origin_list() {
        use sashimi_assembler::program::{OriginId, Provenance};

        let mut program = Program::new(sashimi_assembler::Target::X86_64UnknownLinuxGnu);
        let provenance = Provenance {
            origins: vec![OriginId(7), OriginId(9)],
            synthetic: true,
        };
        let literal = "星星星星星星星星星星\0\r\n".as_bytes();
        for bytes in [&b""[..], b"0123456789abcdef", literal] {
            program.push(EntryKind::Data(bytes.to_vec()), provenance.clone());
        }
        let mut bytes = Vec::new();
        write_machine(&mut bytes, &program).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let mut lines = text
            .lines()
            .skip_while(|line| *line != "    entries: [")
            .skip(1);
        for entry in &program.entries[..2] {
            assert_eq!(lines.next().unwrap(), format!("        {entry:?},"));
        }
        assert_eq!(lines.next(), Some("        Entry { kind: Data(["));
        for chunk in literal.chunks(16) {
            let values = lines
                .next()
                .unwrap()
                .trim()
                .strip_suffix(',')
                .unwrap()
                .split(", ")
                .map(|n| n.parse::<u8>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(values, chunk);
        }
        assert_eq!(
            lines.next().unwrap(),
            format!("        ]), provenance: {provenance:?} }},")
        );
        assert_eq!(lines.next(), Some("    ],"));
    }

    #[test]
    fn origin_records_preserve_source_fields_nulls_and_separators() {
        let mut bytes = Vec::new();
        write_origins(&mut bytes, &[]).unwrap();
        assert_eq!(
            bytes,
            b"{\"schema\":\"cerune-native-origins-v1\",\"origins\":[]}\n"
        );
        bytes.clear();
        let origins = [
            native::NativeOrigin {
                source: native::ir::Origin::Synthetic,
                mir: None,
                function: None,
                instruction: 0,
            },
            native::NativeOrigin {
                source: native::ir::Origin::Source {
                    node_id: ir::NodeId(7),
                    span: cerune_lang::source::Span::in_source(
                        cerune_lang::source::SourceId::from_index(2),
                        51,
                        54,
                    ),
                },
                mir: None,
                function: Some(3),
                instruction: 11,
            },
        ];
        buffered(&mut bytes, |out| write_origins(out, &origins)).unwrap();
        let expected = concat!(
            r#"{"schema":"cerune-native-origins-v1","origins":["#,
            r#"{"id":0,"source":null,"mir":"None","function":null,"lir_instruction":0},"#,
            r#"{"id":1,"source":{"node":7,"file":2,"start":51,"end":54},"mir":"None","function":3,"lir_instruction":11}]}"#,
            "\n"
        );
        assert_eq!(bytes, expected.as_bytes());
    }

    #[test]
    fn final_buffer_write_failure_is_reported() {
        // The record fits in the buffer, but only four bytes fit in the destination.
        let mut short = [0; 4];
        let err = buffered(&mut short[..], |out| write_origins(out, &[])).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WriteZero);
        assert_eq!(&short, b"{\"sc");
    }
}
