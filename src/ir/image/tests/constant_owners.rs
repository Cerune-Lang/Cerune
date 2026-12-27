use super::*;

#[test]
fn a_string_computed_in_a_record_constant_does_not_allocate_when_read() {
    let (ir, vm) = images(
        r#"type R { s:string }
        const V:R = R { s:concat("a","b") };
        copy:R = V;
        print(copy.s); print(V.s);"#,
    );
    // images() sets the run-time string heap limit to zero.
    let loaded = load_ir(serde_json::to_vec(&ir).unwrap().as_slice()).unwrap();
    let machine = load_vm(serde_json::to_vec(&vm).unwrap().as_slice()).unwrap();
    assert_eq!(ir_executor::run(loaded.program()).unwrap(), "ab\nab\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "ab\nab\n");

    // Dropping the retain while keeping both the read and the declaration
    // must fail before execution. The copied record also needs its own release.
    let mut no_retain = ir.clone();
    no_retain["functions"][0]["body"]
        .as_array_mut()
        .unwrap()
        .remove(2);
    assert_eq!(
        load_ir(serde_json::to_vec(&no_retain).unwrap().as_slice()).err(),
        Some("missing retain for string or array")
    );
    let mut no_release = ir;
    no_release["entry"]["top_level"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(
        load_ir(serde_json::to_vec(&no_release).unwrap().as_slice()).err(),
        Some("unreleased string or array at exit")
    );

    let mut no_retain = vm.clone();
    no_retain["functions"][0]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .drain(5..7);
    assert_eq!(
        load_vm(serde_json::to_vec(&no_retain).unwrap().as_slice()).err(),
        Some("missing VM retain for string or array")
    );
    let mut no_release = vm;
    let steps = no_release["entry"]["instructions"].as_array_mut().unwrap();
    let halt = steps.len() - 1;
    steps.drain(halt - 2..halt);
    assert_eq!(
        load_vm(serde_json::to_vec(&no_release).unwrap().as_slice()).err(),
        Some("unreleased string or array at exit")
    );
}

#[test]
fn assigning_dynamic_text_to_a_copy_preserves_the_constant() {
    let (ir, vm) = save(
        r#"type Entry { words:[string;2] }
        const CARD:Entry = Entry { words:["a", "b"] };
        mut copy:[string;2] = CARD.words;
        copy[1] = concat("c","d");
        print(copy[1]); print(CARD.words[1]);"#,
    );
    let loaded = load_ir(ir.as_slice()).unwrap();
    let machine = load_vm(vm.as_slice()).unwrap();
    assert_eq!(ir_executor::run(loaded.program()).unwrap(), "cd\nb\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "cd\nb\n");
}
