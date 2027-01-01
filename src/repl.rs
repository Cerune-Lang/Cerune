//! Each submission is one standalone program. Keeping all lines up to an
//! explicit command lets the file parser decide which if owns an else.
pub(super) mod syntax;

use cerune_lang::{
    ir_executor, lexer, modules,
    project::Syntax,
    runtime::{arguments::Arguments, input::Input, output::Output},
};
use std::io::{self, BufRead, IsTerminal, Read, Write};

const MAX_BYTES: usize = 1024 * 1024;

pub(super) fn run(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<(), String> {
    if let Some(arg) = args.next() {
        if arg == "syntax" {
            return syntax::command(args);
        }
        return Err(format!("usage: cerune repl\n       {}", syntax::USAGE));
    }
    let profile = syntax::load()?;
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut output = Output::new(super::program_output::stdout());
    let mut source = String::new();
    let mut line = String::new();
    let mut failed = false;
    if interactive {
        eprintln!("Enter a program. Use :run to execute it, :reset to clear it, or :quit to exit.");
    }
    loop {
        if interactive {
            eprint!(
                "{}",
                if source.is_empty() {
                    "cerune> "
                } else {
                    "... "
                }
            );
        }
        line.clear();
        let size = (&mut input)
            .take(MAX_BYTES as u64 + 1)
            .read_line(&mut line)
            .map_err(|_| "cannot read UTF-8 REPL input")?;
        let eof = size == 0;
        let command = line.trim();
        if size > MAX_BYTES {
            return Err("REPL program exceeds 1 MiB".into());
        }
        if !eof && (!matches!(command, ":run" | ":quit" | ":reset") || in_comment(&source)) {
            if source.len() + size > MAX_BYTES {
                return Err("REPL program exceeds 1 MiB".into());
            }
            source.push_str(&line);
            continue;
        }
        if command == ":quit" {
            break;
        }
        if command != ":reset" && !source.trim().is_empty() {
            if let Err(message) = execute(&source, profile, &mut output) {
                failed = true;
                eprintln!("cerune: {message}");
            }
            output.flush().map_err(|e| e.to_string())?;
        }
        source.clear();
        if eof {
            break;
        }
    }
    if failed && !interactive {
        return Err("one or more REPL programs failed".into());
    }
    Ok(())
}

// A command on its own line can be part of a nested block comment.
// The lexer points to the opening slash while the comment is incomplete.
fn in_comment(source: &str) -> bool {
    lexer::lex(source).is_err_and(|error| {
        error
            .primary_span()
            .is_some_and(|at| source.get(at.start()..at.end()) == Some("/*"))
    })
}

fn execute(text: &str, profile: Syntax, output: &mut Output<impl Write>) -> Result<(), String> {
    let source = modules::from_repl_source(text, profile).map_err(|e| e.render())?;
    let ir = source.to_ir().map_err(|e| source.render(&e))?;
    let args = Arguments::capture(&[], Default::default()).map_err(|e| e.to_string())?;
    ir_executor::run_with_io_arguments_and_call_limit(
        &ir,
        &mut Input::<io::Empty>::exhausted(),
        output,
        &args,
        super::call_depth_cli::DEFAULT,
    )
    .map_err(|e| source.render(&e.diagnostic()))
}
