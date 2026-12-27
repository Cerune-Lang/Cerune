//! Generate a checked WAT library and its observable representations.
#[path = "../../src/wat_library_cli/files.rs"]
mod files;
use cerune_lang::modules;
use std::{fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        return Err("usage: wat_library source.ceru output-directory export [export ...]".into());
    }
    let compilation = modules::load(std::path::Path::new(&args[0])).map_err(|e| e.render())?;
    let selected = args[2..].iter().map(String::as_str).collect::<Vec<_>>();
    let artifacts =
        files::generate(&compilation, &selected, true).map_err(|e| compilation.render(&e))?;
    let dir = PathBuf::from(&args[1]);
    fs::create_dir_all(&dir)?;
    for (name, contents) in artifacts {
        fs::write(dir.join(name), contents)?;
    }
    Ok(())
}
