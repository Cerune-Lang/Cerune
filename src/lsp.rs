//! A local language server for the editor's current, possibly unsaved, documents.
mod document;
mod navigation;
#[cfg(any(unix, windows))]
mod project;

use crate::editor_wire as wire;

use cerune_lang::modules::LoadLimits;
use document::Document;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io};

#[cfg(any(unix, windows))]
pub fn run_project(args: &[String]) -> Result<(), String> {
    project::start(args)
}

pub fn run() -> Result<(), String> {
    serve(Server::default())
}

fn serve(mut server: Server) -> Result<(), String> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let frame = wire::read(&mut input)
            .map_err(|e| e.to_string())?
            .ok_or("editor connection closed before exit")?;
        let reply = match serde_json::from_slice::<Value>(&frame) {
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
            Ok(msg)
                if msg["jsonrpc"] == "2.0"
                    && msg["method"] == "exit"
                    && msg.get("id").is_none() =>
            {
                return if server.phase == Phase::Shutdown {
                    Ok(())
                } else {
                    Err("exit before shutdown".into())
                };
            }
            Ok(msg) => server.receive(&msg),
        };
        for update in server.updates.drain(..) {
            wire::write(&mut output, &update).map_err(|e| e.to_string())?;
        }
        if let Some(reply) = reply {
            wire::write(&mut output, &reply).map_err(|e| e.to_string())?;
        }
    }
}

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Waiting,
    Active,
    Shutdown,
}

