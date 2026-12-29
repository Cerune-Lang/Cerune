use super::{
    Target,
    ir::{Instruction, Module},
    process::{data, field},
};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn support(m: &Module, with_trace: bool, out: &mut String) {
    if !m.has_tcp {
        return;
    }
    let target = m.target.expect("TCP target");
    let windows = target == Target::X86_64PcWindowsMsvc;
    let trace = if with_trace {
        "  call $cerune_trace_v1_tcp(l %ctx, l $cerune_tcp_v1_trace_row)\n"
    } else {
        ""
    };
    out.push_str(&include_str!("tcp/perform.ssa").replace("@TRACE@", trace));
    let lease = m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
        .any(|i| matches!(i, Instruction::Tcp {operation,..} if operation.uses_lease()));
    out.push_str(
        &include_str!("tcp/connect.ssa")
            .replace(
                "@TCP_CREATE@",
                if lease {
                    "cerune_tcp_v1_create_lease"
                } else {
                    "cerune_tcp_v1_create"
                },
            )
            .replace("@OPEN@", if windows { "_wfopen" } else { "fopen" })
            .replace("@TARGET@", if windows { "1" } else { "2" }),
    );
    data(m, out, "cerune_tcp_host", " origin=host\n");
    data(m, out, "cerune_tcp_format", "cerune-tcp-abi-v1 status=%u%s");
    for word in [
        "open-config",
        "allocation-failed",
        "read-config",
        "config-too-large",
        "invalid-config",
    ] {
        data(
            m,
            out,
            &format!("cerune_tcp_{}", word.replace('-', "_")),
            word,
        );
    }
    let types: BTreeSet<_> = m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
        .filter_map(|i| match i {
            Instruction::Tcp { outcome_type, .. } => Some(*outcome_type),
            _ => None,
        })
        .collect();
    for id in types {
        outcome(m, id, out);
    }
}

fn outcome(m: &Module, id: usize, out: &mut String) {
    let status = field(m, id, "status");
    let status_id = status.named.unwrap();
    let variants = m.type_definitions[status_id].variants.as_ref().unwrap();
    let tags = crate::runtime::net::language::STATUS
        .map(|label| format!("l {}", variants.iter().position(|s| s == label).unwrap()));
    let size = tags.len();
    writeln!(
        out,
        "section \"{}\" data $cerune_tcp_tags_{id} = align 8 {{ {} }}",
        m.target.unwrap().read_only_section(),
        tags.join(", ")
    )
    .unwrap();
    writeln!(out,"function $cerune_tcp_run_{id}(l %out, l %op, l %name, l %count, l %send, l %caller, l %local, l %failure, l %failure_len) {{
@start
  %result =l alloc8 32
  call $memset(l %out, w 0, l {})
  jnz %caller, @use_caller, @use_local
@use_caller
  jmp @run
@use_local
  jmp @run
@run
  %site =l phi @use_caller %caller, @use_local %local
  %bytes =l call $cerune_tcp_perform(l %op, l %name, l %count, l %send, l %site, l %result, l %failure, l %failure_len)
  %code =l loadl %result
  %valid =w cultl %code, {size}
  jnz %valid, @convert, @invalid
@invalid
  %text =l add %site, 32
  call $cerune_tcp_fail(w 1, l %text)
  hlt
@convert
  %offset =l mul %code, 8
  %tag_ptr =l add $cerune_tcp_tags_{id}, %offset
  %tag =l loadl %tag_ptr
  %status_slot =l add %out, {}
  storel %tag, %status_slot",m.type_definitions[id].size,status.offset+field(m,status_id,"$tag").offset).unwrap();
    let fields = &m.type_definitions[id].fields;
    if fields.len() > 2 {
        writeln!(
            out,
            "  %bytes_slot =l add %out, {}\n  storel %bytes, %bytes_slot",
            field(m, id, "bytes").offset
        )
        .unwrap();
    }
    for (i, name) in ["requested", "transferred", "eof"]
        .iter()
        .take(fields.len() - 1)
        .enumerate()
    {
        writeln!(out,"  %{name}_ptr =l add %result, {}\n  %{name} =l loadl %{name}_ptr\n  %{name}_slot =l add %out, {}\n  {} %{name}, %{name}_slot",(i+1)*8,m.type_definitions[id].fields[i+1].offset,if *name=="eof" {"storew"} else {"storel"}).unwrap();
    }
    out.push_str("  ret\n}\n");
}
