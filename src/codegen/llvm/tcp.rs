use super::{
    Target,
    emit::type_name,
    ir::{Instruction, Module, Origin, Type},
    process::{data, definition, field},
};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn site_name(origin: Origin) -> String {
    let Origin::Source { node_id, span } = origin else {
        unreachable!()
    };
    format!(
        "@cerune.tcp.site.{}.{}.{}.{}",
        span.source_id().index(),
        node_id.0,
        span.start(),
        span.end()
    )
}

pub(super) fn support(m: &Module, with_trace: bool, out: &mut String) {
    if !m.has_tcp {
        return;
    }
    if with_trace {
        out.push_str("declare void @cerune_trace_v1_tcp(ptr,ptr)\ndeclare i32 @cerune_tcp_v1_trace_row(ptr,ptr,ptr)\n");
    }
    let trace = if with_trace {
        "  call void @cerune_trace_v1_tcp(ptr %ctx, ptr @cerune_tcp_v1_trace_row)\n"
    } else {
        ""
    };
    out.push_str(&include_str!("tcp/perform.ll").replace("@TRACE@", trace));
    let windows = m.target == Some(Target::X86_64PcWindowsMsvc);
    out.push_str(if windows {
        include_str!("tcp/windows.ll")
    } else {
        include_str!("tcp/linux.ll")
    });
    out.push_str(
        &include_str!("tcp/connect.ll")
            .replace("@OPEN@", if windows { "_wfopen" } else { "fopen" })
            .replace("@TARGET@", if windows { "1" } else { "2" }),
    );
    data(out, "@cerune.tcp.host", " origin=host\n");
    data(out, "@cerune.tcp.format", "cerune-tcp-abi-v1 status=%u%s");
    for word in [
        "open-config",
        "allocation-failed",
        "read-config",
        "config-too-large",
        "invalid-config",
    ] {
        data(out, &format!("@cerune.tcp.{word}"), word);
    }
    let mut types = BTreeSet::new();
    let mut emitted = BTreeSet::new();
    for i in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        match &i.instruction {
            Instruction::Tcp { outcome_type, .. } => {
                types.insert(*outcome_type);
            }
            Instruction::Call { function_id, .. } if m.source_functions[*function_id] => {}
            _ => continue,
        }
        if let Origin::Source { node_id, span } = i.origin {
            let site = site_name(i.origin);
            if emitted.insert(site.clone()) {
                data(
                    out,
                    &format!("{site}.text"),
                    &format!(
                        " node={}{} bytes={}..{}\n",
                        node_id.0,
                        span.source_id().record_field(),
                        span.start(),
                        span.end()
                    ),
                );
                writeln!(out,"{site} = private constant %cerune.tcp.site {{ %cerune.tcp.origin {{ i64 {}, i64 {}, i64 {}, i64 {} }}, ptr {site}.text }}",node_id.0,span.source_id().index(),span.start(),span.end()).unwrap();
            }
        }
    }
    for id in types {
        outcome(m, id, out);
    }
}

fn outcome(m: &Module, id: usize, out: &mut String) {
    let ty = type_name(&Type::Named(id), m);
    let status = field(m, id, "status");
    let Type::Named(status_id) = definition(m, id).fields[status] else {
        unreachable!()
    };
    let variants = definition(m, status_id).variants.as_ref().unwrap();
    let tags = crate::runtime::net::language::STATUS
        .map(|label| format!("i64 {}", variants.iter().position(|s| s == label).unwrap()));
    let size = tags.len();
    writeln!(
        out,
        "@cerune.tcp.tags.{id} = private constant [{size} x i64] [{}]",
        tags.join(", ")
    )
    .unwrap();
    writeln!(out,"define internal {ty} @cerune.tcp.run.{id}(i64 %op, %cerune.string %name, i64 %count, %cerune.array %send, ptr %site, ptr %failure) {{\nentry:
  %text.slot = getelementptr %cerune.tcp.site, ptr %site, i32 0, i32 1
  %text = load ptr, ptr %text.slot
  %result = alloca %cerune.tcp.result
  %bytes = call %cerune.array @cerune.tcp.perform(i64 %op, %cerune.string %name, i64 %count, %cerune.array %send, ptr %site, ptr %text, ptr %failure, ptr %result)
  %record = load %cerune.tcp.result, ptr %result
  %code = extractvalue %cerune.tcp.result %record, 0
  %valid = icmp ult i64 %code, {size}
  br i1 %valid, label %convert, label %invalid
invalid:
  call void @cerune.tcp.fail(i32 1, ptr %text)
  unreachable
convert:
  %tag.ptr = getelementptr [{size} x i64], ptr @cerune.tcp.tags.{id}, i64 0, i64 %code
  %tag = load i64, ptr %tag.ptr
  %a = insertvalue {ty} zeroinitializer, i64 %tag, {status}, {}
  %b = insertvalue {ty} %a, %cerune.array %bytes, {}
  %requested = extractvalue %cerune.tcp.result %record, 1
  %c = insertvalue {ty} %b, i64 %requested, {}
  %transferred = extractvalue %cerune.tcp.result %record, 2
  %d = insertvalue {ty} %c, i64 %transferred, {}
  %eof = extractvalue %cerune.tcp.result %record, 3
  %closed = icmp ne i64 %eof, 0
  %value = insertvalue {ty} %d, i1 %closed, {}
  ret {ty} %value\n}}", field(m,status_id,"$tag"),field(m,id,"bytes"),field(m,id,"requested"),field(m,id,"transferred"),field(m,id,"eof")).unwrap();
}