#[derive(Default)]
struct Server {
    phase: Phase,
    struct_symbols: bool,
    open: BTreeMap<String, Document>,
    updates: Vec<Value>,
    #[cfg(any(unix, windows))]
    project: Option<project::Project>,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn publish(uri: &str, version: Option<i32>, diagnostics: Vec<Value>) -> Value {
    let mut params = json!({"uri":uri,"diagnostics":diagnostics});
    if let Some(v) = version {
        params["version"] = json!(v);
    }
    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":params})
}

fn error_at_start(uri: &str, version: i32, message: &str) -> Value {
    let start = json!({"line":0,"character":0});
    publish(
        uri,
        Some(version),
        vec![json!({
            "range":{"start":start,"end":start},"severity":1,"source":"cerune","message":message
        })],
    )
}

impl Server {
    fn receive(&mut self, msg: &Value) -> Option<Value> {
        let Some(method) = msg["method"].as_str().filter(|_| msg["jsonrpc"] == "2.0") else {
            return Some(error(&Value::Null, -32600, "Invalid request"));
        };
        let params = &msg["params"];
        let Some(id) = msg.get("id") else {
            return if self.phase == Phase::Active {
                self.notify(method, params)
            } else {
                None
            };
        };
        if !id.is_string() && !id.is_i64() {
            return Some(error(&Value::Null, -32600, "Invalid request id"));
        }
        let result = match (&self.phase, method) {
            (Phase::Waiting, "initialize") => {
                self.phase = Phase::Active;
                self.struct_symbols = params
                    .pointer("/capabilities/textDocument/documentSymbol/symbolKind/valueSet")
                    .and_then(Value::as_array)
                    .is_some_and(|kinds| {
                        kinds.iter().any(|k| k.as_u64() == Some(document::STRUCT))
                    });
                json!({
                    "capabilities":{
                        "positionEncoding":"utf-16",
                        "textDocumentSync":{"openClose":true,"change":1},
                        "documentFormattingProvider":true,
                        "definitionProvider":true,
                        "referencesProvider":true,
                        "documentSymbolProvider":true
                    },
                    "serverInfo":{"name":"cerune","version":env!("CARGO_PKG_VERSION")}
                })
            }
            (Phase::Waiting, _) => return Some(error(id, -32002, "Server not initialized")),
            (Phase::Shutdown, _) | (_, "initialize") => {
                return Some(error(id, -32600, "Invalid session state"));
            }
            (_, "shutdown") => {
                self.phase = Phase::Shutdown;
                Value::Null
            }
            (
                _,
                "textDocument/formatting"
                | "textDocument/documentSymbol"
                | "textDocument/definition"
                | "textDocument/references",
            ) => {
                let Some(uri) = params["textDocument"]["uri"].as_str() else {
                    return Some(error(id, -32602, "Missing document URI"));
                };
                let Some(doc) = self.open.get(uri) else {
                    return Some(error(id, -32602, "Document is not open"));
                };
                if method == "textDocument/formatting" {
                    let style = cerune_lang::format::Style::default();
                    #[cfg(any(unix, windows))]
                    let style = self
                        .project
                        .as_ref()
                        .filter(|_| doc.path.is_some())
                        .map_or(style, project::Project::format_style);
                    doc.format(style)
                } else if method == "textDocument/documentSymbol" {
                    doc.symbols(uri, self.struct_symbols)
                } else {
                    let aliases = &doc.aliases;
                    #[cfg(any(unix, windows))]
                    let aliases = self
                        .project
                        .as_ref()
                        .filter(|_| doc.path.is_some())
                        .map_or(aliases, |p| &p.aliases);
                    match aliases.locations(uri, method, params) {
                        Ok(locations) => locations,
                        Err((code, message)) => return Some(error(id, code, message)),
                    }
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn notify(&mut self, method: &str, params: &Value) -> Option<Value> {
        let doc = &params["textDocument"];
        let uri = doc["uri"].as_str()?;
        if method == "textDocument/didClose" {
            let _closed = self.open.remove(uri);
            #[cfg(any(unix, windows))]
            if let Some(project) = &mut self.project
                && _closed.is_some_and(|doc| doc.path.is_some())
            {
                project.refresh(&self.open, uri, &mut self.updates);
            }
            return Some(publish(uri, None, vec![]));
        }
        let version = i32::try_from(doc["version"].as_i64()?).ok()?;
        let text = match method {
            "textDocument/didOpen" if !self.open.contains_key(uri) => doc["text"].as_str(),
            "textDocument/didChange" if version > self.open.get(uri)?.version => {
                // Full synchronization only. A range edit must never replace a whole file.
                self.open.remove(uri);
                params["contentChanges"]
                    .as_array()
                    .and_then(|changes| match changes.as_slice() {
                        [edit] if edit.get("range").is_none() => edit["text"].as_str(),
                        _ => None,
                    })
            }
            _ => return None,
        };
        #[cfg(any(unix, windows))]
        let path = self.project.as_ref().and_then(|p| p.relative(uri));
        #[cfg(any(unix, windows))]
        let selected = self.project.as_mut().filter(|_| path.is_some());
        #[cfg(any(unix, windows))]
        if path.is_some() && self.open.values().any(|doc| doc.path == path) {
            return Some(error_at_start(
                uri,
                version,
                "This file is already open under a different URI.",
            ));
        }
        let limits = LoadLimits::default();
        let bytes: usize = self
            .open
            .iter()
            .map(|(key, doc)| key.len() + doc.text.len())
            .sum();
        let Some(text) = text.filter(|text| {
            self.open.len() < limits.max_files
                && text.len() <= limits.max_file_bytes
                && bytes + uri.len() + text.len() <= limits.max_total_bytes
        }) else {
            #[cfg(any(unix, windows))]
            if let Some(project) = selected {
                project.refresh(&self.open, uri, &mut self.updates);
            }
            return Some(error_at_start(
                uri,
                version,
                "Reopen the document with full text within the source limits.",
            ));
        };
        let mut document = Document {
            aliases: navigation::Aliases::default(),
            version,
            text: text.to_owned(),
            #[cfg(any(unix, windows))]
            path,
        };
        #[cfg(any(unix, windows))]
        if let Some(project) = selected {
            self.open.insert(uri.to_owned(), document);
            project.refresh(&self.open, uri, &mut self.updates);
            return None;
        }
        let diagnostics = document.diagnostics(uri);
        self.open.insert(uri.to_owned(), document);
        Some(publish(uri, Some(version), diagnostics))
    }
}
