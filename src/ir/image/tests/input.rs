use super::*;
use serde_json::json;

#[test]
fn validate_input_before_any_execution_even_for_an_unused_import() {
    let app = crate::modules::from_source("import \"std:io\" as io;\nprint(7);\n").unwrap();
    let program = app.to_ir().unwrap();
    let depth = NonZeroU32::new(3).unwrap();
    let ir = save_ir_with_sources(&program, &app.sources, depth).unwrap();
    let vm = save_vm_with_sources(&program, &app.sources, depth).unwrap();
    assert_eq!(load_ir(&ir[..]).unwrap().program(), &program);
    for (mut bytes, machine) in [(ir, false), (vm, true)] {
        let image: Json = serde_json::from_slice(&bytes).unwrap();
        let (key, version) = if machine {
            ("vm_format_version", 31)
        } else {
            ("format_version", 36)
        };
        assert_eq!(image[key], version);
        assert_eq!(image["imports"][0]["name"], "std:io");
        reject_edits(
            &image,
            &[
                (&format!("/{key}"), json!(version - 1)),
                ("/imports/0/standard_version", json!(999)),
                ("/imports/0/text", json!("")),
                ("/imports/0/name", json!("std:string")),
            ],
        );
        let (id, f) = image["functions"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .find(|(_, f)| {
                f.pointer("/body/instructions/3/op")
                    .is_some_and(|op| op == "read_line")
                    || f.pointer("/body/1/op/bind/value/op/read_line").is_some()
            })
            .unwrap();
        let path = format!("/functions/{id}");
        if machine {
            let ops = format!("{path}/body/instructions");
            reject_edits(
                &image,
                &[
                    (&format!("{path}/declaration/start"), json!(0)),
                    (&format!("{ops}/3/origin/1/start"), json!(0)),
                    (&format!("{ops}/2/op/load"), json!(0)),
                    (&format!("{ops}/5/op/load"), json!(1)),
                    (&format!("{path}/body/slots/2/mutable"), json!(true)),
                ],
            );
        } else {
            let bind = format!("{path}/body/1/op/bind");
            let parameter = f["signature"]["parameters"][0]["binding"].clone();
            reject_edits(
                &image,
                &[
                    (&format!("{path}/span/start"), json!(0)),
                    (&format!("{bind}/value/start"), json!(0)),
                    (&format!("{bind}/value/op/read_line/op/read"), parameter),
                    (&format!("{path}/body/0/op/bind/borrowed"), json!(false)),
                    (&format!("{bind}/mutable"), json!(true)),
                    (&format!("{bind}/value/id"), json!(32768)),
                    (&format!("{bind}/declaration/id"), json!(8192)),
                ],
            );
        }
        let check = |data: &[u8]| {
            if machine {
                load_vm(data).err()
            } else {
                load_ir(data).err()
            }
        };
        bytes.resize(2 * 1024 * 1024, b' ');
        assert_eq!(check(&bytes), None);
        bytes.push(b' ');
        assert_eq!(check(&bytes), Some("image too large"));
    }
}
