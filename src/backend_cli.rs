//! CLI commands and observation outputs use the same text generators.
use cerune_lang::{
    codegen::{c, llvm, qbe, wat},
    diagnostic::Diagnostic,
    ir,
    runtime::arguments::Limits,
};
use serde::Serialize;
use std::{ffi::OsString, num::NonZeroU32};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Backend {
    C,
    Llvm,
    Qbe,
    Wat,
}

// This order also fixes the order in observation manifests.
pub(crate) const ALL: [(&str, Backend); 4] = [
    ("c", Backend::C),
    ("llvm", Backend::Llvm),
    ("qbe", Backend::Qbe),
    ("wat", Backend::Wat),
];

pub(crate) fn for_command(command: &str) -> Option<Backend> {
    let name = command.strip_prefix("emit-")?;
    ALL.into_iter().find(|(n, _)| *n == name).map(|(_, b)| b)
}

const TRIPLES: &[&str] = &[
    llvm::Target::X86_64UnknownLinuxGnu.triple(),
    llvm::Target::X86_64PcWindowsMsvc.triple(),
];

#[derive(Serialize)]
struct Tool {
    name: &'static str,
    role: &'static str,
    ci_version: Option<&'static str>,
}

#[derive(Serialize)]
struct Entry {
    name: &'static str,
    command: String,
    format: &'static str,
    extension: &'static str,
    implemented: bool,
    can_emit: bool,
    cargo_feature: Option<&'static str>,
    target_option: &'static str,
    targets: &'static [&'static str],
    tools: &'static [Tool],
    link: &'static str,
    run: &'static str,
}

