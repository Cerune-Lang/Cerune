use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn pipe(input: &[u8]) -> Output {
    run_pipe(Command::new(env!("CARGO_BIN_EXE_cerune")).arg("lsp"), input)
}

fn run_pipe(command: &mut Command, input: &[u8]) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The server can reply before it reads the next request. Move stdin into
    // the writer so the child sees EOF as soon as the last request is sent.
    let mut stdin = child.stdin.take().unwrap();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input));
        let output = child.wait_with_output().unwrap();
        let sent = writer.join().unwrap();
        // Keep the child's diagnostic if it exited before reading all the input.
        if output.status.success() {
            sent.unwrap();
        }
        output
    })
}

#[cfg(any(unix, windows))]
#[path = "editor_project.rs"]
mod editor_project;

fn session(messages: Vec<Value>) -> Vec<Value> {
    session_for(
        Command::new(env!("CARGO_BIN_EXE_cerune")).arg("lsp"),
        messages,
    )
}

fn session_for(cmd: &mut Command, messages: Vec<Value>) -> Vec<Value> {
    let mut input = Vec::new();
    for mut msg in messages {
        msg["jsonrpc"] = json!("2.0");
        let payload = msg.to_string();
        write!(input,"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",payload.len(),payload).unwrap();
    }
    let reply = decode(run_pipe(cmd, &input));
    assert!(reply.iter().all(|msg| msg["jsonrpc"] == "2.0"));
    reply
}

fn decode(result: Output) -> Vec<Value> {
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
        replies.push(json);
        text = next;
    }
    replies
}

