use super::{
    Target,
    ir::{FailureOrigin, Instruction, Module},
    process::{data, field},
};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn site_name(o: FailureOrigin) -> String {
    format!(
        "cerune_tcp_site_{}_{}_{}_{}",
        o.span.source_id().index(),
        o.node.0,
        o.span.start(),
        o.span.end()
    )
}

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
    out.push_str(
        &include_str!("tcp/connect.ssa")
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
    let mut types = BTreeSet::new();
    let mut sites = BTreeSet::new();
    for i in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        let origin = match i {
            Instruction::Tcp {
                outcome_type,
                origin,
                ..
            } => {
                types.insert(*outcome_type);
                *origin
            }
            Instruction::Call {
                function_id,
                origin,
                ..
            } if m.source_functions[*function_id] => *origin,
            _ => continue,
        };
        let site = site_name(origin);
        if sites.insert(site.clone()) {
            let span = origin.span;
            write!(
                out,
                "section \"{}\" data ${site} = align 8 {{ l {}, l {}, l {}, l {}",
                target.read_only_section(),
                origin.node.0,
                span.source_id().index(),
                span.start(),
                span.end()
            )
            .unwrap();
            let text = format!(
                " node={}{} bytes={}..{}\n",
                origin.node.0,
                span.source_id().record_field(),
                span.start(),
                span.end()
            );
            for byte in text.bytes().chain([0]) {
                write!(out, ", b {byte}").unwrap();
            }
            out.push_str(" }\n");
        }
    }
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
  storel %tag, %status_slot
  %bytes_slot =l add %out, {}
  storel %bytes, %bytes_slot",m.type_definitions[id].size,status.offset+field(m,status_id,"$tag").offset,field(m,id,"bytes").offset).unwrap();
    for (i, name) in ["requested", "transferred", "eof"].iter().enumerate() {
        writeln!(out,"  %{name}_ptr =l add %result, {}\n  %{name} =l loadl %{name}_ptr\n  %{name}_slot =l add %out, {}\n  {} %{name}, %{name}_slot",(i+1)*8,field(m,id,name).offset,if *name=="eof" {"storew"} else {"storel"}).unwrap();
    }
    out.push_str("  ret\n}\n");
}
