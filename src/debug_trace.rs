//! Inspect one recorded execution. No source or host connection is opened here.
mod adapter;
use cerune_lang::runtime::trace::file::History;
use serde_json::json;
use std::{ffi::OsString, fs::File, io};

const USAGE: &str = "usage: cerune debug-trace <trace.jsonl> [--event <number> | --dap]";

pub fn run(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let path = args.next().ok_or(USAGE)?;
    let options = args.collect::<Vec<_>>();
    let selected = match options.as_slice() {
        [] => None,
        [opt] if opt == "--dap" => None,
        [opt, number] if opt == "--event" => Some(
            number
                .to_str()
                .ok_or(USAGE)?
                .parse::<usize>()
                .map_err(|_| USAGE)?,
        ),
        _ => return Err(USAGE.into()),
    };
    let file = File::open(path).map_err(|e| e.to_string())?;
    let log = History::read(file)?;
    if matches!(options.as_slice(),[opt] if opt=="--dap") {
        return adapter::serve(&log);
    }
    let events = log.records();
    let focus = match selected {
        Some(n) => Some(log.at(n).ok_or("event outside the recorded range")?),
        None => events
            .iter()
            .find(|row| row.stop_code().is_some())
            .or_else(|| events.last()),
    };
    let calls = log
        .calls_at(focus.map_or(0, |e| e.sequence()))
        .collect::<Vec<_>>();
    let report = json!({"schema":"cerune-debug-trace-v1","recording":log.status(),"count":events.len(),"event":focus,"calls":calls});
    use io::Write;
    writeln!(io::stdout().lock(), "{report}").map_err(|e| e.to_string())
}
