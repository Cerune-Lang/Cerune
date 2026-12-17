//! Explicit source and digest inputs for programs launched through a pipe.
use cerune_lang::modules::{self, Compilation};
use sha2::{Digest, Sha256};
use std::io::{self, IsTerminal, Read};

pub(super) fn stream() -> Result<io::Stdin, String> {
    let input = io::stdin();
    if input.is_terminal() {
        return Err("redirect a pipe or file to stdin".into());
    }
    Ok(input)
}

pub fn source() -> Result<Compilation, String> {
    const MAX: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    stream()?
        .lock()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read --source-stdin")?;
    if bytes.len() as u64 > MAX {
        return Err("--source-stdin exceeds 1 MiB".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "--source-stdin expects UTF-8")?;
    modules::from_source(text).map_err(|e| e.render())
}

pub fn digest(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 32768];
    let mut input: Box<dyn Read> = match (args.next().as_deref(), args.next()) {
        (Some("--stdin"), None) => Box::new(stream()?.lock()),
        (Some("--compiler"), None) => Box::new(
            std::env::current_exe()
                .and_then(std::fs::File::open)
                .map_err(|_| "cannot read compiler file")?,
        ),
        _ => return Err("usage: cerune digest (--stdin | --compiler)".into()),
    };
    loop {
        let n = input
            .read(&mut buffer)
            .map_err(|_| "cannot read digest input")?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    println!("{hex}");
    Ok(())
}
