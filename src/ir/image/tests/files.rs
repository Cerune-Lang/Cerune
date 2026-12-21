use super::*;
use serde_json::json;

#[test]
fn check_file_origins_and_operands_even_when_unused() {
    for module in ["std:fs", "std:fs::bytes"] {
        let (ir, vm) = save(&format!(r#"import "{module}" as fs; print(7);"#));
        for (bytes, machine) in [(ir, false), (vm, true)] {
            let image: Json = serde_json::from_slice(&bytes).unwrap();
            let (key, version) = if machine {
                ("vm_format_version", 33)
            } else {
                ("format_version", 38)
            };
            assert_eq!(image[key], version);
            reject_edits(
                &image,
                &[
                    (&format!("/{key}"), json!(version - 1)),
                    ("/imports/0/standard_version", json!(999)),
                    ("/imports/0/text", json!("")),
                    ("/imports/0/name", json!("std:io")),
                ],
            );
            let mut checked = 0;
            for (id, f) in image["functions"].as_array().unwrap().iter().enumerate() {
                let body = format!("/functions/{id}/body");
                let steps = format!("{body}/instructions");
                if f.pointer("/body/instructions/6/op/file_read").is_some() {
                    reject_edits(
                        &image,
                        &[
                            (&format!("{steps}/6/origin/1/start"), json!(0)),
                            (&format!("{steps}/4/op/load"), json!(0)),
                            (&format!("{steps}/5/op/load"), json!(1)),
                            (&format!("{steps}/8/op/load"), json!(0)),
                        ],
                    );
                } else if f
                    .pointer("/body/instructions/9/op/file_write_new")
                    .is_some()
                {
                    reject_edits(
                        &image,
                        &[
                            (&format!("{steps}/9/origin/1/start"), json!(0)),
                            // Still inside the wrapper, but omits the statement terminator.
                            (
                                &format!("{steps}/9/origin/1/end"),
                                json!(
                                    f["body"]["instructions"][9]["origin"][1]["end"]
                                        .as_u64()
                                        .unwrap()
                                        - 1
                                ),
                            ),
                            (&format!("{steps}/6/op/load"), json!(4)),
                            (&format!("{steps}/7/op/load"), json!(3)),
                            (&format!("{steps}/10/op/load"), json!(0)),
                        ],
                    );
                } else if f.pointer("/body/2/op/bind/value/op/file_read").is_some() {
                    let read = format!("{body}/2/op/bind/value");
                    let param = &f["body"][0]["op"]["bind"]["value"]["op"]["read"];
                    reject_edits(
                        &image,
                        &[
                            (&format!("{read}/start"), json!(0)),
                            (
                                &format!("{read}/op/file_read/args/0/op/read"),
                                param.clone(),
                            ),
                            (&format!("{body}/2/op/bind/mutable"), json!(true)),
                        ],
                    );
                } else if let Some(write) = f.pointer("/body/3/op/file_write_new") {
                    let args = format!("{body}/3/op/file_write_new/args");
                    let data = &write["args"][1]["op"]["read"];
                    let name = &write["args"][0]["op"]["read"];
                    reject_edits(
                        &image,
                        &[
                            (&format!("{body}/3/start"), json!(0)),
                            (
                                &format!("{body}/3/end"),
                                json!(f["body"][3]["end"].as_u64().unwrap() - 1),
                            ),
                            (&format!("{args}/0/op/read"), data.clone()),
                            (&format!("{args}/1/op/read"), name.clone()),
                        ],
                    );
                } else {
                    continue;
                }
                checked += 1;
            }
            assert_eq!(checked, 2);
        }
    }
}
