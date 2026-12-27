#[path = "support/process.rs"]
mod process;
const NATIVE: bool = false;
const ENCODER: Option<fn(&str) -> Vec<u8>> = None;
const QBE: bool = true;
const LLVM: bool = false;
include!("support/generated_output.rs");

#[test]
fn qbe_relocates_addresses_in_call_and_database_tables_only() {
    use cerune_lang::codegen::qbe::{self, Target};
    use std::num::NonZeroU32;
    let source = include_str!("../examples/sqlite/app/table_count.ceru");
    let program = cerune_lang::compile_to_ir(source).unwrap();
    let limit = NonZeroU32::new(128).unwrap();
    for (target, bytes, table) in [
        (
            Target::X86_64UnknownLinuxGnu,
            r#"section ".rodata" "#,
            r#"section ".data.rel.ro" "aw" "#,
        ),
        (
            Target::X86_64PcWindowsMsvc,
            r#"section ".rdata" "#,
            r#"section ".rdata" "#,
        ),
    ] {
        let il = qbe::emit_qbe_with_call_limit(&program, target, limit).unwrap();
        for name in ["cerune_call_site_", "cerune_db_site_", "cerune_db_labels"] {
            let prefix = format!("{table}data ${name}");
            assert!(
                il.lines()
                    .any(|line| line.starts_with(&prefix) && line.contains("l $")),
                "missing {prefix} for {target:?}"
            );
        }
        assert!(il.contains(&format!("{bytes}data $cerune_db_label_0 ")));
        if target == Target::X86_64UnknownLinuxGnu {
            for line in il.lines().filter(|line| line.starts_with("section ")) {
                assert_eq!(line.starts_with(table), line.contains("l $"), "{line}");
            }
        }
    }
}

mod call_depth {
    const ROUTE: &str = "qbe";
    include!("call_depth/generated.rs");
}
