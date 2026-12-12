use super::super::{Target, ir::Module};
use std::fmt::Write;
pub(in crate::codegen::llvm) fn adapt(entry: &str, m: &Module) -> String {
    let value = super::super::files::entry::adapt(entry)
        .replace("{ i64, ptr }", "{ i64, ptr, ptr, ptr, ptr }")
        .replace("@cerune.files.parse", "@cerune.process.parse");
    let mut calls = String::new();
    if super::used(m) {
        calls.push_str("  %config = extractvalue { i64, ptr, ptr, ptr, ptr } %configuration, 2\n  call void @cerune.process.connect(ptr %config)\n");
    }
    if !m.database_element_widths.is_empty() {
        calls.push_str("  %db.config = extractvalue { i64, ptr, ptr, ptr, ptr } %configuration, 3\n  call void @cerune.db.connect(ptr %db.config)\n");
    }
    if m.has_tcp {
        calls.push_str("  %tcp.config = extractvalue { i64, ptr, ptr, ptr, ptr } %configuration, 4\n  call void @cerune.tcp.connect(ptr %tcp.config)\n");
    }
    if super::super::files::used(m) {
        calls.push_str("  call void @cerune.files.connect_optional(ptr %root)\n");
    }
    calls.push_str("  %result = call i32 @cerune.program()\n");
    if super::super::files::used(m) {
        calls.push_str("  call void @cerune.files.disconnect()\n");
    }
    if m.has_tcp {
        calls.push_str("  %tcp.ctx = load ptr, ptr @cerune.tcp.context\n  call void @cerune_tcp_v1_destroy(ptr %tcp.ctx)\n");
    }
    if !m.database_element_widths.is_empty() {
        calls.push_str("  %db.context = load ptr, ptr @cerune.db.context\n  call void @cerune_db_v1_close(ptr %db.context)\n");
    }
    if super::used(m) {
        calls.push_str("  %destroyed = call i32 @cerune_process_v1_destroy(ptr @cerune.process.context)\n  call void @cerune.process.check(i32 %destroyed, i32 0, ptr @cerune.process.host)\n");
    }
    value.replace("  call void @cerune.files.connect_optional(ptr %root)\n  %result = call i32 @cerune.program()\n  call void @cerune.files.disconnect()\n", &calls)
}
pub(in crate::codegen::llvm) fn support(m: &Module, out: &mut String) {
    let windows = m.target == Some(Target::X86_64PcWindowsMsvc);
    for word in [
        "configure",
        if m.has_tcp {
            "missing-value"
        } else {
            "invalid-root"
        },
        "unknown-setting",
        "duplicate-setting",
        "missing-delimiter",
    ] {
        super::data(out, &format!("@cerune.process.{word}"), word);
    }
    super::data(
        out,
        "@cerune.process.startup.format",
        if super::used(m) {
            "cerune-process-startup-v1 phase=%s code=%s origin=host\n"
        } else if !m.database_element_widths.is_empty() {
            "cerune-db-startup-v1 phase=%s code=%s origin=host\n"
        } else {
            "cerune-tcp-startup-v1 phase=%s code=%s origin=host\n"
        },
    );
    for (name, value) in [
        ("marker", "--cerune-runtime-v1"),
        ("root.option", "--file-root"),
        ("config.option", "--process-config"),
        ("db.option", "--db-config"),
        ("tcp.option", "--tcp-config"),
        ("delimiter", "--"),
        ("mode", "rb"),
    ] {
        if windows {
            write!(
                out,
                "@cerune.process.{name} = private constant [{} x i16] [",
                value.len() + 1
            )
            .unwrap();
            for (i, b) in value.bytes().chain([0]).enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write!(out, "i16 {b}").unwrap();
            }
            out.push_str("]\n");
        } else {
            super::data(out, &format!("@cerune.process.{name}"), value);
        }
    }
    for decl in [
        "declare i64 @fread(ptr, i64, i64, ptr)\n",
        "declare i32 @fclose(ptr)\n",
        "declare i32 @ferror(ptr)\n",
        if windows {
            "declare ptr @_wfopen(ptr, ptr)\n"
        } else {
            "declare ptr @fopen(ptr, ptr)\n"
        },
        if windows {
            "declare i32 @wcscmp(ptr, ptr)\n"
        } else {
            "declare i32 @strcmp(ptr, ptr)\n"
        },
    ] {
        if !out.contains(decl) {
            out.push_str(decl);
        }
    }
    out.push_str(
        &include_str!("parse.ll")
            .replace(
                "@DATABASE@",
                &(!m.database_element_widths.is_empty()).to_string(),
            )
            .replace("@PROCESSES@", &super::used(m).to_string())
            .replace(
                "@MISSING_VALUE@",
                if m.has_tcp {
                    "missing-value"
                } else {
                    "invalid-root"
                },
            )
            .replace("@TCP@", &m.has_tcp.to_string())
            .replace("@CHAR@", if windows { "i16" } else { "i8" })
            .replace("@CMP@", if windows { "wcscmp" } else { "strcmp" })
            .replace(
                "@FILES@",
                if super::super::files::used(m) {
                    "true"
                } else {
                    "false"
                },
            ),
    );
    if super::used(m) {
        out.push_str(
            &include_str!("connect.ll")
                .replace("@OPEN@", if windows { "_wfopen" } else { "fopen" })
                .replace("@TARGET@", if windows { "1" } else { "2" }),
        );
    }
    let write = if windows {
        "  call i32 @_write(i32 2, ptr %text, i32 %count)"
    } else {
        "  %wide = zext i32 %count to i64\n  call i64 @write(i32 2, ptr %text, i64 %wide)"
    };
    out.push_str(&include_str!("startup-failure.ll").replace("@WRITE@", write));
    if super::used(m) {
        out.push_str(&include_str!("failure.ll").replace("@WRITE@", write));
    }
    if m.has_tcp {
        super::data(
            out,
            "@cerune.tcp.startup.format",
            "cerune-tcp-startup-v1 phase=%s code=%s origin=host\n",
        );
        out.push_str(
            &include_str!("startup-failure.ll")
                .replace("@cerune.process.", "@cerune.tcp.")
                .replace("@WRITE@", write),
        );
        out.push_str(
            &include_str!("failure.ll")
                .replace("@cerune.process.", "@cerune.tcp.")
                .replace("@WRITE@", write),
        );
    }
}
