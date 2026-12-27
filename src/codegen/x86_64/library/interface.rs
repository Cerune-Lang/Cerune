use super::{Abi, Library};
use crate::ir::Type;

fn c_type(ty: &Type) -> String {
    match ty {
        Type::Bool => "bool".into(),
        Type::F32 => "float".into(),
        Type::F64 => "double".into(),
        Type::Integer(t) => format!(
            "{}int{}_t",
            if t.is_signed() { "" } else { "u" },
            t.bit_width()
        ),
        _ => unreachable!("validated scalar type"),
    }
}

fn name(ty: &Type) -> &'static str {
    match ty {
        Type::Bool => "bool",
        Type::F32 => "f32",
        Type::F64 => "f64",
        Type::Integer(t) => t.name(),
        _ => unreachable!("validated scalar type"),
    }
}

impl Library {
    /// C11 declarations for the selected symbols, in selection order.
    pub fn c_header(&self) -> String {
        use std::fmt::Write;
        let mut header = String::from("#include <stdbool.h>\n#include <stdint.h>\n\n");
        for export in &self.exports {
            let mut params = export.parameters.iter().map(c_type).collect::<Vec<_>>();
            let result = c_type(&export.result);
            let returns = if export.checked() {
                params.push(format!("{result} *"));
                "const char *".to_owned()
            } else {
                if params.is_empty() {
                    params.push("void".to_owned());
                }
                result + " "
            };
            writeln!(header, "{returns}{}({});", export.symbol, params.join(", ")).unwrap();
        }
        header
    }

    /// Source type, public symbol and declaration span. No source text or addresses.
    pub fn export_manifest(&self) -> String {
        use serde_json::json;
        let exports = self.exports.iter().map(|e| json!({
            "name": e.name, "symbol": e.symbol, "function": e.function_id.0,
            "parameters": e.parameters.iter().map(name).collect::<Vec<_>>(),
            "result": name(&e.result), "origin": {
                "file": e.span.source_id().index(), "start": e.span.start(), "end": e.span.end()
            }
        })).collect::<Vec<_>>();
        let options = self.options;
        let abi = match options.abi {
            Abi::Direct => "direct",
            Abi::Checked => "checked",
        };
        let manifest = json!({
            "schema":"cerune-native-library-v1", "target":options.target.triple(),
            "abi":abi, "ssa":options.ssa, "reuse_loads":options.reuse_loads,
            "annotate_origins":options.annotate_origins, "exports":exports
        });
        format!("{manifest}\n")
    }
}
