//! A local language server for the editor's current, possibly unsaved, documents.
mod document;
use crate::editor_wire as wire;

use cerune_lang::modules::LoadLimits;
use document::Document;
use serde_json::{Value, json};
use std::{collections::HashMap, io};

pub fn run() -> Result<(), String> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut server = Server::default();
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
    open: HashMap<String, Document>,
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
                json!({
                    "capabilities":{
                        "positionEncoding":"utf-16",
                        "textDocumentSync":{"openClose":true,"change":1},
                        "documentFormattingProvider":true,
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
            (_, "textDocument/formatting" | "textDocument/documentSymbol") => {
                let Some(uri) = params["textDocument"]["uri"].as_str() else {
                    return Some(error(id, -32602, "Missing document URI"));
                };
                let Some(doc) = self.open.get(uri) else {
                    return Some(error(id, -32602, "Document is not open"));
                };
                if method == "textDocument/formatting" {
                    doc.format()
                } else {
                    doc.symbols(uri)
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
            self.open.remove(uri);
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
            let start = json!({"line":0,"character":0});
            return Some(publish(
                uri,
                Some(version),
                vec![json!({
                    "range":{"start":start,"end":start},"severity":1,"source":"cerune",
                    "message":"Reopen the document with full text within the source limits."
                })],
            ));
        };
        let document = Document {
            version,
            text: text.to_owned(),
        };
        let diagnostics = document.diagnostics();
        self.open.insert(uri.to_owned(), document);
        Some(publish(uri, Some(version), diagnostics))
    }
}
