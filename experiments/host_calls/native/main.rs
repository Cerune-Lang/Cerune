//! Emit a Linux shared-library example. The C caller links either demo.s or demo.o.
use cerune_lang::{
    codegen::x86_64::{
        Target,
        library::{Abi, Options, emit_library},
    },
    modules,
};
use std::{fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [directory] = args.as_slice() else {
        return Err("usage: native_library <new-directory>".into());
    };
    let dir = PathBuf::from(directory);
    let compilation = modules::from_source(include_str!("demo.ceru")).map_err(|e| e.render())?;
    let mut options = Options::new(Target::X86_64UnknownLinuxGnu, Abi::Checked);
    options.annotate_origins = true;
    let library = emit_library(&compilation, &["add", "contrast"], options)
        .map_err(|e| compilation.render(&e))?;
    let program = library.native_program();
    let asm = program.render_asm().map_err(|e| compilation.render(&e))?;
    let artifact = program.assemble().map_err(|e| compilation.render(&e))?;

    fs::create_dir(&dir)?;
    fs::write(dir.join("demo.h"), library.c_header())?;
    fs::write(dir.join("demo.s"), asm)?;
    fs::write(dir.join("demo.o"), artifact.object)?;
    fs::write(dir.join("exports.json"), library.export_manifest())?;
    Ok(())
}
