//! The CLI and the Rust example use the same export selection and file names.
use cerune_lang::{bytecode, codegen::wat, diagnostic::Diagnostic, ir, modules::Compilation};

pub(super) fn generate(
    compilation: &Compilation,
    selected: &[&str],
    include_sources: bool,
) -> Result<Vec<(&'static str, String)>, Diagnostic> {
    let library = wat::emit_library(compilation, selected)?;
    let mut files = vec![
        ("library.wat", library.wat().to_owned()),
        ("exports.json", library.export_manifest()),
        ("library.mjs", library.javascript()),
        ("library.d.mts", library.typescript()),
    ];
    if include_sources {
        let program = library.program();
        let lowered = bytecode::lower(program)?;
        files.extend([
            ("sources.json", compilation.source_manifest()),
            ("source.ceir", ir::text::emit(program)),
            ("source.cebc", bytecode::format_program(&lowered)),
            ("plain.wat", wat::emit_wat(program)?),
        ]);
    }
    Ok(files)
}
