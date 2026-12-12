use super::super::{Target, ir::Module};
use std::fmt::Write;
pub(in crate::codegen::qbe) fn adapt(entry: &str, m: &Module) -> String {
    let entry = super::super::files::entry::adapt(entry)
        .replace(
            "  %root_slot =l alloc8 8",
            "  %root_slot =l alloc8 8\n  %config_slot =l alloc8 8\n  %db_slot =l alloc8 8\n  %tcp_slot =l alloc8 8",
        )
        .replace(
            "$cerune_files_parse(w %argc, l %argv, l %root_slot)",
            "$cerune_process_parse(w %argc, l %argv, l %root_slot, l %config_slot, l %db_slot, l %tcp_slot)",
        );
    let mut calls = String::new();
    if super::used(m) {
        calls.push_str(
            "  %config =l loadl %config_slot\n  call $cerune_process_connect(l %config)\n",
        );
    }
    if !m.database_element_widths.is_empty() {
        calls.push_str("  %db_config =l loadl %db_slot\n  call $cerune_db_connect(l %db_config)\n");
    }
    if m.has_tcp {
        calls.push_str(
            "  %tcp_config =l loadl %tcp_slot\n  call $cerune_tcp_connect(l %tcp_config)\n",
        );
    }
    if super::super::files::used(m) {
        calls.push_str("  call $cerune_files_connect_optional(l %root)\n");
    }
    calls.push_str("  %result =w call $cerune_program()\n");
    if super::super::files::used(m) {
        calls.push_str("  call $cerune_files_disconnect()\n");
    }
    if m.has_tcp {
        calls.push_str(
            "  %tcp_ctx =l loadl $cerune_tcp_context\n  call $cerune_tcp_v1_destroy(l %tcp_ctx)\n",
        );
    }
    if !m.database_element_widths.is_empty() {
        calls.push_str("  %db_context =l loadl $cerune_db_context\n  call $cerune_db_v1_close(l %db_context)\n");
    }
    if super::used(m) {
        calls.push_str("  %destroyed =w call $cerune_process_v1_destroy(l $cerune_process_context)\n  call $cerune_process_check(w %destroyed, w 0, l $cerune_process_host)\n");
    }
    entry.replace("  call $cerune_files_connect_optional(l %root)\n  %result =w call $cerune_program()\n  call $cerune_files_disconnect()\n",&calls)
}
pub(in crate::codegen::qbe) fn support(m: &Module, s: &mut String) {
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
        super::data(
            m,
            s,
            &format!("cerune_process_label_{}", word.replace('-', "_")),
            word,
        );
    }
    super::data(
        m,
        s,
        "cerune_process_startup_format",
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
        ("root_option", "--file-root"),
        ("config_option", "--process-config"),
        ("db_option", "--db-config"),
        ("tcp_option", "--tcp-config"),
        ("delimiter", "--"),
        ("mode", "rb"),
    ] {
        let name = format!("cerune_process_{name}");
        if windows {
            write!(
                s,
                "section \"{}\" data ${name} = align 2 {{ ",
                m.target.unwrap().read_only_section()
            )
            .unwrap();
            for (i, b) in value.encode_utf16().chain([0]).enumerate() {
                if i > 0 {
                    s.push_str(", ");
                }
                write!(s, "h {b}").unwrap();
            }
            s.push_str(" }\n");
        } else {
            super::data(m, s, &name, value);
        }
    }
    s.push_str(
        &include_str!("parse.ssa")
            .replace(
                "@DATABASE@",
                if m.database_element_widths.is_empty() {
                    "0"
                } else {
                    "1"
                },
            )
            .replace("@PROCESSES@", if super::used(m) { "1" } else { "0" })
            .replace("@TCP@", if m.has_tcp { "1" } else { "0" })
            .replace(
                "@MISSING@",
                if m.has_tcp {
                    "missing_value"
                } else {
                    "invalid_root"
                },
            )
            .replace("@CMP@", if windows { "wcscmp" } else { "strcmp" })
            .replace("@LOAD@", if windows { "loaduh" } else { "loadub" })
            .replace("@STEP@", if windows { "2" } else { "1" })
            .replace(
                "@FILES@",
                if super::super::files::used(m) {
                    "1"
                } else {
                    "0"
                },
            ),
    );
    if super::used(m) {
        s.push_str(
            &include_str!("connect.ssa")
                .replace("@TARGET@", if windows { "1" } else { "2" })
                .replace("@OPEN@", if windows { "_wfopen" } else { "fopen" }),
        );
    }
    let write = if windows {
        "  call $_write(w 2, l %text, w %count)"
    } else {
        "  %wide =l extuw %count\n  call $write(w 2, l %text, l %wide)"
    };
    s.push_str(&include_str!("stop.ssa").replace("@WRITE@", write));
    s.push_str(include_str!("startup-failure.ssa"));
    if super::used(m) {
        s.push_str(include_str!("failure.ssa"));
    }
    if m.has_tcp {
        super::data(
            m,
            s,
            "cerune_tcp_startup_format",
            "cerune-tcp-startup-v1 phase=%s code=%s origin=host\n",
        );
        s.push_str(
            &include_str!("startup-failure.ssa")
                .replace("cerune_process_startup", "cerune_tcp_startup"),
        );
        s.push_str(
            &include_str!("failure.ssa")
                .replace("cerune_process_fail", "cerune_tcp_fail")
                .replace("cerune_process_format", "cerune_tcp_format"),
        );
    }
}
