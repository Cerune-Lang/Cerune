//! Generate the Native SQLite call sequence for an explicitly selected x86-64 ABI.
#[path = "../../src/codegen/x86_64/database/calls.rs"]
mod calls;
use sashimi_assembler::{
    Target,
    program::{self, Linkage, Program},
};
use std::{error::Error, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [target, output] = args.as_slice() else {
        return Err("usage: sqlite_native_abi <target-triple> <new-directory>".into());
    };
    let mut p = Program::new(match target.to_str() {
        Some("x86_64-pc-windows-msvc") => Target::X86_64PcWindowsMsvc,
        Some("x86_64-unknown-linux-gnu") => Target::X86_64UnknownLinuxGnu,
        _ => return Err("unsupported SQLite probe target".into()),
    });
    calls::append(&mut p, Linkage::Global);
    let object = program::assemble_program(&p)?;
    let asm = program::render_asm(&p)?;
    assert_eq!(object, program::assemble_program(&p)?);
    let output = PathBuf::from(output);
    fs::create_dir(&output)?;
    fs::write(output.join("calls.s"), asm)?;
    fs::write(output.join("calls.o"), object.object)?;
    Ok(())
}
