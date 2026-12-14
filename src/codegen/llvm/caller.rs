use super::ir::{Instruction, Module, Origin};
use super::process::data;
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn site_name(origin: Origin) -> String {
    let Origin::Source { node_id, span } = origin else {
        unreachable!()
    };
    format!(
        "@cerune.caller.{}.{}.{}.{}",
        span.source_id().index(),
        node_id.0,
        span.start(),
        span.end()
    )
}

pub(super) fn emit(m: &Module, with_trace: bool, out: &mut String) {
    if !m.has_tcp && !m.has_clock {
        return;
    }
    out.push_str("%cerune.host.origin = type { i64, i64, i64, i64 }\n%cerune.host.site = type { %cerune.host.origin, ptr }\n");
    if m.has_clock {
        out.push_str("declare i64 @cerune_clock_v1_read(ptr,ptr)\n");
    }
    if m.has_clock && !with_trace {
        let other = super::files::used(m)
            || super::process::used(m)
            || m.has_tcp
            || !m.database_element_widths.is_empty();
        writeln!(
            out,
            "@cerune_clock_v1_settings = constant i8 {}",
            u8::from(other)
        )
        .unwrap();
    }
    let mut emitted = BTreeSet::new();
    for i in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        match &i.instruction {
            Instruction::Tcp { .. } | Instruction::MonotonicNs { .. } => {}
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
                writeln!(out,"{site} = private constant %cerune.host.site {{ %cerune.host.origin {{ i64 {}, i64 {}, i64 {}, i64 {} }}, ptr {site}.text }}",node_id.0,span.source_id().index(),span.start(),span.end()).unwrap();
            }
        }
    }
}
