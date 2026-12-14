//! Debug Adapter Protocol over the recorded rows. Only the cursor moves.
use crate::editor_wire;
use cerune_lang::runtime::trace::file::{History, Record};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, io};

#[derive(Deserialize)]
struct Request {
    seq: u32,
    #[serde(rename = "type")]
    kind: String,
    command: String,
    #[serde(default)]
    arguments: Value,
}

struct Replay<'a> {
    log: &'a History,
    row: usize,
    breaks: BTreeSet<usize>,
    lines_from_one: bool,
    columns_from_one: bool,
}

fn source() -> Value {
    json!({"name":"events.jsonl","sourceReference":1})
}

impl Replay<'_> {
    fn line(&self, row: usize) -> usize {
        if self.lines_from_one { row } else { row - 1 }
    }

    // The first frame points at the selected event. Each caller points at
    // its call site. The outermost frame represents the top-level program.
    fn frames(&self) -> Vec<(usize, &str)> {
        let mut frames = Vec::new();
        let mut row = self.row;
        for call in self.log.calls_at(row) {
            frames.push((row, call.called_function().unwrap()));
            row = call.sequence();
        }
        frames.push((row, "<entry>"));
        frames
    }

    fn inspect(&mut self, cmd: &str, args: &Value) -> Result<Value, &'static str> {
        match cmd {
            "threads" => Ok(json!({"threads":[{"id":1,"name":"Cerune trace"}]})),
            "source" if args["sourceReference"] == 1 || args["source"]["sourceReference"] == 1 => {
                let mut content = Vec::new();
                for r in self.log.records() {
                    serde_json::to_writer(&mut content, r).map_err(|_| "cannot display event")?;
                    content.push(b'\n');
                }
                Ok(json!({"content":String::from_utf8(content).unwrap(),"mimeType":"text/plain"}))
            }
            "setBreakpoints" => {
                let mut accepted = BTreeSet::new();
                let mut replies = Vec::new();
                let ours = args["source"]["sourceReference"] == 1;
                for bp in args["breakpoints"].as_array().into_iter().flatten() {
                    let line = bp["line"].as_u64().and_then(|n| usize::try_from(n).ok());
                    let row = line.and_then(|n| n.checked_add(usize::from(!self.lines_from_one)));
                    let ok = ours
                        && bp.get("condition").is_none()
                        && bp.get("hitCondition").is_none()
                        && bp.get("logMessage").is_none()
                        && row.is_some_and(|r| self.log.at(r).is_some());
                    if ok {
                        accepted.insert(row.unwrap());
                    }
                    replies.push(json!({"verified":ok,"line":line}));
                }
                if ours {
                    self.breaks = accepted
                }
                Ok(json!({"breakpoints":replies}))
            }
            "setExceptionBreakpoints" => Ok(json!({})),
            "stackTrace" if args["threadId"] == 1 => {
                let frames = self.frames();
                let start = args["startFrame"].as_u64().unwrap_or(0) as usize;
                let count = args["levels"]
                    .as_u64()
                    .filter(|&n| n > 0)
                    .map_or(frames.len(), |n| n as usize);
                let items: Vec<_> = frames
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(count)
                    .map(|(i, (row, name))| {
                        json!({
                            "id": i + 1,
                            "name": name,
                            "line": self.line(*row),
                            "column": usize::from(self.columns_from_one),
                            "source": source()
                        })
                    })
                    .collect();
                Ok(json!({"stackFrames":items,"totalFrames":frames.len()}))
            }
            "scopes" => {
                let i = args["frameId"]
                    .as_u64()
                    .and_then(|n| n.checked_sub(1))
                    .ok_or("missing frame")?;
                let (seq, _) = *self.frames().get(i as usize).ok_or("unknown frame")?;
                Ok(
                    json!({"scopes":[{"name":"Recorded event","variablesReference":seq,"expensive":false}]}),
                )
            }
            "variables" => {
                let row = args["variablesReference"].as_u64().ok_or("missing event")? as usize;
                if !self.frames().iter().any(|(seq, _)| *seq == row) {
                    return Err("event outside current stack");
                }
                let event = serde_json::to_value(self.log.at(row).ok_or("unknown event")?)
                    .map_err(|_| "cannot display event")?;
                let vars: Vec<_> = event
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| json!({"name":k,"value":v.to_string(),"variablesReference":0}))
                    .collect();
                Ok(json!({"variables":vars}))
            }
            _ => Err("unsupported request for this trace"),
        }
    }

    fn advance(&mut self, command: &str) -> Option<&'static str> {
        let forward = matches!(command, "next" | "stepIn" | "continue");
        let step = matches!(command, "next" | "stepIn" | "stepBack");
        loop {
            if forward {
                if self.row == self.log.records().len() {
                    return None;
                }
                self.row += 1;
            } else if self.row > 1 {
                self.row -= 1;
            } else {
                return Some("entry");
            }
            if self.log.at(self.row).and_then(Record::stop_code).is_some() {
                return Some("exception");
            }
            if self.breaks.contains(&self.row) {
                return Some("breakpoint");
            }
            if step || self.row == self.log.records().len() || self.row == 1 {
                return Some("step");
            }
        }
    }
}

