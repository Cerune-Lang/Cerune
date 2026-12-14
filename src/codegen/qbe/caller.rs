use super::ir::{FailureOrigin, Instruction, Module};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn site_name(o: FailureOrigin) -> String {
    format!(
        "cerune_caller_{}_{}_{}_{}",
        o.span.source_id().index(),
        o.node.0,
        o.span.start(),
        o.span.end()
    )
}

pub(super) fn emit(m: &Module, with_trace: bool, out: &mut String) {
    if !m.has_tcp && !m.has_clock {
        return;
    }
    let target = m.target.expect("host call target");
    if m.has_clock && !with_trace {
        let other = super::files::used(m)
            || super::process::used(m)
            || m.has_tcp
            || !m.database_element_widths.is_empty();
        writeln!(
            out,
            "export data $cerune_clock_v1_settings = {{ b {} }}",
            u8::from(other)
        )
        .unwrap();
    }
    let mut sites = BTreeSet::new();
    for i in m
        .instructions
        .iter()
        .chain(m.functions.iter().flat_map(|f| &f.instructions))
    {
        let origin = match i {
            Instruction::Tcp { origin, .. } | Instruction::MonotonicNs { origin, .. } => *origin,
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
}