#[test]
fn a_wrong_comparator_is_underlined_at_the_use_in_the_editor() {
    let uri = "untitled:comparison";
    let line = r#"print("月🌙"); print(ordered::equal_range_by(borrow items, 1, fn less));"#;
    let src = format!(
        "import \"std:collections::ordered\" as ordered;\r\n\
         fn less(a:i64,b:i64)->bool {{return a < b;}}\r\n\
         items:[i64;2]=[1,2];\r\n{line}"
    );
    let fixed = src.replace("->bool {return a < b;}", "->i64 {return a - b;}");
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"languageId":"cerune","text":src}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":fixed}]}}),
        json!({"id":1,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let error = &out[1]["params"]["diagnostics"][0];
    let start = line.split_once("fn less").unwrap().0.encode_utf16().count();
    assert_eq!(
        error["message"],
        "argument `compare` expects fn(i64, i64) -> i64, found fn(i64, i64) -> bool"
    );
    assert_eq!(
        error["range"],
        json!({"start":{"line":3,"character":start},"end":{"line":3,"character":start+7}})
    );
    assert_eq!(out[2]["params"]["diagnostics"], json!([]));
}

#[test]
fn try_fold_diagnostic_names_result_until_the_callback_type_matches() {
    let uri = "untitled:try-fold";
    let line =
        r#"print("月🌙"); print(t::try_fold::<i64, i64, string>(borrow values, 0, fn add));"#;
    let source = format!(
        "import \"std:collections::transform\" as t;\r\n\
         import \"std:result\" as r;\r\n\
         type Total = r::Result<i64, i64>;\r\n\
         fn add(n:i64, x:i64) -> Total {{ return Total::Ok {{ value: n + x }}; }}\r\n\
         values: = [2, 3];\r\n{line}"
    );
    let fixed = source.replace("Result<i64, i64>", "Result<i64, string>");
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":source}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":fixed}]}}),
        json!({"id":1,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let error = &out[1]["params"]["diagnostics"][0];
    let start = line.split_once("fn add").unwrap().0.encode_utf16().count() as u32;
    assert_eq!(error["range"], location(uri, 5, start, start + 6)["range"]);
    assert_eq!(
        error["message"],
        "argument `step` expects fn(i64, i64) -> std:result::Result<i64, string>, \
         found fn(i64, i64) -> std:result::Result<i64, i64>"
    );
    assert_eq!(
        out[2]["params"],
        json!({"uri":uri,"version":2,"diagnostics":[]})
    );
}

#[test]
fn tuple_pattern_diagnostic_marks_the_nested_pattern_until_the_next_edit() {
    let old = "fn pair()->(i64,(i64,bool)){return (1,(2,true));}\r\nprint(\"青🌙\");let(a,(b,c,d)):=pair();";
    assert!(check_tuple_edit(old).ends_with("let (a, (b, _)): = pair();\n"));
    assert!(check_tuple_edit(
        "enum E { A { value: (i64,(i64,bool)) } }\r\nprint(\"青🌙\");match (E::A{value:(1,(2,true))}) { E::A{value:(a,(b,c,d))}=>{print(b);}, }",
    ).contains("value: (a, (b, _))"));
}

fn check_tuple_edit(old: &str) -> String {
    let uri = "untitled:tuple";
    let text = old.replace("(b,c,d)", "(b,_)");
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"languageId":"cerune","text":old}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":text}]}}),
        json!({"id":1,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri}}}),
        json!({"id":2,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let d = &out[1]["params"]["diagnostics"][0];
    assert_eq!(d["message"], "tuple has 2 elements, pattern has 3");
    // Count UTF-16 units after the moon and highlight only (b,c,d).
    let line = old.lines().nth(1).unwrap();
    let start = line.split_once("(b,c,d)").unwrap().0.encode_utf16().count();
    assert_eq!(
        d["range"],
        json!({"start":{"line":1,"character":start},"end":{"line":1,"character":start+7}})
    );
    assert_eq!(
        out[2]["params"],
        json!({"uri":uri,"version":2,"diagnostics":[]})
    );
    let formatted = out[3]["result"][0]["newText"].as_str().unwrap();
    formatted.to_owned()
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
fn document_symbols_show_declared_types_and_functions_in_source_order() {
    let uri = "untitled:荷物";
    let text = concat!(
        "import \"std:option\" as opt;\r\n",
        "fn first() -> i64 { return 1; }\r\n",
        "type Parcel { grams: i64 } enum State { Ready, Done }\r\n",
        "pub type /* 青🌙 */ Batch<T> = [T];\r\n",
        "callback: = fn []() -> i64 { return 0; };\r\n",
        "fn last() -> void {}\r\n",
    );
    let symbol = |name: &str, kind: u32, line: u32, start: u32, end: u32| {
        json!({
            "name": name, "kind": kind,
            "location": {"uri": uri, "range": {
                "start": {"line": line, "character": start},
                "end": {"line": line, "character": end}
            }}
        })
    };
    for (capabilities, record_kind) in [
        (json!({}), 5),
        (
            json!({"textDocument":{"documentSymbol":{"symbolKind":{"valueSet":[5,10,11,12]}}}}),
            5,
        ),
        (
            json!({"textDocument":{"documentSymbol":{"symbolKind":{"valueSet":[5,10,11,12,23]}}}}),
            23,
        ),
    ] {
        let replies = session(vec![
            json!({"id":1,"method":"initialize","params":{"capabilities":capabilities}}),
            json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
            json!({"id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}),
            json!({"id":3,"method":"shutdown"}),
            json!({"method":"exit"}),
        ]);
        assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
        // The exact list excludes imported and generated names. The moon uses two UTF-16 units.
        assert_eq!(
            replies[2]["result"],
            json!([
                symbol("first", 12, 1, 3, 8),
                symbol("Parcel", record_kind, 2, 5, 11),
                symbol("State", 10, 2, 32, 37),
                symbol("Batch", 11, 3, 19, 24),
                symbol("last", 12, 5, 3, 7),
            ])
        );
    }
}

fn definition(uri: &str, id: u64, line: i32, character: u32) -> Value {
    json!({"id":id,"method":"textDocument/definition","params":{
        "textDocument":{"uri":uri},"position":{"line":line,"character":character}
    }})
}

fn references(uri: &str, id: u64, line: i32, character: u32, include: bool) -> Value {
    json!({"id":id,"method":"textDocument/references","params":{
        "textDocument":{"uri":uri},"position":{"line":line,"character":character},
        "context":{"includeDeclaration":include}
    }})
}

fn location(uri: &str, line: u32, start: u32, end: u32) -> Value {
    json!({"uri":uri,"range":{
        "start":{"line":line,"character":start},
        "end":{"line":line,"character":end}
    }})
}

#[test]
fn alias_navigation_tracks_type_uses_and_edits_in_utf16() {
    let uri = "untitled:型";
    let text = concat!(
        "type /*🌙*/ Pair<T> = (T, T);\r\n",
        "type Point = Pair<i64>;\r\n",
        "Pair: i64 = 4; // Pair\r\n",
        "print(\"🌙\"); row: Pair<i64> = (Pair, 0);\r\n",
    );
    let change = |version, text: &str| {
        json!({"method":"textDocument/didChange","params":{
            "textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]
        }})
    };
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        definition(uri, 1, 3, 21), // last letter of Pair
        references(uri, 2, 0, 12, true),
        references(uri, 3, 1, 13, false),
        definition(uri, 4, 3, 17),       // preceding space
        definition(uri, 5, 3, 22),       // opening angle bracket
        definition(uri, 6, 3, 31),       // value
        references(uri, 7, 2, 18, true), // comment
        change(2, &text.replace("(T, T)", "")),
        definition(uri, 8, 1, 13),
        change(4, &format!("// edit\r\n{text}")),
        change(3, text),
        definition(uri, 9, 3, 18), // former type use now points into the comment
        definition(uri, 10, 2, 13),
        references(uri, 11, 4, 18, false),
        references(uri, 12, 2, 5, false), // Point has no uses
        json!({"id":13,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let result = |id: u64| {
        let reply = out.iter().find(|m| m["id"] == id).unwrap();
        reply.get("result").unwrap_or_else(|| panic!("{reply}"))
    };
    let pair = |line, start| location(uri, line, start, start + 4);
    let capabilities = &result(0)["capabilities"];
    assert_eq!(capabilities["positionEncoding"], "utf-16");
    assert_eq!(capabilities["definitionProvider"], true);
    assert_eq!(capabilities["referencesProvider"], true);
    assert_eq!(result(1), &pair(0, 12));
    assert_eq!(result(2), &json!([pair(0, 12), pair(1, 13), pair(3, 18)]));
    assert_eq!(result(3), &json!([pair(1, 13), pair(3, 18)]));
    for id in 4..=9 {
        assert_eq!(result(id), &Value::Null, "request {id}");
    }
    assert_eq!(result(10), &pair(1, 12));
    assert_eq!(result(11), &json!([pair(2, 13), pair(4, 18)]));
    assert_eq!(result(12), &json!([]));
}

#[test]
fn nested_aliases_and_variant_constructors_select_only_the_alias_name() {
    let uri = "untitled:nested";
    let text = concat!(
        "type Id<T> = T;\n",
        "type Mass = i64;\n",
        "n: Id<Id<Mass>> = 1;\n",
        "enum State { Present }\n",
        "type Present = State;\n",
        "status: = Present::Present {};\n",
    );
    let mut bad_flag = references(uri, 7, 4, 5, true);
    bad_flag["params"]["context"]["includeDeclaration"] = json!("true");
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        references(uri, 1, 2, 6, true),
        definition(uri, 2, 2, 10),
        references(uri, 3, 4, 5, false),
        definition(uri, 4, 5, 19),
        definition(uri, 5, -1, 5),
        definition(uri, 6, 1, 1 << 31),
        bad_flag,
        json!({"id":8,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let at = |line, start, end| location(uri, line, start, end);
    assert_eq!(
        out[2]["result"],
        json!([at(0, 5, 7), at(2, 3, 5), at(2, 6, 8)])
    );
    assert_eq!(out[3]["result"], at(1, 5, 9));
    assert_eq!(out[4]["result"], json!([at(5, 10, 17)]));
    assert_eq!(out[5].get("result"), Some(&Value::Null));
    for reply in &out[6..9] {
        assert_eq!(reply["error"]["code"], -32602);
    }
}

#[test]
fn bundled_map_and_set_references_follow_the_qualified_type_names() {
    let uri = "untitled:inventory";
    let text = concat!(
        "import \"std:collections::map\" as dict;\n",
        "import \"std:collections::set\" as set;\n",
        "type Stock = dict::Map<u64, (i64, i64)>;\n",
        "type Warehouses = set::Set<u64>;\n",
        "type Inventory = (Stock, Warehouses);\n",
        "type Contents = dict::Map<u64, set::Set<u64>>;\n",
    );
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        references(uri, 1, 2, 19, false), // Map in Stock
        references(uri, 2, 5, 36, false), // Set nested in Contents
        definition(uri, 3, 4, 18),        // Stock in Inventory
        definition(uri, 4, 4, 25),        // Warehouses in Inventory
        json!({"id":5,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let at = |line, start, end| location(uri, line, start, end);
    assert_eq!(out[1]["params"]["diagnostics"], json!([]));
    assert_eq!(out[2]["result"], json!([at(2, 19, 22), at(5, 22, 25)]));
    assert_eq!(out[3]["result"], json!([at(3, 23, 26), at(5, 36, 39)]));
    assert_eq!(out[4]["result"], at(2, 5, 10));
    assert_eq!(out[5]["result"], at(3, 5, 15));
}

#[test]
fn borrowed_callback_alias_navigation_recovers_after_an_invalid_type_edit() {
    let uri = "untitled:callback";
    let text = concat!(
        "type Row { id:i64 }\r\n",
        "type /*🌙*/ Header = Row;\r\n",
        "fn read<T: Record>(borrow row: T) -> i64 => row.id;\r\n",
        "borrow: = Row { id: 9 };\r\n",
        "callback: fn(borrow Header) -> i64 = fn read::<Row>;\r\n",
        "print(invoke(callback, borrow borrow));",
    );
    let invalid = text.replace("Header)", "u8)");
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        definition(uri, 1, 4, 20),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":invalid}]}}),
        definition(uri, 2, 4, 20),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":text}]}}),
        references(uri, 3, 1, 12, false),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(out[1]["params"]["diagnostics"], json!([]));
    assert_eq!(out[2]["result"], location(uri, 1, 12, 18));
    let error = &out[3]["params"]["diagnostics"][0];
    assert_eq!(error["range"], location(uri, 4, 20, 22)["range"]);
    assert_eq!(
        error["message"],
        "a borrowed function input requires a named record or [T]"
    );
    assert_eq!(out[4].get("result"), Some(&Value::Null));
    assert_eq!(
        out[5]["params"],
        json!({"uri":uri,"version":3,"diagnostics":[]})
    );
    assert_eq!(out[6]["result"], json!([location(uri, 4, 20, 26)]));
}

#[test]
fn borrowed_hash_map_alias_links_the_signature_and_function_body() {
    let uri = "untitled:cache";
    let text = concat!(
        "import \"std:collections::hash\" as hash;\n",
        "import \"std:option\" as opt;\n",
        "type Cache = hash::HashMap<string, i64>;\n",
        "fn snapshot(borrow cache: Cache, name: string) -> opt::Option<Cache> {\n",
        "    if hash::contains(borrow cache.keys, name) {\n",
        "        return opt::Option::<Cache>::Some { value: cache };\n",
        "    }\n",
        "    return opt::Option::<Cache>::None {};\n",
        "}\n",
    );
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        definition(uri, 1, 3, 26), // borrow cache: Cache
        definition(uri, 2, 5, 29), // Option::<Cache>::Some
        references(uri, 3, 2, 5, false),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let at = |line, start| location(uri, line, start, start + 5);
    assert_eq!(out[1]["params"]["diagnostics"], json!([]));
    assert_eq!(out[2]["result"], at(2, 5));
    assert_eq!(out[3]["result"], at(2, 5));
    assert_eq!(
        out[4]["result"],
        json!([at(3, 26), at(3, 62), at(5, 29), at(7, 25)])
    );
}

#[test]
fn references_limit_counts_the_uri_for_every_location() {
    // The URI alone would occur 8192 times and exceed the 16 MiB message limit.
    let uri = format!("untitled:{}", "u".repeat(2048));
    let text = format!("type T = i64;\ntype Many = ({}T);\n", "T, ".repeat(8191));
    let out = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":text}}}),
        references(&uri, 1, 0, 5, false),
        json!({"id":2,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(out[2]["error"]["code"], -32803);
    assert_eq!(out[3]["id"], 2);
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

#[test]
fn truncated_traces_keep_their_recording_status_and_stack() {
    use cerune_lang::runtime::trace::file::{History, Status};
    let call = r#"{"schema":"trace-v1","seq":1,"event":"call","function":"f","node":2,"file":0,"start":4,"end":7}"#;
    let end = r#"{"schema":"trace-v1","event":"end","status":"event-limit"}"#;
    let text = format!("{call}\n{end}\n");
    let log = History::read(text.as_bytes()).unwrap();
    assert_eq!(log.status(), Status::EventLimit);
    assert_eq!(log.calls_at(1).next().unwrap().called_function(), Some("f"));
    assert_eq!(log.calls_at(0).count(), 0);
    assert!(log.at(2).is_none());
    let wrong = call
        .replace("\"seq\":1", "\"seq\":2")
        .replace("\"call\"", "\"return\"")
        .replace("\"f\"", "\"g\"");
    for invalid in [
        text.replace("event-limit", "complete"),
        text.replace("trace-v1", "trace-v2"),
        text.replace("\"start\":4", "\"start\":8"),
        text.replace("\"seq\":1", "\"seq\":0"),
        text.replace("\"call\"", "\"return\""),
        format!("{call}\n{wrong}\n{end}"),
        format!("{text}{end}"),
        call.to_owned(),
    ] {
        assert!(History::read(invalid.as_bytes()).is_err(), "{invalid}");
    }
}

#[test]
fn offline_tcp_inspection_displays_only_valid_operations_and_results() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("tcp.jsonl");
    let inspect = |patch: Value| {
        let mut row = json!({
            "schema":"trace-v1","seq":1,"event":"tcp","node":2,"file":0,"start":4,"end":7,
            "operation":"https_get","endpoint":0,"http_code":200,"requested":4,
            "transferred":4,"eof":false,"status":"Ok"
        });
        for (key, value) in patch.as_object().unwrap() {
            row[key] = value.clone();
        }
        let end = json!({"schema":"trace-v1","event":"end","status":"complete"});
        std::fs::write(&path, format!("{row}\n{end}\n")).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg("debug-trace")
            .arg(&path)
            .output()
            .unwrap();
        for output in [&result.stdout, &result.stderr] {
            assert!(!String::from_utf8_lossy(output).contains("test-marker"));
        }
        result
    };
    let valid = inspect(json!({"cookie":"test-marker","status":"HttpTruncated","transferred":2}));
    assert!(valid.status.success());
    let summary: Value = serde_json::from_slice(&valid.stdout).unwrap();
    assert_eq!(summary["event"]["status"], "HttpTruncated");
    assert_eq!(summary["event"]["http_code"], 200);
    let claim =
        json!({"operation":"claim","http_code":null,"lease":1,"requested":0,"transferred":0});
    let valid = inspect(claim.clone());
    assert!(valid.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&valid.stdout).unwrap()["event"]["lease"],
        1
    );
    for (field, value) in [
        ("lease", json!(0)),
        ("lease", Value::Null),
        ("status", json!("PermissionDenied")),
        ("endpoint", Value::Null),
        ("requested", json!(1)),
        ("eof", json!(true)),
        ("operation", json!("close")),
    ] {
        let mut invalid = claim.clone();
        invalid[field] = value;
        assert!(!inspect(invalid.clone()).status.success(), "{invalid}");
    }
    for patch in [
        json!({"status":"test-marker"}),
        json!({"operation":"test-marker"}),
        json!({"http_code":700}),
        json!({"http_code":null}),
        json!({"operation":"receive"}),
        json!({"transferred":5}),
    ] {
        let out = inspect(patch);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid trace-v1 at line 1"));
    }
}

#[test]
fn replay_inspects_a_prior_failure_without_reopening_the_source() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("read.ceru");
    let trace = tmp.path().join("read.jsonl");
    let original =
        "fn dive(x:i64)->i64{if x==0{print(8);return 1/x;}return dive(x-1);}print(dive(3));";
    std::fs::write(&src, original).unwrap();
    let actual = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .arg("run")
        .arg(&src)
        .arg("--trace")
        .arg(&trace)
        .output()
        .unwrap();
    assert!(!actual.status.success());
    assert_eq!(actual.stdout, b"8\n");
    std::fs::write(&src, "print(99);").unwrap();
    let before = std::fs::read(&trace).unwrap();
    let inspect = |options: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg("debug-trace")
            .arg(&trace)
            .args(options)
            .output()
            .unwrap()
    };
    let summary: Value = serde_json::from_slice(&inspect(&[]).stdout).unwrap();
    assert_eq!(summary["recording"], "complete");
    assert_eq!(summary["event"]["code"], "division-by-zero");
    assert_eq!(summary["event"]["start"], original.find("1/x").unwrap());
    assert_eq!(summary["calls"].as_array().unwrap().len(), 4);
    let earlier: Value = serde_json::from_slice(&inspect(&["--event", "6"]).stdout).unwrap();
    assert_eq!(earlier["event"]["taken"], false);
    assert_eq!(earlier["calls"].as_array().unwrap().len(), 3);
    assert!(!inspect(&["--event", "10"]).status.success());

    let thread = json!({"threadId":1});
    let mut input = Vec::new();
    for (i, (cmd, args)) in [
        (
            "initialize",
            json!({"adapterID":"cerune","linesStartAt1":false}),
        ),
        ("attach", json!({})),
        ("configurationDone", json!({})),
        (
            "setBreakpoints",
            json!({"source":{"sourceReference":1},"breakpoints":[{"line":5}]}),
        ),
        ("continue", thread.clone()),
        ("continue", thread.clone()),
        ("stackTrace", thread.clone()),
        ("stepBack", thread.clone()),
        ("reverseContinue", thread),
        ("scopes", json!({"frameId":1})),
        ("variables", json!({"variablesReference":6})),
        ("evaluate", json!({"expression":"print(0);"})),
        ("disconnect", json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        let msg = json!({"seq":i+1,"type":"request","command":cmd,"arguments":args}).to_string();
        write!(input, "Content-Length: {}\r\n\r\n{msg}", msg.len()).unwrap();
    }
    let out = run_pipe(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg("debug-trace")
            .arg(&trace)
            .arg("--dap"),
        &input,
    );
    let replies = decode(out);
    for (i, msg) in replies.iter().enumerate() {
        assert_eq!(msg["seq"], i + 1);
    }
    let stops: Vec<_> = replies
        .iter()
        .filter(|r| r["event"] == "stopped")
        .map(|r| r["body"]["reason"].as_str().unwrap())
        .collect();
    assert_eq!(
        stops,
        ["entry", "breakpoint", "exception", "step", "breakpoint"]
    );
    let response = |cmd: &str| replies.iter().find(|r| r["command"] == cmd).unwrap();
    let frames = &response("stackTrace")["body"]["stackFrames"];
    assert_eq!(frames[0]["name"], "dive");
    assert_eq!(frames[0]["line"], 8);
    assert_eq!(frames[0]["source"]["sourceReference"], 1);
    assert_eq!(
        response("scopes")["body"]["scopes"][0]["variablesReference"],
        6
    );
    assert!(
        response("variables")["body"]["variables"]
            .as_array()
            .unwrap()
            .iter()
            .any(|var| var["name"] == "taken" && var["value"] == "false")
    );
    assert_eq!(response("evaluate")["success"], false);
    assert_eq!(before, std::fs::read(&trace).unwrap());
}

#[test]
fn host_stops_preserve_the_active_calls_and_the_original_diagnostic() {
    let tmp = tempfile::tempdir().unwrap();
    let program = tmp.path().join("probe.ceru");
    let exe = env!("CARGO_BIN_EXE_cerune");
    let read = r#"import "std:fs::bytes" as fs;
            fn main()->void {print(7); a: = fs::read_bytes("private-marker",2);print(a);}"#;
    for (i, (source, operation, code, depth)) in [
        (read, "read-bytes", "unconfigured", 2),
        // Only these hosts can open a file root. Elsewhere, passing --file-root
        // would stop the CLI before the program reaches its first print.
        #[cfg(any(windows, target_os = "linux"))]
        (read, "read-bytes", "not-found", 2),
        (
            r#"import "std:io" as io; fn main()->void{print(7);print(io::read_line(1));}"#,
            "read-line",
            "limit-exceeded",
            2,
        ),
        (
            r#"import "std:env" as env; fn main()->void{print(7);print(env::arg(-1));}"#,
            "get",
            "invalid-index",
            2,
        ),
        (
            "fn again()->void{again();}fn main()->void{print(7);again();}",
            "call",
            "depth-limit",
            3,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        std::fs::write(&program, source).unwrap();
        let mut reference = None;
        for (j, (route, flags)) in [
            ("run", &[][..]),
            ("run-mir", &[]),
            ("run-mir", &["--ssa"]),
            ("run-vm", &[]),
        ]
        .into_iter()
        .enumerate()
        {
            let log = tmp.path().join(format!("{i}-{j}.jsonl"));
            let run = |observe| {
                let mut cmd = Command::new(exe);
                cmd.arg(route).arg(&program).args(flags);
                if code == "not-found" {
                    cmd.arg("--file-root").arg(tmp.path());
                }
                cmd.args([
                    "--call-depth-limit",
                    "3",
                    "--diagnostic-format",
                    "runtime-v1",
                ]);
                if observe {
                    cmd.arg("--trace").arg(&log);
                }
                run_pipe(
                    &mut cmd,
                    if operation == "read-line" {
                        b"private-marker"
                    } else {
                        b""
                    },
                )
            };
            let plain = run(false);
            assert!(!plain.status.success());
            assert_eq!(
                plain.stdout,
                b"7\n",
                "{route} {operation} {code}: {}",
                String::from_utf8_lossy(&plain.stderr)
            );
            assert_eq!(run(true), plain);
            let report = Command::new(exe)
                .arg("debug-trace")
                .arg(&log)
                .output()
                .unwrap();
            assert!(
                report.status.success(),
                "{}",
                String::from_utf8_lossy(&report.stderr)
            );
            let text = String::from_utf8(report.stdout).unwrap();
            assert!(!text.contains("private-marker"));
            let decoded: Value = serde_json::from_str(&text).unwrap();
            let event = &decoded["event"];
            assert_eq!(event["event"], "stop");
            assert_eq!(event["operation"], operation);
            assert_eq!(event["code"], code);
            assert_eq!(decoded["calls"].as_array().unwrap().len(), depth);
            let message = String::from_utf8(plain.stderr).unwrap();
            assert!(message.contains(code));
            let file = if event["file"] == 0 {
                String::new()
            } else {
                format!(" file={}", event["file"])
            };
            assert!(message.contains(&format!(
                "node={}{} bytes={}..{}",
                event["node"], file, event["start"], event["end"]
            )));
            assert_eq!(reference.get_or_insert_with(|| decoded.clone()), &decoded);
        }
    }
}
