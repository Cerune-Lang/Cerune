use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn pipe(input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn session(messages: Vec<Value>) -> Vec<Value> {
    let mut input = Vec::new();
    for mut msg in messages {
        msg["jsonrpc"] = json!("2.0");
        let payload = msg.to_string();
        write!(input,"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",payload.len(),payload).unwrap();
    }
    let result = pipe(&input);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    let mut text = std::str::from_utf8(&result.stdout).unwrap();
    let mut replies = vec![];
    while !text.is_empty() {
        let (header, body) = text.split_once("\r\n\r\n").unwrap();
        let n = header
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let (msg, next) = body.split_at(n);
        let json: Value = serde_json::from_str(msg).unwrap();
        assert_eq!(json["jsonrpc"], "2.0");
        replies.push(json);
        text = next;
    }
    replies
}

#[test]
fn revisions_diagnostics_and_edits_use_the_current_utf16_positions() {
    let uri = "untitled:日本語";
    let old = "import \"std:math\" as m;\r\nprint(\"青🌙\");print(missing);";
    let text =
        "import \"std:math\" as m;\r\nfn one()->i64{return 1;}\r\nprint(\"青🌙\");print(one());";
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"languageId":"cerune","text":old}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":4},"contentChanges":[{"text":text}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":old}]}}),
        json!({"id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}),
        json!({"id":"edit","method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":4,"insertSpaces":true}}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}),
        json!({"id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri}}}),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(out.len(), 8);
    assert_eq!(
        out[0]["result"]["capabilities"]["textDocumentSync"]["change"],
        1
    );
    assert_eq!(out[1]["method"], "textDocument/publishDiagnostics");
    assert_eq!(out[1]["params"]["uri"], uri);
    let d = &out[1]["params"]["diagnostics"][0];
    assert_eq!(
        d["message"],
        cerune_lang::compile(old).unwrap_err().message()
    );
    assert_eq!(
        d["range"],
        json!({"start":{"line":1,"character":19},"end":{"line":1,"character":26}})
    );
    assert_eq!(
        out[2]["params"],
        json!({"uri":uri,"version":4,"diagnostics":[]})
    );
    let names = out[3]["result"].as_array().unwrap();
    assert_eq!(names.len(), 1);
    assert_eq!(names[0]["name"], "one");
    assert_eq!(
        names[0]["location"]["range"]["start"],
        json!({"line":1,"character":3})
    );
    assert_eq!(out[4]["id"], "edit");
    let edit = &out[4]["result"][0];
    assert_eq!(
        edit["newText"],
        cerune_lang::format::format(text, Default::default()).unwrap()
    );
    assert_eq!(edit["range"]["end"], json!({"line":2,"character":26}));
    assert_eq!(out[5]["params"], json!({"uri":uri,"diagnostics":[]}));
    assert_eq!(out[6]["error"]["code"], -32602);
    assert_eq!(out[7], json!({"id":4,"jsonrpc":"2.0","result":null}));
}

#[test]
fn an_editor_uri_never_selects_a_file_or_runs_a_program() {
    let uri = "file:///examples/modules/total.ceru";
    let out = session(vec![
        json!({"id":1,"method":"textDocument/documentSymbol"}),
        json!({"id":2,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":"print(1 / 0);"}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"import \"missing.ceru\" as x;"}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"range":{},"text":"print(1);"}]}}),
        json!({"id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri}}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(out[0]["error"]["code"], -32002);
    assert_eq!(out[2]["params"]["diagnostics"], json!([]));
    assert!(
        out[3]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("relative imports")
    );
    assert_eq!(out[4]["params"]["version"], 3);
    assert_eq!(out[5]["error"]["code"], -32602);
    assert_eq!(out[6]["params"], json!({"uri":uri,"diagnostics":[]}));
}

#[test]
fn bad_or_truncated_frames_stop_before_dispatch() {
    for input in [
        "Content-Length: 10\r\n\r\n{}",
        "Content-Length: 16777217\r\n\r\n",
        "Content-Length: 2\r\ncontent-length: 2\r\n\r\n{}",
        "Broken\n",
    ] {
        let result = pipe(input.as_bytes());
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}