impl Backend {
    pub(crate) fn require(self) -> Result<(), &'static str> {
        if self == Self::Qbe && !qbe::ENABLED {
            return Err(qbe::DISABLED_MESSAGE);
        }
        Ok(())
    }

    fn extension(self) -> &'static str {
        match self {
            Self::C => ".c",
            Self::Llvm => ".ll",
            Self::Qbe => ".ssa",
            Self::Wat => ".wat",
        }
    }

    fn entry(self, name: &'static str) -> Entry {
        // These are example toolchains used after emission. CI pins are not host probes.
        const CC: Tool = Tool {
            name: "cc",
            role: "compile/link",
            ci_version: None,
        };
        const CLANG: Tool = Tool {
            name: "clang",
            role: "compile/link",
            ci_version: None,
        };
        const QBE: Tool = Tool {
            name: "qbe",
            role: "lower",
            ci_version: Some("1.3"),
        };
        const CLANG_ASSEMBLER: Tool = Tool {
            role: "assemble/link",
            ..CLANG
        };
        const WABT: Tool = Tool {
            name: "wat2wasm",
            role: "assemble",
            ci_version: Some("1.0.39"),
        };
        const NODE: Tool = Tool {
            name: "node",
            role: "run",
            ci_version: Some("24"),
        };
        let (format, target_option, tools): (_, _, &'static [Tool]) = match self {
            Self::C => ("C source", "optional", &[CC]),
            Self::Llvm => ("LLVM IR", "required", &[CLANG]),
            Self::Qbe => ("QBE IL", "required", &[QBE, CLANG_ASSEMBLER]),
            Self::Wat => ("WebAssembly text", "none", &[WABT, NODE]),
        };
        let implemented = self.require().is_ok();
        Entry {
            name,
            command: format!("emit-{name}"),
            format,
            extension: self.extension(),
            implemented,
            can_emit: implemented,
            cargo_feature: (self == Self::Qbe).then_some("backend-qbe"),
            target_option,
            targets: if self == Self::Wat {
                &["wasm32"]
            } else {
                TRIPLES
            },
            tools,
            link: if self == Self::Wat {
                "not-applicable"
            } else {
                "unchecked"
            },
            run: "unchecked",
        }
    }

    pub(crate) fn emit(
        self,
        command: &str,
        mut args: impl Iterator<Item = String>,
        string_heap_limit: u64,
        array_heap_limit: u64,
        arguments: Limits,
        calls: NonZeroU32,
    ) -> Result<(), String> {
        self.require()?;
        let input = crate::required_path(args.next(), "missing input file")?;
        let (rest, trace) = crate::parse_flag(args.collect(), "--with-trace")?;
        let (output, target, annotate_origins) = if self == Self::Wat {
            let usage = "cerune emit-wat <file> [--with-trace] [-o <output.wat>]";
            (crate::parse_output_option(&rest, usage)?, None, false)
        } else {
            crate::parse_native_options(&rest, command, self.extension().trim_start_matches('.'))?
        };
        // Validate each target before loading the source. A missing target still
        // uses the generator's original diagnostic after the source checks.
        let target = target.as_deref();
        let unsupported = |backend: &str, value: &str| {
            format!(
                "unsupported {backend} target `{value}`; expected {}",
                TRIPLES.join(" or ")
            )
        };
        let generate = |emit: &dyn Fn(&ir::Program) -> Result<String, Diagnostic>| {
            let source = crate::read_source(&input)?;
            let hir = crate::ir_for(&source, string_heap_limit, array_heap_limit)?;
            let text = crate::render_compilation_result(emit(&hir), &source)?;
            crate::write_or_print(output, text)
        };
        match self {
            Self::C => {
                let target = target
                    .map(|t| c::Target::parse(t).ok_or("unsupported C subprocess target"))
                    .transpose()?;
                generate(&|hir| {
                    if trace {
                        c::emit_c_with_trace(hir, target, calls)
                    } else if let Some(target) = target {
                        c::emit_c_with_target(hir, target, Some(calls))
                    } else {
                        c::emit_c_with_call_limit(hir, calls)
                    }
                })
            }
            Self::Llvm => {
                let target = target
                    .map(|t| llvm::Target::parse(t).ok_or_else(|| unsupported("LLVM", t)))
                    .transpose()?;
                let options = llvm::Options {
                    target,
                    annotate_origins,
                };
                generate(&|hir| {
                    llvm::emit_llvm_for_execution(hir, options, arguments, calls, trace)
                })
            }
            Self::Qbe => {
                let target = target
                    .map(|t| qbe::Target::parse(t).ok_or_else(|| unsupported("QBE", t)))
                    .transpose()?;
                generate(&|hir| qbe::emit_qbe_for_execution(hir, target, arguments, calls, trace))
            }
            Self::Wat => generate(&|hir| wat::emit_wat_for_execution(hir, arguments, calls, trace)),
        }
    }
}

pub(crate) fn list(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let json = match (args.next(), args.next()) {
        (None, None) => false,
        (Some(flag), None) if flag == "--json" => true,
        _ => return Err("usage: cerune backends [--json]".into()),
    };
    let backends = ALL.map(|(name, backend)| backend.entry(name));
    if json {
        let report = serde_json::json!({"schema": "cerune-backends-v1", "backends": backends});
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
        return Ok(());
    }

    println!("Text generators in this build. Use the first column with observe --emit <name>.");
    println!("Generation depends on the source and target. Tools shown are examples from CI.");
    for b in backends {
        println!(
            "{}  {}  implementation={}  emit={}  link={}  run={}",
            b.name,
            b.command,
            if b.implemented { "enabled" } else { "disabled" },
            if b.can_emit { "yes" } else { "no" },
            b.link,
            b.run
        );
        println!(
            "  {} ({})  --target ({})  {}",
            b.format,
            b.extension,
            b.target_option,
            b.targets.join(", ")
        );
        let tools = b
            .tools
            .iter()
            .map(|tool| match tool.ci_version {
                Some(version) => format!("{} {version} ({})", tool.name, tool.role),
                None => format!("{} ({})", tool.name, tool.role),
            })
            .collect::<Vec<_>>();
        println!("  tools={}", tools.join(", "));
        if let Some(feature) = b.cargo_feature {
            println!("  cargo_feature={feature}");
        }
    }
    Ok(())
}
