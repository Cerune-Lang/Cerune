use super::*;
use serde_json::json;

fn replay(code: &str, output: &str) -> (Json, Json) {
    let (ir, vm) = save(code);
    let hir = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!((hir.format_version(), machine.format_version()), (73, 66));
    assert_eq!(ir_executor::run(hir.program()).unwrap(), output);
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), output);
    (
        serde_json::from_slice(&ir).unwrap(),
        serde_json::from_slice(&vm).unwrap(),
    )
}

#[test]
fn a_record_uses_one_parameter_and_a_slice_still_uses_two() {
    let (ir, vm) = replay(
        r#"type Pair { left:i64, right:i64 }
        fn sum(borrow pair:Pair, borrow extra:[i64])->i64 {
            return pair.left + pair.right + extra[0];
        }
        pair: = Pair{left:20, right:21};
        xs: = [0,1];
        print(sum(borrow pair, borrow xs[1..2]));"#,
        "42\n",
    );
    let parameters = &ir["functions"][0]["signature"]["parameters"];
    assert_eq!(parameters.as_array().unwrap().len(), 3);
    assert_eq!(parameters[0]["binding"]["name"], "pair");
    assert_eq!(parameters[1]["binding"]["name"], "extra");
    assert!(
        parameters[2]["binding"]["name"]
            .as_str()
            .unwrap()
            .starts_with("$window_")
    );
    assert_eq!(vm["functions"][0]["parameter_count"], 3);
    reject_edits(
        &ir,
        &[
            ("/format_version", json!(72)),
            ("/functions/0/signature/parameters/0/borrow", Json::Null),
            ("/functions/0/signature/parameters/0/borrow/start", json!(0)),
            (
                "/functions/0/signature/parameters/0/binding/ty",
                json!("i64"),
            ),
            (
                "/functions/0/signature/parameters/2/binding/name",
                json!("extra_end"),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/vm_format_version", json!(65)),
            ("/functions/0/body/slots/0/borrowed", json!(false)),
            ("/functions/0/body/slots/0/mutable", json!(true)),
            ("/functions/0/body/slots/0/ty", json!("i64")),
            ("/functions/0/body/slots/2/name", json!("extra_end")),
        ],
    );
}

#[test]
fn a_second_record_keeps_its_own_borrow_flag_and_cannot_be_an_enum_or_tuple() {
    // The second parameter is unused. Its type and borrow marker must be
    // checked even though no instruction reads it and the first is borrowed.
    let code = r#"type Pair { x:i64 }
        enum Choice { A, B }
        fn use_pair(borrow a:Pair, borrow b:Pair, own:Pair)->i64 { return a.x; }
        fn same(a:i64)->bool { return a == 0; }
        p: = (1,true);
        f: = fn same;
        print(invoke(f,0));"#;
    let (ir, vm) = replay(code, "true\n");
    let first = &ir["functions"][0]["signature"]["parameters"][0];
    let mut replaced = vm["functions"][0]["body"]["slots"][2].clone();
    replaced["borrowed"] = json!(true);
    reject_edits(
        &ir,
        &[
            ("/functions/0/signature/parameters/1/borrow", Json::Null),
            (
                "/functions/0/signature/parameters/1/borrow",
                first["borrow"].clone(),
            ),
            (
                "/functions/0/signature/parameters/1/binding/name",
                json!("other"),
            ),
        ],
    );
    reject_edits(
        &vm,
        &[
            ("/functions/0/body/slots/1/borrowed", json!(false)),
            ("/functions/0/body/slots/1/name", json!("other")),
            ("/functions/0/body/slots/2", replaced),
        ],
    );
    for changed in [
        json!({"record":1}),
        json!({"record":2}),
        json!({"record":3}),
        json!("i64"),
    ] {
        reject_edits(
            &ir,
            &[(
                "/functions/0/signature/parameters/1/binding/ty",
                changed.clone(),
            )],
        );
        reject_edits(&vm, &[("/functions/0/body/slots/1/ty", changed)]);
    }
    for image in [&ir, &vm] {
        reject_edits(
            image,
            &[
                (
                    "/source_text",
                    json!(code.replace("borrow b:", "       b:")),
                ),
                ("/records/0/name", json!("$internal")),
            ],
        );
    }
}

#[test]
fn formatting_and_comments_preserve_a_borrow_of_an_imported_generic_record() {
    use crate::format::{BlockStyle, FunctionBodyStyle, Style, format_with_style};
    let code = r#"import "std:collections::map" as dict;
type Row = dict::Entry<u64, (u8, bool)>;
fn read(borrow /* outer /* inner */ */ item: Row) -> u64 { return item.key; }
row: = dict::Entry::<u64, (u8, bool)> {key:42, value:(1u8,true)};
print(read(borrow row));"#;
    replay(code, "42\n");
    let plain = code.replace("/* outer /* inner */ */ ", "");
    for (blocks, function_bodies) in [
        (BlockStyle::Indent, FunctionBodyStyle::Block),
        (BlockStyle::Braces, FunctionBodyStyle::Expression),
    ] {
        let text = format_with_style(
            &plain,
            Style {
                blocks,
                function_bodies,
                ..Style::default()
            },
        )
        .unwrap();
        let (ir, vm) = replay(&text, "42\n");
        assert_eq!(ir["generic_origins"], vm["generic_origins"]);
        assert!(ir["imports"].as_array().unwrap().len() >= 2);
    }
}

#[test]
fn ordinary_record_parameters_keep_their_earlier_format() {
    let (ir, vm) =
        images("type Row { n:i64 } fn read(r:Row)->i64 {return r.n;} print(read(Row{n:1}));");
    assert_eq!(ir["format_version"], 21);
    assert_eq!(vm["vm_format_version"], 16);
    reject_edits(&ir, &[("/format_version", json!(73))]);
    reject_edits(&vm, &[("/vm_format_version", json!(66))]);
}

#[test]
fn a_library_keeps_the_borrow_marker_in_its_own_file() {
    use crate::modules::{ProjectChecker, ProjectInput};
    use std::{
        fs::File,
        io,
        path::{Path, PathBuf},
    };

    struct Files;
    impl ProjectInput for Files {
        fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
            Ok(path.to_owned())
        }
        fn open(&self, _: &Path, _: bool) -> io::Result<File> {
            unreachable!("the test project is in memory")
        }
        fn reader(&self, path: &Path, _: bool) -> io::Result<Box<dyn io::Read>> {
            let source = match path.to_str().unwrap() {
                "main.ceru" => {
                    r#"import "bags.ceru" as bags;
                    fn main()->void {
                        bag: = bags::Bag::<i64>{items:array_copy([1,2,3])};
                        print(bags::count(borrow bag));
                    }"#
                }
                "bags.ceru" => {
                    "pub type Bag<T> { items:[T] }
                    pub fn count<T>(borrow // Read in place.
                       data:Bag<T>) -> i64 => array_len(data.items);"
                }
                _ => panic!("unexpected import"),
            };
            Ok(Box::new(source.as_bytes()))
        }
    }

    let app = ProjectChecker::new(&Files)
        .load_checked(Path::new("main.ceru"))
        .unwrap();
    let program = app.to_ir().unwrap();
    let depth = NonZeroU32::new(4).unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, depth).unwrap();
    let vm = save_vm_with_sources(&program, &app.sources, depth).unwrap();
    let hir = load_ir(&ir[..]).unwrap();
    let machine = load_vm(&vm[..]).unwrap();
    assert_eq!(hir.program(), &program);
    let param = hir
        .program()
        .function_definitions
        .iter()
        .flat_map(|f| &f.parameters)
        .find_map(|p| p.borrow)
        .unwrap();
    assert_eq!(param.source_id().index(), 2);
    assert_eq!(hir.sources().slice(param), Some("borrow"));
    assert_eq!(machine.sources().slice(param), Some("borrow"));
    assert_eq!(ir_executor::run(hir.program()).unwrap(), "3\n");
    assert_eq!(crate::run_bytecode(machine.program()).unwrap(), "3\n");
}

