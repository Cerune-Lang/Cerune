use super::*;
use serde_json::json;

#[test]
fn only_oversized_images_switch_and_vm_keeps_its_own_format() {
    // Each function fits the VM's per-body limit. Their combined IR
    // exceeds 2 MiB with named fields, but the source fits in 32 KiB.
    let mut source = String::from("print([1]==[1]);");
    for i in 0..16 {
        source.push_str(&format!("fn f{i}()->void{{a:=1;"));
        source.push_str(&"print(a*a*a*a*a*a*a*a*a*a);".repeat(66));
        source.push_str(&format!("}}f{i}();"));
    }
    assert!(source.len() <= MAX_SOURCE_BYTES);
    let (ir, vm) = save(&source);
    assert!(ir.len() < COMPACT_BYTES);
    let image: Image = serde_json::from_slice(&ir).unwrap();
    assert_eq!(image.format_version, 40);
    assert!(!image.node_fields.named());
    assert!(vm.starts_with(br#"{"vm_format_version":34,"#));
    let expected = format!("true\n{}", "1\n".repeat(16 * 66));
    let program = load_ir(&ir[..]).unwrap();
    assert_eq!(ir_executor::run(program.program()).unwrap(), expected);
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), expected);
}

#[test]
fn ordered_nodes_keep_every_origin_and_reject_mixed_fields() {
    let (named, program) = compiled("const N:i64=1+1;print(7);print([N]==[2]);");
    let original = serde_json::to_value(&named).unwrap();
    assert_eq!(original["format_version"], 39);
    assert!(original.get("node_fields").is_none());
    let mut sources = SourceMap::new();
    let id = sources.add(named.source_name.as_str(), named.source_text.as_str());
    let source = sources.get(id).unwrap();
    let packed = encode(
        NodeLayout::Ordered,
        &program,
        super::super::sources::Inputs::one(source).unwrap(),
        named.call_depth_limit,
    )
    .unwrap();
    let mut bytes = serde_json::to_vec(&packed).unwrap();
    assert_eq!(load_ir(&bytes[..]).unwrap().program(), &program);
    // Check the size calculation in experiments/lean/ImageNodes.lean
    // against actual JSON, including constants and generated functions.
    fn count_nodes(value: &Json) -> usize {
        match value {
            Json::Array(items) => items.iter().map(count_nodes).sum(),
            Json::Object(map) => {
                usize::from(map.contains_key("op")) + map.values().map(count_nodes).sum::<usize>()
            }
            _ => 0,
        }
    }
    assert_eq!(
        serde_json::to_vec(&named).unwrap().len() + 37,
        bytes.len() + 31 * count_nodes(&original)
    );
    let fields = ["id", "file", "start", "end", "op"];
    let saved: Json = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["node_fields"], fields.join(","));
    let path = "/entry/top_level/0";
    let positions = saved.pointer(path).unwrap();
    let first = original.pointer(path).unwrap();
    for (i, key) in fields.iter().enumerate().take(4) {
        assert_eq!(positions[i], first[*key]);
        assert_eq!(positions[4]["print_i64"][i], first["op"]["print_i64"][*key]);
    }

    let mut extra = positions.clone();
    extra.as_array_mut().unwrap().push(Json::Null);
    let mut reversed = positions.clone();
    reversed.as_array_mut().unwrap().swap(2, 3);
    reject_edits(
        &saved,
        &[
            ("/format_version", json!(39)),
            ("/node_fields", json!("file,id,start,end,op")),
            (path, first.clone()),
            (path, extra),
            (path, reversed),
            (path, json!([1, 1, 0, 5])),
            (
                "/entry/top_level/0/4/print_i64",
                first["op"]["print_i64"].clone(),
            ),
            ("/entry/top_level/0/4/print_i64/0", positions[0].clone()),
            ("/entry/top_level/0/1", json!(999)),
            ("/entry/top_level/0/2", json!(999999)),
            (
                "/constants/0/value",
                original["constants"][0]["value"].clone(),
            ),
        ],
    );
    reject_edits(
        &original,
        &[(path, positions.clone()), ("/format_version", json!(40))],
    );
    bytes.resize(COMPACT_BYTES, b' ');
    assert_eq!(load_ir(&bytes[..]).unwrap().program(), &program);
    bytes.push(b' ');
    assert_eq!(load_ir(&bytes[..]).err(), Some("image too large"));
}

#[test]
fn deep_expression_round_trips_on_a_small_caller_stack() {
    let product = ["a"; 30].join("*");
    let text = format!("a:=1; print({product});");
    let mut sources = SourceMap::new();
    let id = sources.add("product.ceru", text);
    let source = sources.get(id).unwrap();
    let program = crate::compile_source_to_ir(source).unwrap();
    // Windows normally starts the CLI with a 1 MiB stack.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn_scoped(scope, || {
                let bytes = save_ir(&program, source, NonZeroU32::new(3).unwrap()).unwrap();
                assert_eq!(load_ir(&bytes[..]).unwrap().program(), &program);
            })
            .unwrap()
            .join()
            .unwrap();
    });
}