#[derive(PartialEq)]
enum Phase {
    Init,
    Attach,
    Configure,
    Inspect,
    End,
}

pub fn serve(log: &History) -> Result<(), String> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut client_seq = 0u64;
    let mut send = |mut value: Value| {
        client_seq += 1;
        value["seq"] = json!(client_seq);
        editor_wire::write(&mut output, &value).map_err(|e| e.to_string())
    };
    let mut state = Phase::Init;
    let mut replay = Replay {
        log,
        row: 1,
        breaks: BTreeSet::new(),
        lines_from_one: true,
        columns_from_one: true,
    };
    while let Some(frame) = editor_wire::read(&mut input).map_err(|e| e.to_string())? {
        let req: Request = serde_json::from_slice(&frame).map_err(|_| "invalid DAP request")?;
        if req.kind != "request" {
            return Err("expected DAP request".into());
        }
        let args = &req.arguments;
        let command = req.command.as_str();
        let mut stop = None;
        let mut initialized = false;
        let mut terminated = false;
        let result = match (&state, command) {
            (_, "disconnect") => Ok(json!({})),
            (Phase::Init, "initialize") => {
                state = Phase::Attach;
                replay.lines_from_one = args["linesStartAt1"] != false;
                replay.columns_from_one = args["columnsStartAt1"] != false;
                Ok(json!({"supportsConfigurationDoneRequest":true,"supportsStepBack":true}))
            }
            (Phase::Attach, "attach") => {
                state = Phase::Configure;
                initialized = true;
                Ok(json!({}))
            }
            (Phase::Configure, "configurationDone") => {
                if log.records().is_empty() {
                    terminated = true;
                } else {
                    state = Phase::Inspect;
                    stop = Some(if log.at(1).and_then(Record::stop_code).is_some() {
                        "exception"
                    } else {
                        "entry"
                    });
                }
                Ok(json!({}))
            }
            (Phase::Inspect, "next" | "stepIn" | "stepBack" | "continue" | "reverseContinue")
                if args["threadId"] == 1 =>
            {
                stop = replay.advance(command);
                terminated = stop.is_none();
                Ok(if command == "continue" {
                    json!({"allThreadsContinued":true})
                } else {
                    json!({})
                })
            }
            (Phase::Configure, "setBreakpoints" | "setExceptionBreakpoints" | "source")
            | (Phase::Inspect, _) => replay.inspect(command, args),
            _ => Err("expected initialize, attach, configurationDone and inspection in order"),
        };
        let mut response = json!({"type":"response","request_seq":req.seq,"command":command,"success":result.is_ok()});
        match result {
            Ok(body) => response["body"] = body,
            Err(msg) => response["message"] = json!(msg),
        }
        send(response)?;
        if command == "disconnect" {
            return Ok(());
        }
        if initialized {
            send(json!({"type":"event","event":"initialized"}))?;
        }
        if terminated {
            state = Phase::End;
            send(json!({"type":"event","event":"terminated"}))?;
        }
        if let Some(reason) = stop {
            let status = log.status().name();
            let summary = log
                .at(replay.row)
                .and_then(Record::stop_code)
                .unwrap_or(reason);
            let detail = format!(
                "{} / {}  {}  ({})",
                replay.row,
                log.records().len(),
                summary,
                status
            );
            send(json!({"type":"event","event":"stopped","body":{
                "threadId":1,"reason":reason,"description":detail,"allThreadsStopped":true
            }}))?;
        }
    }
    Ok(())
}