#[test]
fn assignment_and_ordinary_arguments_copy_a_borrowed_record() {
    replay(
        r#"type Bag { items:[i64] }
        fn first(data:Bag)->i64 { return data.items[0]; }
        fn retrieve(borrow data:Bag)->i64 {
            mut stored: Bag = Bag{items:array_empty::<i64>()};
            stored = data;
            return first(data) + stored.items[0];
        }
        rows:[i64] = array_copy([4, 5]);
        bag: = Bag{items:rows};
        print(retrieve(borrow bag));
        print(bag.items[0]);"#,
        "8\n4\n",
    );
}

#[test]
fn an_alias_and_a_generic_function_borrow_the_original_nested_record() {
    let (ir, vm) = replay(
        r#"type Bag<T> { items:[T] }
        type Stock = Bag<i64>;
        type Shelf { bag:Stock }
        fn count<T>(borrow data:Bag<T>)->i64 { return array_len(data.items); }
        fn read(borrow shelf:Shelf)->i64 { return count(borrow shelf.bag); }
        fn copied(borrow bag:Stock)->Stock { return bag; }
        rows:[i64] = array_copy([4, 5]);
        shelf: = Shelf{bag:Bag::<i64>{items:rows}};
        print(read(borrow shelf));
        mut copy: [i64] = copied(borrow shelf.bag).items;
        copy[0] = 7;
        print(copy[0]);
        print(shelf.bag.items[0]);"#,
        "2\n7\n4\n",
    );
    // Returning the original parameter would transfer the caller's storage.
    let id = ir["functions"][1]["signature"]["parameters"][0]["binding"]["id"].clone();
    reject_edits(&ir, &[("/functions/1/body/1/4/return/4/read", id)]);
    reject_edits(
        &vm,
        &[("/functions/1/body/instructions/3/2/load", json!(0))],
    );
}
