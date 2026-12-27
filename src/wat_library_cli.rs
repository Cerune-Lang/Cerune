use crate::{observation_bundle, read_source, render_compilation_result};
use std::path::Path;

mod files;

const USAGE: &str = "usage: cerune emit-wat-library <file> --export <name> [--export <name> ...] [--include-sources] -o <new-directory>";

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let mut args = args.iter().map(String::as_str);
    let value = |s: &&str| !s.is_empty() && !s.starts_with('-');
    let input = args.next().filter(value).ok_or(USAGE)?;
    let mut exports = Vec::new();
    let mut include_sources = false;
    let mut output = None;
    while let Some(flag) = args.next() {
        match flag {
            "--export" => exports.push(args.next().filter(value).ok_or(USAGE)?),
            "--include-sources" if !include_sources => include_sources = true,
            "-o" if output.is_none() => output = Some(args.next().filter(value).ok_or(USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    let directory = output.ok_or(USAGE)?;
    if exports.is_empty() {
        return Err(USAGE.into());
    }
    let source = read_source(Path::new(input))?;
    let artifacts =
        render_compilation_result(files::generate(&source, &exports, include_sources), &source)?;
    observation_bundle::write_new_directory(Path::new(directory), &artifacts)
}
