use super::{
    Target,
    ir::{Module, Origin, Type},
};
use std::fmt::Write;

pub(super) fn site(origin: Origin, out: &mut String) {
    write!(
        out,
        "&(const cerune_tcp_site){{{{{}ULL,{}ULL,{}ULL,{}ULL}}, ",
        origin.node_id.0,
        origin.span.source_id().index(),
        origin.span.start(),
        origin.span.end()
    )
    .unwrap();
    super::failure::literal(origin, out);
    out.push('}');
}
pub(super) fn support(m: &Module, types: &[usize], with_trace: bool) -> String {
    let (target, guard) = match m.process_target.expect("TCP requires a target") {
        Target::X86_64PcWindowsMsvc => (1, "!defined(_WIN32) || !defined(_M_X64)"),
        Target::X86_64UnknownLinuxGnu => (2, "!defined(__linux__) || !defined(__x86_64__)"),
    };
    let mut out = format!(
        "\n#if {guard}\n#error Cerune_TCP_runtime_target_mismatch\n#endif\n#define CERUNE_TCP_TARGET {target}\n"
    );
    out.push_str(include_str!("../../runtime/net/abi/cerune_tcp_v1.h"));
    let trace = if with_trace {
        "    cerune_trace_tcp(cerune_tcp_context, cerune_tcp_v1_trace_row);\n"
    } else {
        ""
    };
    out.push_str(&include_str!("tcp/runtime.c.inc").replace("@TRACE@", trace));
    for &id in types {
        let result = super::emit::c_type(&Type::Named(id), m);
        let field = super::lower::storage_field_name;
        let status = field("status");
        let Type::Named(tag) = m
            .definition(id)
            .fields
            .iter()
            .find(|f| f.name == status)
            .unwrap()
            .ty
        else {
            unreachable!()
        };
        let variants = m.definition(tag).variants.as_ref().unwrap();
        writeln!(out,"static {result} cerune_tcp_run_{id}(uint64_t op, cerune_string name, uint64_t count, cerune_dynamic_array send, const cerune_tcp_site *site, const char *allocation_site) {{").unwrap();
        writeln!(
            out,
            "    {result} result = {{0}};\n    cerune_tcp_result_v1 r = {{0}};"
        )
        .unwrap();
        writeln!(
            out,
            "    result.{} = cerune_tcp_execute(op, name, count, send, site, allocation_site, &r);",
            field("bytes")
        )
        .unwrap();
        writeln!(out, "    switch (r.status) {{").unwrap();
        for (i, name) in crate::runtime::net::language::STATUS.iter().enumerate() {
            let index = variants.iter().position(|v| v == name).unwrap();
            writeln!(
                out,
                "    case {i}: result.{status}.{} = {index}; break;",
                field("$tag")
            )
            .unwrap();
        }
        out.push_str("    default: cerune_tcp_check(1, site->text);\n    }\n");
        for f in ["requested", "transferred", "eof"] {
            writeln!(out, "    result.{} = r.{f};", field(f)).unwrap();
        }
        out.push_str("    return result;\n}\n");
    }
    out
}
