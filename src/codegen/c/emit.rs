use super::ir::{BinaryOp, Expr, ExprKind, Module, PrintFormat, Statement, Type, UnaryOp};
use std::fmt::Write;

pub fn emit(module: &Module) -> String {
    emit_with_trace(module, false)
}

struct Emission<'a> {
    caller_site: bool,
    module: &'a Module,
    trace: bool,
    database: bool,
}

impl std::ops::Deref for Emission<'_> {
    type Target = Module;
    fn deref(&self) -> &Module {
        self.module
    }
}

pub(super) fn emit_with_trace(module: &Module, trace: bool) -> String {
    let support = required_support(module);
    let database = !support.databases.is_empty();
    let tcp = !support.tcp.is_empty();
    let emission = Emission {
        module,
        trace,
        database,
        caller_site: tcp || support.clock,
    };
    let module = &emission;
    let mut output = String::new();
    if support.clock {
        output.push_str(crate::codegen::clock::PREAMBLE);
    }
    let binary_files = support.binary_files;
    let files = support.files;
    let processes = !support.processes.is_empty();
    let process_types = support.processes.clone();
    if files {
        output.push_str("#ifndef _GNU_SOURCE\n#define _GNU_SOURCE\n#endif\n#include <limits.h>\n");
    }
    if module.call_limit.is_some() {
        output.push_str("#include <stdlib.h>\n#include <stddef.h>\n");
    }
    fn has_flush(s: &Statement) -> bool {
        match s {
            Statement::Flush { .. } => true,
            Statement::If {
                then_body,
                else_body,
                ..
            } => then_body.iter().chain(else_body).any(has_flush),
            Statement::While { body, .. } | Statement::For { body, .. } => {
                body.iter().any(has_flush)
            }
            _ => false,
        }
    }
    if module
        .statements
        .iter()
        .chain(module.functions.iter().flat_map(|f| &f.body))
        .any(has_flush)
    {
        output.push_str("#include <stdlib.h>\n#include <signal.h>\n");
    }
    let reads = support.input;
    let arguments = support.arguments || files || processes || database || tcp;
    let writes = super::output::used(module);
    let strings = module.uses_strings || support.strings || super::string::uses_type(module);
    if !support.conversions.is_empty() || support.nonfinite {
        output.push_str("#include <math.h>\n#include <float.h>\n");
    }

    if module_uses_bool(module) || strings || module.array_heap_limit.is_some() {
        output.push_str("#include <stdbool.h>\n");
    }

    output.push_str("#include <stdint.h>\n");
    if module.array_heap_limit.is_some() {
        output.push_str("#include <stddef.h>\n#include <string.h>\n#include <assert.h>\n");
    }
    output.push_str("#include <stdio.h>\n");
    if strings && module.array_heap_limit.is_none() {
        output.push_str("#include <stddef.h>\n#include <string.h>\n");
    }
    if writes || strings || module.array_heap_limit.is_some() {
        output.push_str("#ifdef _WIN32\n#include <io.h>\n#include <fcntl.h>\n#endif\n");
    }
    if module.string_heap_limit.is_some()
        || !module.array_types.is_empty()
        || support.any_numeric()
        || module.call_limit.is_some()
    {
        output.push_str("#include <stdlib.h>\n");
    }
    // Cerune evaluates floating-point operations separately. Clang and GCC can otherwise
    // contract a*b+c on FMA targets, depending on the language/FP mode.
    // Keep this visible in the emitted artifact, not just the test flags.
    output.push_str("#if defined(__clang__)\n#pragma clang fp contract(off)\n#elif defined(__GNUC__)\n#pragma GCC optimize (\"fp-contract=off\")\n#endif\n");
    output.push('\n');
    if module.trace {
        output.push_str(crate::codegen::trace::RUNTIME);
        output.push_str(include_str!("trace/helpers.c.inc"));
    }
    if module.caller_site {
        output.push_str(
            "typedef struct { uint64_t coords[4]; const char *text; } cerune_host_site;\n",
        );
    }
    if support.clock {
        if module.trace {
            output.push_str("#define CERUNE_CLOCK_TRACE 1\n");
        }
        output.push_str(crate::codegen::clock::RUNTIME);
    }
    let runtime_start = output.len();

    if module.string_heap_limit.is_some()
        || !module.array_types.is_empty()
        || support.any_numeric()
        || module.call_limit.is_some()
    {
        super::failure::emit(module.trace, &mut output);
    }
    if let Some(limit) = module.call_limit {
        output.push_str(&super::call::support(limit, module.trace));
    }
    let string_byte_at = support.string_byte_at;
    let string_from_utf8 = support.string_from_utf8;
    emit_i64_operation_support(&support, &mut output);
    if strings {
        output.push_str(super::string::SUPPORT);
        if string_byte_at {
            output.push_str(super::string::BYTE_AT);
        }
        if let Some(limit) = module.string_heap_limit {
            output.push_str(&super::heap::support(limit));
        }
    }

    if reads || arguments {
        output.push_str(super::utf8::SUPPORT);
    }
    if arguments {
        output.push_str(&super::arguments::support(
            module
                .string_heap_limit
                .expect("arguments use string ownership"),
        ));
    }
    if files {
        output.push_str(&super::files::support(
            module
                .string_heap_limit
                .expect("files use string ownership"),
            module.trace,
        ));
    }
    if reads {
        output.push_str(&super::input::support(
            module
                .string_heap_limit
                .expect("input uses string ownership"),
            module.trace,
        ));
    }
    if let Some(limit) = module.array_heap_limit {
        output.push_str(&super::array::support(limit));
        if (string_from_utf8 || database)
            && strings
            && let Some(str_limit) = module.string_heap_limit
        {
            output.push_str(&super::heap::from_utf8_bytes_support(str_limit));
            output.push_str(
                "static cerune_string cerune_string_from_utf8_bytes(cerune_dynamic_array arr, int64_t start, int64_t end, const char *origin) {\n\
                 \x20   int64_t length = end - start;\n\
                 \x20   cerune_string out = cerune_string_from_raw_bytes(NULL, length, origin);\n\
                 \x20   const int64_t *slots = arr.owner ? arr.owner->data : NULL;\n\
                 \x20   for (int64_t i = 0; i < length; ++i) ((unsigned char *)out.data)[i] = (unsigned char)slots[start + i];\n\
                 \x20   return out;\n\
                 }\n",
            );
        }
    } else if support.array_range_check {
        output.push_str(super::array::RANGE_CHECK);
    }
    if binary_files {
        output.push_str(super::files::BINARY);
    }
    if writes {
        output.push_str(&super::output::support(strings, module.trace));
    }
    let mut emitted_array_types = Vec::new();
    for ty in &module.array_types {
        let (Type::Array { element, .. } | Type::DynamicArray { element }) = ty else {
            unreachable!("array type collection only contains arrays")
        };
        if !type_uses_named(element) {
            emit_array_support_recursive(ty, module, &mut emitted_array_types, &mut output);
        }
    }

    for definition in &module.type_definitions {
        for field in &definition.fields {
            emit_array_support_recursive(&field.ty, module, &mut emitted_array_types, &mut output);
        }
        output.push_str("typedef struct cerune_type_");
        output.push_str(&definition.name);
        output.push('_');
        output.push_str(&definition.id.to_string());
        output.push_str(" {\n");
        for field in &definition.fields {
            output.push_str("    ");
            output.push_str(&c_type(&field.ty, module));
            output.push(' ');
            output.push_str(&field.name);
            output.push_str(";\n");
        }
        output.push_str("} cerune_type_");
        output.push_str(&definition.name);
        output.push('_');
        output.push_str(&definition.id.to_string());
        output.push_str(";\n\n");
    }

    for ty in &module.array_types {
        emit_array_support_recursive(ty, module, &mut emitted_array_types, &mut output);
    }

    for ty in &module.array_types {
        if let Type::DynamicArray { element } = ty {
            emit_dynamic_array_access(element, module, &mut output);
        }
    }
    if database {
        output.push_str(&super::database::support(
            module,
            &support.databases,
            module.trace,
        ));
    }
    if tcp {
        output.push_str(&super::tcp::support(module, &support.tcp, module.trace));
    }
    if processes {
        output.push_str(&super::process::support(module, &process_types));
    }
    if module.trace {
        // ここまでのruntimeテンプレートだけに停止時の保存を組み込みます。
        let runtime = output.split_off(runtime_start);
        output.push_str(&runtime.replace("_Exit(1);", "cerune_trace_exit();"));
    }
    for function in &module.functions {
        emit_function_signature(function, module, &mut output);
        output.push_str(";\n");
    }
    if !module.functions.is_empty() {
        output.push('\n');
    }

    for function in &module.functions {
        emit_function_signature(function, module, &mut output);
        output.push_str(" {\n");
        emit_temporaries(&function.temporaries, module, &mut output);
        emit_integer_scratch(&function.body, &mut output);
        for statement in &function.body {
            emit_statement(statement, 1, module, Some(function), &mut output);
        }
        if module.trace && function.source_function && function.return_type.is_none() {
            writeln!(
                output,
                "    {};",
                super::trace::function_event("return", function, None)
            )
            .unwrap();
        }
        output.push_str("}\n\n");
    }

    output.push_str(if arguments || module.trace || support.clock {
        "static int cerune_program(void) {\n"
    } else {
        "int main(void) {\n"
    });
    if database {
        output.push_str("    const cerune_db_site *cerune_db_caller = NULL;\n");
    }
    if module.caller_site {
        output.push_str("    const cerune_host_site *cerune_host_caller = NULL;\n");
    }
    if writes || strings || module.array_heap_limit.is_some() {
        // WindowsのテキストモードによるLFの書き換えを防ぎ、VMと同じバイトを出力します。
        output.push_str("#ifdef _WIN32\n    if (_setmode(_fileno(stdout), _O_BINARY) == -1) {\n        fputs(\"cerune: cannot set stdout to binary mode\\n\", stderr);\n        return 1;\n    }\n#endif\n");
    }
    emit_temporaries(&module.temporaries, module, &mut output);
    emit_integer_scratch(&module.statements, &mut output);

    for statement in &module.statements {
        emit_statement(statement, 1, module, None, &mut output);
    }

    if let Some(function_id) = module.explicit_main {
        let function = &module.functions[function_id];
        if module.call_limit.is_some() && function.source_function {
            output.push_str("    ");
            super::call::enter(function.id, None, &mut output);
            output.push_str(";\n");
        }
        if module.trace && function.source_function {
            writeln!(
                output,
                "    {};",
                super::trace::function_event("call", function, None)
            )
            .unwrap();
        }
        output.push_str("    ");
        output.push_str(&function_name(function.id, &function.name));
        output.push_str(match (database, module.caller_site) {
            (true, true) => "(NULL, NULL);\n",
            (false, false) => "();\n",
            _ => "(NULL);\n",
        });
        if module.call_limit.is_some() && function.source_function {
            output.push_str("    cerune_call_leave();\n");
        }
    }

    if module.call_limit.is_some() {
        output.push_str("    cerune_call_finish();\n");
    }
    output.push_str("    return 0;\n");
    output.push_str("}\n");

    if arguments {
        let entry = if processes || tcp || database {
            super::runtime_entry::emit(files, processes, tcp, database, support.tcp_lease)
        } else if files {
            super::files::entry()
        } else {
            super::arguments::ENTRY.to_owned()
        };
        if module.trace || support.clock {
            output.push_str(
                &entry
                    .replace("int main(", "static int cerune_entry(")
                    .replace("int wmain(", "static int cerune_entry("),
            );
        } else {
            output.push_str(&entry);
        }
    }
    if module.trace {
        writeln!(
            output,
            "#define CERUNE_HAS_TCP_TRACE 1\n#define CERUNE_HAS_DATABASE_TRACE 1\n#define CERUNE_HAS_DATABASE_CONFIG {}\n#define CERUNE_HAS_FILE_ROOT {}\n#define CERUNE_HAS_PROCESS_CONFIG {}\n#define CERUNE_HAS_TCP_CONFIG {}",
            u8::from(database),
            u8::from(files),
            u8::from(processes), u8::from(tcp)
        )
        .unwrap();
    } else if support.clock {
        writeln!(
            output,
            "#define CERUNE_CLOCK_OTHER_SETTINGS {}",
            u8::from(files || processes || tcp || database)
        )
        .unwrap();
    }
    if module.trace || support.clock {
        let entry = if module.trace {
            crate::codegen::trace::ENTRY
        } else {
            crate::codegen::clock::ENTRY
        };
        output.push_str(&entry.replace(
            "CERUNE_PROGRAM_ENTRY",
            if arguments {
                "cerune_entry(argc, argv)"
            } else {
                "cerune_program()"
            },
        ));
    }
    output
}

fn emit_function_signature(function: &super::ir::Function, module: &Emission, output: &mut String) {
    output.push_str(
        &function
            .return_type
            .as_ref()
            .map_or_else(|| "void".into(), |ty| c_type(ty, module)),
    );
    output.push(' ');
    output.push_str(&function_name(function.id, &function.name));
    output.push('(');
    if module.database {
        output.push_str("const cerune_db_site *cerune_db_caller");
        if module.caller_site || !function.parameters.is_empty() {
            output.push_str(", ");
        }
    }
    if module.caller_site {
        output.push_str("const cerune_host_site *cerune_host_caller");
        if !function.parameters.is_empty() {
            output.push_str(", ");
        }
    }
    if function.parameters.is_empty() && !module.database && !module.caller_site {
        output.push_str("void");
    } else {
        for (index, parameter) in function.parameters.iter().enumerate() {
            if index > 0 {
                output.push_str(", ");
            }
            output.push_str(&c_type(&parameter.ty, module));
            output.push_str(" cerune_");
            output.push_str(&parameter.name);
        }
    }
    output.push(')');
}

fn function_name(id: usize, name: &str) -> String {
    format!("cerune_fn_{}_{id}", name.replace('$', "_"))
}

fn emit_temporaries(types: &[Type], module: &Module, output: &mut String) {
    for (id, ty) in types.iter().enumerate() {
        output.push_str(&format!("    {} _cerune_eval_{id};\n", c_type(ty, module)));
    }
}

fn emit_statement(
    statement: &Statement,
    indent: usize,
    module: &Emission<'_>,
    function: Option<&super::ir::Function>,
    output: &mut String,
) {
    let prefix = "    ".repeat(indent);

    match statement {
        Statement::FileWriteBytesNew {
            origin,
            name,
            bytes: text,
            max_bytes,
        }
        | Statement::FileWriteNew {
            origin,
            name,
            text,
            max_bytes,
        } => {
            writeln!(output, "{prefix}{{").unwrap();
            let (helper, payload_type) = if matches!(statement, Statement::FileWriteBytesNew { .. })
            {
                ("cerune_file_write_bytes_new", "cerune_dynamic_array")
            } else {
                ("cerune_file_write_new", "cerune_string")
            };
            for (kind, local, value) in [
                ("cerune_string", "file_name", name),
                (payload_type, "file_data", text),
                ("int64_t", "file_limit", max_bytes),
            ] {
                write!(output, "{prefix}    {kind} {local} = ").unwrap();
                emit_expr(value, module, output);
                output.push_str(";\n");
            }
            write!(
                output,
                "{prefix}    {helper}(file_name, file_data, file_limit"
            )
            .unwrap();
            super::failure::argument(*origin, output);
            writeln!(output, ");\n{prefix}}}").unwrap();
        }
        Statement::ArrayInitialize { array, value } => {
            // 配列、値、初期化の順をCの引数評価順に委ねません。
            writeln!(output, "{prefix}{{").unwrap();
            write!(output, "{prefix}    cerune_dynamic_array array = ").unwrap();
            emit_expr(array, module, output);
            write!(
                output,
                ";\n{prefix}    {} value = ",
                c_type(&value.ty, module)
            )
            .unwrap();
            emit_expr(value, module, output);
            writeln!(output, ";\n{prefix}    assert(array.owner && array.owner->references && array.owner->initialized < array.owner->length);").unwrap();
            writeln!(output, "{prefix}    (({} *)array.owner->data)[array.owner->initialized++] = value;\n{prefix}}}", c_type(&value.ty, module)).unwrap();
        }
        Statement::ArrayOpenSlot { value } => {
            write!(output, "{prefix}cerune_array_open_slot(").unwrap();
            emit_expr(value, module, output);
            output.push_str(");\n");
        }
        Statement::ArrayManage { value, retain } => {
            write!(
                output,
                "{prefix}cerune_array_{}(",
                if *retain {
                    "retain_owner"
                } else {
                    "free_elements"
                }
            )
            .unwrap();
            emit_expr(value, module, output);
            output.push_str(");\n");
        }
        Statement::ArrayIndexCheck {
            origin,
            length,
            index,
        } => {
            writeln!(output, "{prefix}{{").unwrap();
            for (name, value) in [("length", length), ("index", index)] {
                write!(output, "{prefix}    int64_t {name} = ").unwrap();
                emit_expr(value, module, output);
                output.push_str(";\n");
            }
            write!(output, "{prefix}    if (index < 0 || index >= length) cerune_runtime_fail(\"array-index-out-of-bounds\"").unwrap();
            super::failure::argument(*origin, output);
            writeln!(output, ");\n{prefix}}}").unwrap();
        }
        Statement::ArrayRangeCheck {
            origin,
            length,
            start,
            end,
        } => {
            writeln!(output, "{prefix}{{").unwrap();
            for (name, expr) in [("length", length), ("start", start), ("end", end)] {
                write!(output, "{prefix}    int64_t {name} = ").unwrap();
                emit_expr(expr, module, output);
                output.push_str(";\n");
            }
            write!(
                output,
                "{prefix}    cerune_array_check_range(length, start, end"
            )
            .unwrap();
            super::failure::argument(*origin, output);
            writeln!(output, ");\n{prefix}}}").unwrap();
        }
        Statement::StringManage { value, retain } => {
            write!(
                output,
                "{prefix}cerune_string_{}(",
                if *retain { "retain" } else { "release" }
            )
            .unwrap();
            emit_expr(value, module, output);
            output.push_str(");\n");
        }
        Statement::Binding { name, ty, value } => {
            output.push_str(&prefix);
            output.push_str(&c_type(ty, module));
            output.push_str(" cerune_");
            output.push_str(name);
            output.push_str(" = ");

            emit_expr(value, module, output);

            output.push_str(";\n");
        }

        Statement::Assignment { target, value } => {
            if target.projections.is_empty() {
                output.push_str(&prefix);
                output.push_str("cerune_");
                output.push_str(&target.name);
                output.push_str(" = ");
                emit_expr(value, module, output);
                output.push_str(";\n");
            } else {
                output.push_str(&prefix);
                output.push_str("{\n");
                for (index, projection) in target.projections.iter().enumerate() {
                    output.push_str(&prefix);
                    output.push_str("    ");
                    output.push_str(&c_type(&projection.element, module));
                    output.push_str(" *cerune_assignment_target_");
                    output.push_str(&index.to_string());
                    output.push_str(" = ");
                    output.push_str(&match projection.length {
                        Some(length) => array_at_name(&projection.element, length, module),
                        None => dynamic_access_name(&projection.element, "at", module),
                    });
                    output.push('(');
                    if index == 0 {
                        output.push_str("&cerune_");
                        output.push_str(&target.name);
                    } else {
                        output.push_str("cerune_assignment_target_");
                        output.push_str(&(index - 1).to_string());
                    }
                    output.push_str(", ");
                    emit_expr(&projection.index, module, output);
                    super::failure::argument(projection.origin, output);
                    output.push(')');
                    output.push_str(";\n");
                }
                output.push_str(&prefix);
                output.push_str("    ");
                output.push_str(&c_type(&target.ty, module));
                output.push_str(" cerune_assignment_value = ");
                emit_expr(value, module, output);
                output.push_str(";\n");
                output.push_str(&prefix);
                output.push_str("    *cerune_assignment_target_");
                output.push_str(&(target.projections.len() - 1).to_string());
                output.push_str(" = cerune_assignment_value;\n");
                output.push_str(&prefix);
                output.push_str("}\n");
            }
        }

        Statement::Write {
            kind,
            value,
            origin,
        } => {
            emit_output(kind, value, false, *origin, &prefix, module, output);
        }
        Statement::Flush { origin } => {
            let record =
                crate::runtime::output::flush_failure_record(crate::runtime::output::Origin {
                    node_id: origin.node_id,
                    span: origin.span,
                });
            let stop = if module.trace {
                let row = crate::codegen::trace::flush_row(origin.node_id, origin.span);
                format!(
                    "cerune_trace_record({}); cerune_trace_exit()",
                    super::trace::literal(&row)
                )
            } else {
                "_Exit(1)".to_owned()
            };
            writeln!(output, "{prefix}{{\n{prefix}    int cerune_flush_status;\n#ifdef SIGPIPE\n{prefix}    void (*cerune_prior_sigpipe)(int) = signal(SIGPIPE, SIG_IGN);\n{prefix}    cerune_flush_status = cerune_prior_sigpipe == SIG_ERR ? EOF : fflush(stdout);\n{prefix}    if (cerune_flush_status == 0 && signal(SIGPIPE, cerune_prior_sigpipe) == SIG_ERR) cerune_flush_status = EOF;\n#else\n{prefix}    cerune_flush_status = fflush(stdout);\n#endif\n{prefix}    if (cerune_flush_status != 0) {{ fputs(\"cerune: {record}\\n\", stderr); fflush(stderr); {stop}; }}\n{prefix}}}").unwrap();
        }
        Statement::Print {
            format,
            value,
            origin,
        } => {
            let kind = match format {
                PrintFormat::String => "string",
                PrintFormat::Bool => "bool",
                PrintFormat::U64 => "u64",
                PrintFormat::I64 => "i64",
                PrintFormat::F32 => "f32",
                PrintFormat::F64 => "f64",
            };
            emit_output(kind, value, true, *origin, &prefix, module, output);
        }

        Statement::Call {
            origin,
            evaluation,
            function_id,
            function_name,
            arguments,
        } => {
            for (id, value) in evaluation {
                output.push_str(&format!("{prefix}_cerune_eval_{id} = "));
                emit_expr(value, module, output);
                output.push_str(";\n");
            }
            let counted =
                module.call_limit.is_some() && module.functions[*function_id].source_function;
            if counted {
                output.push_str(&prefix);
                super::call::enter(*function_id, Some(*origin), output);
                output.push_str(";\n");
            }
            output.push_str(&prefix);
            if module.trace && counted {
                writeln!(
                    output,
                    "{};",
                    super::trace::function_event(
                        "call",
                        &module.functions[*function_id],
                        Some(*origin)
                    )
                )
                .unwrap();
                output.push_str(&prefix);
            }
            emit_call(
                *function_id,
                function_name,
                arguments,
                *origin,
                module,
                output,
            );
            output.push_str(";\n");
            if counted {
                writeln!(output, "{prefix}cerune_call_leave();").unwrap();
            }
        }

        Statement::Return { origin, value } => {
            if module.trace
                && let Some(f) = function.filter(|f| f.source_function)
            {
                let event = super::trace::function_event("return", f, Some(*origin));
                if let Some(value) = value {
                    write!(
                        output,
                        "{prefix}{{ {} cerune_trace_result = ",
                        c_type(&value.ty, module)
                    )
                    .unwrap();
                    emit_expr(value, module, output);
                    writeln!(output, "; {event}; return cerune_trace_result; }}").unwrap();
                } else {
                    writeln!(output, "{prefix}{event};\n{prefix}return;").unwrap();
                }
                return;
            }
            output.push_str(&prefix);
            output.push_str("return");
            if let Some(value) = value {
                output.push(' ');
                emit_expr(value, module, output);
            }
            output.push_str(";\n");
        }

        Statement::If {
            if_condition,
            condition,
            then_body,
            else_body,
        } => {
            output.push_str(&prefix);
            output.push_str("if ");
            if module.trace
                && function.is_none_or(|f| f.trace_conditions)
                && let Some(site) = if_condition
            {
                output.push_str("(cerune_trace_branch(");
                emit_expr(condition, module, output);
                write!(
                    output,
                    ", {}, {}))",
                    super::trace::branch(*site, true),
                    super::trace::branch(*site, false)
                )
                .unwrap();
            } else {
                emit_condition(condition, module, output);
            }
            output.push_str(" {\n");

            for statement in then_body {
                emit_statement(statement, indent + 1, module, function, output);
            }

            output.push_str(&prefix);
            output.push('}');

            if else_body.is_empty() {
                output.push('\n');
            } else {
                output.push_str(" else {\n");
                for statement in else_body {
                    emit_statement(statement, indent + 1, module, function, output);
                }
                output.push_str(&prefix);
                output.push_str("}\n");
            }
        }

        Statement::While { condition, body } => {
            output.push_str(&prefix);
            output.push_str("while ");
            emit_condition(condition, module, output);
            output.push_str(" {\n");

            for statement in body {
                emit_statement(statement, indent + 1, module, function, output);
            }

            output.push_str(&prefix);
            output.push_str("}\n");
        }

        Statement::For {
            initializer,
            condition,
            update,
            body,
        } => {
            // ループを抜けた直後の所有解放から初期化束縛を参照できるようにします。
            // 名前はBindingIdで一意なので、Ceruneの可視範囲は広がりません。
            let lifted = (module.string_heap_limit.is_some() || module.array_heap_limit.is_some())
                && matches!(initializer.as_ref(), Statement::Binding { .. });
            if lifted {
                emit_statement(initializer, indent, module, function, output);
            }
            output.push_str(&prefix);
            output.push_str("for (");
            if !lifted {
                emit_for_clause(initializer, module, output);
            }
            output.push_str("; ");
            emit_expr(condition, module, output);
            output.push_str("; ");
            emit_for_clause(update, module, output);
            output.push_str(") {\n");

            for statement in body {
                emit_statement(statement, indent + 1, module, function, output);
            }

            output.push_str(&prefix);
            output.push_str("}\n");
        }

        Statement::Break => {
            output.push_str(&prefix);
            output.push_str("break;\n");
        }

        Statement::Continue => {
            output.push_str(&prefix);
            output.push_str("continue;\n");
        }
    }
}

fn emit_for_clause(statement: &Statement, module: &Emission<'_>, output: &mut String) {
    match statement {
        Statement::Binding { name, ty, value } => {
            output.push_str(&c_type(ty, module));
            output.push_str(" cerune_");
            output.push_str(name);
            output.push_str(" = ");
            emit_expr(value, module, output);
        }
        Statement::Assignment { target, value } => {
            debug_assert!(target.projections.is_empty());
            output.push_str("cerune_");
            output.push_str(&target.name);
            output.push_str(" = ");
            emit_expr(value, module, output);
        }
        _ => unreachable!("for clauses are validated by the parser"),
    }
}

pub(super) fn c_type(ty: &Type, module: &Module) -> String {
    match ty {
        Type::DynamicArray { .. } => "cerune_dynamic_array".into(),
        Type::Bool => "bool".into(),
        Type::String => "cerune_string".into(),
        Type::U64 => "uint64_t".into(),
        Type::I64 => "int64_t".into(),
        Type::Float => "float".into(),
        Type::Double => "double".into(),
        Type::Named(id) => {
            let definition = module
                .type_definitions
                .iter()
                .find(|definition| definition.id == *id)
                .expect("named C type must have a definition");
            format!("cerune_type_{}_{}", definition.name, id)
        }
        Type::Array { element, length } => array_type_name(element, *length, module),
    }
}

fn emit_output(
    kind: &str,
    expr: &Expr,
    newline: bool,
    origin: super::ir::Origin,
    prefix: &str,
    module: &Emission<'_>,
    output: &mut String,
) {
    write!(output, "{prefix}cerune_output_{kind}(").unwrap();
    emit_expr(expr, module, output);
    write!(output, ", {}", u8::from(newline)).unwrap();
    super::failure::argument(origin, output);
    output.push_str(");\n");
}

fn emit_host_site(origin: super::ir::Origin, out: &mut String) {
    write!(
        out,
        "&(const cerune_host_site){{{{{}ULL,{}ULL,{}ULL,{}ULL}}, ",
        origin.node_id.0,
        origin.span.source_id().index(),
        origin.span.start(),
        origin.span.end()
    )
    .unwrap();
    super::failure::literal(origin, out);
    out.push('}');
}

fn emit_expr(expr: &Expr, module: &Emission<'_>, output: &mut String) {
    match &expr.kind {
        ExprKind::ArrayReserve {
            array,
            total,
            element_width,
        } => {
            let Type::DynamicArray { element } = &expr.ty else {
                unreachable!()
            };
            output.push_str("cerune_array_reserve(");
            emit_expr(array, module, output);
            output.push_str(", ");
            emit_expr(total, module, output);
            write!(
                output,
                ", UINT64_C({element_width}), sizeof({})",
                c_type(element, module)
            )
            .unwrap();
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::ArrayAllocate {
            length,
            element_width,
        } => {
            let Type::DynamicArray { element } = &expr.ty else {
                unreachable!()
            };
            output.push_str("cerune_array_allocate_elements(");
            emit_expr(length, module, output);
            write!(
                output,
                ", UINT64_C({element_width}), sizeof({})",
                c_type(element, module)
            )
            .unwrap();
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::ArrayCapacity { value } => {
            output.push_str("cerune_array_capacity(");
            emit_expr(value, module, output);
            output.push(')');
        }
        ExprKind::ArrayReleaseOwner { value } => {
            output.push_str("cerune_array_release_owner_last(");
            emit_expr(value, module, output);
            output.push(')');
        }
        ExprKind::ArrayLength { value, length } => {
            if let Some(length) = length {
                // sizeofでは評価が消えるため、カンマ式で引数の評価を残します。
                output.push_str("((void)(");
                emit_expr(value, module, output);
                write!(output, "), INT64_C({length}))").unwrap();
            } else {
                output.push_str("cerune_array_length(");
                emit_expr(value, module, output);
                output.push(')');
            }
        }
        ExprKind::MonotonicNs => {
            output.push_str(
                "cerune_clock_v1_read(cerune_host_caller ? cerune_host_caller->coords : NULL, (",
            );
            emit_host_site(expr.origin, output);
            output.push_str(")->coords)");
        }
        ExprKind::ArgumentCount => {
            output.push_str("cerune_arguments_count(");
            super::failure::literal(expr.origin, output);
            output.push(')');
        }
        ExprKind::ArgumentGet { index } => {
            output.push_str("cerune_arguments_get(");
            emit_expr(index, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::FileReadBytes { name, max_bytes }
        | ExprKind::FileReadText { name, max_bytes } => {
            output.push_str(if matches!(expr.kind, ExprKind::FileReadBytes { .. }) {
                "cerune_file_read_bytes("
            } else {
                "cerune_file_read_text("
            });
            emit_expr(name, module, output);
            output.push_str(", ");
            emit_expr(max_bytes, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::DatabaseRun { request } => {
            let (Type::Named(a), Type::Named(b)) = (&request.ty, &expr.ty) else {
                unreachable!()
            };
            write!(output, "cerune_db_run_{a}_{b}(").unwrap();
            emit_expr(request, module, output);
            output.push_str(", cerune_db_caller ? cerune_db_caller : ");
            super::database::site(expr.origin, output);
            output.push(')');
        }
        ExprKind::Tcp {
            operation,
            arguments,
        } => {
            use crate::runtime::net::Operation;
            let Type::Named(id) = expr.ty else {
                unreachable!()
            };
            write!(
                output,
                "cerune_tcp_run_{id}(CERUNE_TCP_{}, ",
                operation.name().to_ascii_uppercase()
            )
            .unwrap();
            emit_expr(&arguments[0], module, output);
            output.push_str(", ");
            match operation {
                Operation::Send => {
                    output.push_str("0, ");
                    emit_expr(&arguments[1], module, output);
                }
                Operation::Receive
                | Operation::ReceiveExact
                | Operation::HttpsGet
                | Operation::Transfer
                | Operation::Close => {
                    emit_expr(&arguments[1], module, output);
                    output.push_str(", (cerune_dynamic_array){0}");
                }
                _ => output.push_str("0, (cerune_dynamic_array){0}"),
            }
            output.push_str(", cerune_host_caller ? cerune_host_caller : ");
            emit_host_site(expr.origin, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::ProcessRun { request } => {
            let (Type::Named(a), Type::Named(b)) = (&request.ty, &expr.ty) else {
                unreachable!()
            };
            write!(output, "cerune_process_run_{a}_{b}(").unwrap();
            emit_expr(request, module, output);
            write!(
                output,
                ", UINT64_C({}), UINT64_C({}), UINT64_C({}), UINT64_C({})",
                expr.origin.node_id.0,
                expr.origin.span.source_id().index(),
                expr.origin.span.start(),
                expr.origin.span.end()
            )
            .unwrap();
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::ReadLine { max_bytes } => {
            output.push_str("cerune_input_read_line(");
            emit_expr(max_bytes, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::StringConcat { left, right } => {
            output.push_str("cerune_string_concat(");
            emit_expr(left, module, output);
            output.push_str(", ");
            emit_expr(right, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
            output.push_str("cerune_string_from_utf8_bytes(");
            emit_expr(bytes, module, output);
            output.push_str(", ");
            emit_expr(start, module, output);
            output.push_str(", ");
            emit_expr(end, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::StringByteAt { value, index } => {
            output.push_str("cerune_string_byte_at(");
            emit_expr(value, module, output);
            output.push_str(", ");
            emit_expr(index, module, output);
            output.push(')');
        }
        ExprKind::StringByteLength { value } => {
            output.push_str("((int64_t)(");
            emit_expr(value, module, output);
            output.push_str(").length)");
        }
        ExprKind::String(value) => super::string::literal(value, output),
        ExprKind::Temporary(id) => output.push_str(&format!("_cerune_eval_{id}")),
        ExprKind::Sequence { bindings, value } => {
            output.push('(');
            for (id, value) in bindings {
                output.push_str(&format!("_cerune_eval_{id} = "));
                emit_expr(value, module, output);
                output.push_str(", ");
            }
            emit_expr(value, module, output);
            output.push(')');
        }
        ExprKind::ConvertNumeric { value, conversion } => {
            output.push_str(&conversion.helper());
            output.push('(');
            emit_expr(value, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::IntegerBinary {
            scratch,
            op,
            ty,
            left,
            right,
        } => {
            output.push_str(&format!("(_cerune_bit_left_{scratch} = "));
            emit_expr(left, module, output);
            output.push_str(&format!(", _cerune_bit_right_{scratch} = "));
            emit_expr(right, module, output);
            output.push_str(&format!(
                ", {}(_cerune_bit_left_{scratch}, _cerune_bit_right_{scratch}",
                op.helper(*ty)
            ));
            super::failure::argument(expr.origin, output);
            output.push_str("))");
        }
        ExprKind::CheckIntegerRange { value, ty, code } => {
            output.push_str(&format!("cerune_check_{}(", ty.name()));
            emit_expr(value, module, output);
            write!(output, ", \"{}\"", code.name()).unwrap();
            super::failure::argument(expr.origin, output);
            output.push(')');
        }
        ExprKind::Boolean(value) => {
            output.push_str(if *value { "true" } else { "false" });
        }

        ExprKind::Integer(value) => {
            if expr.ty == Type::U64 {
                write!(output, "UINT64_C({})", *value as u64).unwrap();
            } else if *value == i64::MIN as i128 {
                output.push_str("INT64_MIN");
            } else {
                output.push_str(&value.to_string());
            }
        }

        ExprKind::Float { text, suffix_f32 } => {
            if let Some(special) = match text.as_str() {
                "nan" => Some("NAN"),
                "inf" => Some("INFINITY"),
                "-inf" => Some("(-INFINITY)"),
                _ => None,
            } {
                output.push_str(special);
                return;
            }
            output.push_str(text);

            if *suffix_f32 {
                output.push('f');
            }
        }

        ExprKind::BorrowFixed { name, length } => {
            write!(output, "(cerune_dynamic_array){{ &(cerune_array_owner){{ .data = cerune_{name}.items, .references = 1, .initialized = {length}, .length = {length} }}, {length} }}").unwrap();
        }
        ExprKind::Variable(name) => {
            output.push_str("cerune_");
            output.push_str(name);
        }

        ExprKind::Construct {
            type_id,
            base,
            fields,
            copy_temp,
        } => {
            if let Some(base) = base {
                let temp = copy_temp.expect("update has a C sequencing temporary");
                write!(output, "(_cerune_eval_{temp} = ").unwrap();
                emit_expr(base, module, output);
                for field in fields {
                    write!(output, ", _cerune_eval_{temp}.{} = ", field.name).unwrap();
                    emit_expr(&field.value, module, output);
                }
                write!(output, ", _cerune_eval_{temp})").unwrap();
                return;
            }
            output.push('(');
            output.push_str(&c_type(&Type::Named(*type_id), module));
            output.push_str("){ ");
            for (index, field) in fields.iter().enumerate() {
                if index > 0 {
                    output.push_str(", ");
                }
                output.push('.');
                output.push_str(&field.name);
                output.push_str(" = ");
                emit_expr(&field.value, module, output);
            }
            output.push_str(" }");
        }

        ExprKind::FieldAccess { field_name, base } => {
            output.push('(');
            emit_expr(base, module, output);
            output.push_str(").");
            output.push_str(field_name);
        }

        ExprKind::Array(values) => {
            output.push('(');
            output.push_str(&c_type(&expr.ty, module));
            output.push_str("){ .items = { ");
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push_str(", ");
                }
                emit_expr(value, module, output);
            }
            output.push_str(" } }");
        }

        ExprKind::Index { base, index } => {
            output.push_str(&match &base.ty {
                Type::Array { element, length } => array_get_name(element, *length, module),
                Type::DynamicArray { element } => dynamic_access_name(element, "get", module),
                _ => unreachable!("indexed expression must have an array base"),
            });
            output.push('(');
            emit_expr(base, module, output);
            output.push_str(", ");
            emit_expr(index, module, output);
            super::failure::argument(expr.origin, output);
            output.push(')');
        }

        ExprKind::Call {
            result_temp,
            function_id,
            function_name,
            arguments,
        } => {
            if let Some(id) = result_temp {
                output.push('(');
                super::call::enter(*function_id, Some(expr.origin), output);
                if module.trace {
                    write!(
                        output,
                        ", {}",
                        super::trace::function_event(
                            "call",
                            &module.functions[*function_id],
                            Some(expr.origin)
                        )
                    )
                    .unwrap();
                }
                write!(output, ", _cerune_eval_{id} = ").unwrap();
                emit_call(
                    *function_id,
                    function_name,
                    arguments,
                    expr.origin,
                    module,
                    output,
                );
                write!(output, ", cerune_call_leave(), _cerune_eval_{id})").unwrap();
            } else {
                emit_call(
                    *function_id,
                    function_name,
                    arguments,
                    expr.origin,
                    module,
                    output,
                );
            }
        }

        ExprKind::Unary { op, value } => {
            if *op == UnaryOp::CheckedI64Negate {
                output.push_str("cerune_i64_neg(");
                emit_expr(value, module, output);
                super::failure::argument(expr.origin, output);
                output.push(')');
            } else {
                output.push('(');
                output.push_str(match op {
                    UnaryOp::CheckedI64Negate => unreachable!(),
                    UnaryOp::Negate => "-",
                    UnaryOp::Not => "!",
                });
                emit_expr(value, module, output);
                output.push(')');
            }
        }

        ExprKind::Logical { op, left, right } => {
            output.push('(');
            emit_expr(left, module, output);
            output.push_str(match op {
                super::ir::LogicalOp::And => " && ",
                super::ir::LogicalOp::Or => " || ",
            });
            emit_expr(right, module, output);
            output.push(')');
        }
        ExprKind::Binary { op, left, right } => {
            if left.ty == Type::String {
                output.push('(');
                if *op == BinaryOp::NotEqual {
                    output.push('!');
                } else {
                    assert_eq!(
                        *op,
                        BinaryOp::Equal,
                        "string ordering is rejected by semantics"
                    );
                }
                output.push_str("cerune_string_equal(");
                emit_expr(left, module, output);
                output.push_str(", ");
                emit_expr(right, module, output);
                output.push_str("))");
                return;
            }
            let helper = match op {
                BinaryOp::CheckedI64Add => Some("cerune_i64_add"),
                BinaryOp::CheckedI64Subtract => Some("cerune_i64_sub"),
                BinaryOp::CheckedI64Multiply => Some("cerune_i64_mul"),
                BinaryOp::CheckedI64Divide => Some("cerune_i64_div"),
                BinaryOp::Add
                | BinaryOp::Subtract
                | BinaryOp::Multiply
                | BinaryOp::Divide
                | BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual => None,
            };
            if let Some(helper) = helper {
                output.push_str(helper);
                output.push('(');
                emit_expr(left, module, output);
                output.push_str(", ");
                emit_expr(right, module, output);
                super::failure::argument(expr.origin, output);
                output.push(')');
                return;
            }

            output.push('(');

            emit_expr(left, module, output);

            output.push(' ');

            output.push_str(match op {
                BinaryOp::CheckedI64Add
                | BinaryOp::CheckedI64Subtract
                | BinaryOp::CheckedI64Multiply
                | BinaryOp::CheckedI64Divide => unreachable!(),
                BinaryOp::Add => "+",
                BinaryOp::Subtract => "-",
                BinaryOp::Multiply => "*",
                BinaryOp::Divide => "/",
                BinaryOp::Equal => "==",
                BinaryOp::NotEqual => "!=",
                BinaryOp::Less => "<",
                BinaryOp::LessEqual => "<=",
                BinaryOp::Greater => ">",
                BinaryOp::GreaterEqual => ">=",
            });

            output.push(' ');

            emit_expr(right, module, output);

            output.push(')');
        }
    }
}

#[derive(Clone, Default)]
struct RuntimeSupport {
    databases: Vec<(usize, usize)>,
    tcp: Vec<usize>,
    tcp_lease: bool,
    clock: bool,
    processes: Vec<(usize, usize)>,
    files: bool,
    binary_files: bool,
    array_range_check: bool,
    arguments: bool,
    input: bool,
    string_byte_at: bool,
    string_from_utf8: bool,
    strings: bool,
    nonfinite: bool,
    conversions: std::collections::BTreeSet<crate::codegen::NumericConversion>,
    scratch: std::collections::BTreeSet<usize>,
    integer_binary:
        std::collections::BTreeSet<(crate::codegen::IntegerBinaryOp, crate::types::IntegerType)>,
    range_checks: std::collections::BTreeSet<crate::types::IntegerType>,
    add: bool,
    subtract: bool,
    multiply: bool,
    divide: bool,
    negate: bool,
}

impl RuntimeSupport {
    fn any_numeric(&self) -> bool {
        !self.conversions.is_empty()
            || !self.integer_binary.is_empty()
            || !self.range_checks.is_empty()
            || self.add
            || self.subtract
            || self.multiply
            || self.divide
            || self.negate
    }

    fn include_expr(&mut self, expr: &Expr) {
        self.strings |= expr.ty == Type::String;
        self.nonfinite |= matches!(&expr.kind, ExprKind::Float { text, .. } if matches!(text.as_str(), "nan" | "inf" | "-inf"));
        match &expr.kind {
            ExprKind::StringByteAt { value, index } => {
                self.string_byte_at = true;
                self.include_expr(value);
                self.include_expr(index);
            }
            ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
                self.string_from_utf8 = true;
                self.include_expr(bytes);
                self.include_expr(start);
                self.include_expr(end);
            }
            ExprKind::DatabaseRun { request } => {
                let (Type::Named(a), Type::Named(b)) = (&request.ty, &expr.ty) else {
                    unreachable!()
                };
                if !self.databases.contains(&(*a, *b)) {
                    self.databases.push((*a, *b));
                }
                self.include_expr(request);
            }
            ExprKind::Tcp {
                arguments,
                operation,
                ..
            } => {
                self.tcp_lease |= operation.uses_lease();
                let Type::Named(id) = expr.ty else {
                    unreachable!()
                };
                if !self.tcp.contains(&id) {
                    self.tcp.push(id);
                }
                for arg in arguments {
                    self.include_expr(arg);
                }
            }
            ExprKind::ProcessRun { request } => {
                let (Type::Named(a), Type::Named(b)) = (&request.ty, &expr.ty) else {
                    unreachable!()
                };
                if !self.processes.contains(&(*a, *b)) {
                    self.processes.push((*a, *b));
                }
                self.include_expr(request);
            }
            ExprKind::MonotonicNs => self.clock = true,
            ExprKind::ArgumentCount => self.arguments = true,
            ExprKind::ArgumentGet { index } => {
                self.arguments = true;
                self.include_expr(index);
            }
            ExprKind::FileReadBytes { name, max_bytes }
            | ExprKind::FileReadText { name, max_bytes } => {
                self.binary_files |= matches!(expr.kind, ExprKind::FileReadBytes { .. });
                self.files = true;
                self.include_expr(name);
                self.include_expr(max_bytes);
            }
            ExprKind::ReadLine { max_bytes } => {
                self.input = true;
                self.include_expr(max_bytes);
            }
            ExprKind::ArrayReserve { array, total, .. } => {
                self.include_expr(array);
                self.include_expr(total);
            }
            ExprKind::ArrayAllocate { length: value, .. }
            | ExprKind::ArrayReleaseOwner { value }
            | ExprKind::ArrayCapacity { value }
            | ExprKind::ArrayLength { value, .. }
            | ExprKind::StringByteLength { value } => self.include_expr(value),
            ExprKind::Sequence { bindings, value } => {
                for (_, value) in bindings {
                    self.include_expr(value);
                }
                self.include_expr(value);
            }
            ExprKind::ConvertNumeric { value, conversion } => {
                self.conversions.insert(*conversion);
                self.include_expr(value);
            }
            ExprKind::IntegerBinary {
                scratch,
                op,
                ty,
                left,
                right,
            } => {
                self.scratch.insert(*scratch);
                self.integer_binary.insert((*op, *ty));
                self.include_expr(left);
                self.include_expr(right);
            }
            ExprKind::CheckIntegerRange { value, ty, .. } => {
                self.include_expr(value);
                if *ty != crate::types::IntegerType::I64 {
                    self.range_checks.insert(*ty);
                }
            }
            ExprKind::Unary { op, value } => {
                self.include_expr(value);
                if *op == UnaryOp::CheckedI64Negate {
                    self.negate = true;
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.include_expr(left);
                self.include_expr(right);
                match op {
                    BinaryOp::CheckedI64Add => self.add = true,
                    BinaryOp::CheckedI64Subtract => self.subtract = true,
                    BinaryOp::CheckedI64Multiply => self.multiply = true,
                    BinaryOp::CheckedI64Divide => self.divide = true,
                    BinaryOp::Add
                    | BinaryOp::Subtract
                    | BinaryOp::Multiply
                    | BinaryOp::Divide
                    | BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual => {}
                }
            }
            ExprKind::Construct { base, fields, .. } => {
                if let Some(base) = base {
                    self.include_expr(base);
                }
                for field in fields {
                    self.include_expr(&field.value);
                }
            }
            ExprKind::FieldAccess { base, .. } => self.include_expr(base),
            ExprKind::Array(values) => {
                for value in values {
                    self.include_expr(value);
                }
            }
            ExprKind::StringConcat {
                left: base,
                right: index,
            }
            | ExprKind::Logical {
                left: base,
                right: index,
                ..
            }
            | ExprKind::Index { base, index } => {
                self.include_expr(base);
                self.include_expr(index);
            }
            ExprKind::Call { arguments, .. } => {
                for argument in arguments {
                    self.include_expr(argument);
                }
            }
            ExprKind::Boolean(_)
            | ExprKind::String(_)
            | ExprKind::Temporary(_)
            | ExprKind::Integer(_)
            | ExprKind::Float { .. }
            | ExprKind::BorrowFixed { .. }
            | ExprKind::Variable(_) => {}
        }
    }

    fn include_statement(&mut self, statement: &Statement) {
        match statement {
            Statement::FileWriteBytesNew {
                name,
                bytes: text,
                max_bytes,
                ..
            }
            | Statement::FileWriteNew {
                name,
                text,
                max_bytes,
                ..
            } => {
                self.binary_files |= matches!(statement, Statement::FileWriteBytesNew { .. });
                self.files = true;
                for value in [name, text, max_bytes] {
                    self.include_expr(value);
                }
            }
            Statement::Flush { .. } => {}
            Statement::ArrayInitialize { array, value } => {
                self.include_expr(array);
                self.include_expr(value);
            }
            Statement::ArrayIndexCheck { length, index, .. } => {
                self.include_expr(length);
                self.include_expr(index);
            }
            Statement::ArrayRangeCheck {
                length, start, end, ..
            } => {
                self.array_range_check = true;
                for value in [length, start, end] {
                    self.include_expr(value);
                }
            }
            Statement::ArrayOpenSlot { value }
            | Statement::ArrayManage { value, .. }
            | Statement::Binding { value, .. }
            | Statement::StringManage { value, .. }
            | Statement::Write { value, .. }
            | Statement::Print { value, .. } => self.include_expr(value),
            Statement::Assignment { target, value } => {
                self.include_expr(value);
                for projection in &target.projections {
                    self.include_expr(&projection.index);
                }
            }
            Statement::Call {
                evaluation,
                arguments,
                ..
            } => {
                for (_, value) in evaluation {
                    self.include_expr(value);
                }
                for argument in arguments {
                    self.include_expr(argument);
                }
            }
            Statement::Return { value, .. } => {
                if let Some(value) = value {
                    self.include_expr(value);
                }
            }
            Statement::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                self.include_expr(condition);
                for statement in then_body.iter().chain(else_body) {
                    self.include_statement(statement);
                }
            }
            Statement::While { condition, body } => {
                self.include_expr(condition);
                for statement in body {
                    self.include_statement(statement);
                }
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
            } => {
                self.include_statement(initializer);
                self.include_expr(condition);
                self.include_statement(update);
                for statement in body {
                    self.include_statement(statement);
                }
            }
            Statement::Break | Statement::Continue => {}
        }
    }
}

// 一時変数は関数内に置き、短絡評価やループ内で式が実行される位置は変えません。
fn emit_integer_scratch(statements: &[Statement], output: &mut String) {
    let mut operations = RuntimeSupport::default();
    for statement in statements {
        operations.include_statement(statement);
    }
    for scratch in operations.scratch {
        output.push_str(&format!(
            "    int64_t _cerune_bit_left_{scratch}, _cerune_bit_right_{scratch};\n"
        ));
    }
}

fn required_support(module: &Module) -> RuntimeSupport {
    let mut operations = RuntimeSupport::default();
    for statement in &module.statements {
        operations.include_statement(statement);
    }
    for function in &module.functions {
        for statement in &function.body {
            operations.include_statement(statement);
        }
    }
    operations
}

fn emit_i64_operation_support(operations: &RuntimeSupport, output: &mut String) {
    for &conversion in &operations.conversions {
        super::conversion::emit_support(conversion, output);
    }
    for &(op, ty) in &operations.integer_binary {
        super::integer::emit_support(op, ty, output);
    }
    for ty in &operations.range_checks {
        output.push_str(&format!("static int64_t cerune_check_{}(int64_t value, const char *code, const char *origin) {{\n    if (value < {}LL || value > {}LL) cerune_runtime_fail(code, origin);\n    return value;\n}}\n\n", ty.name(), ty.minimum(), ty.maximum()));
    }

    if !operations.any_numeric() {
        return;
    }

    if operations.add {
        output.push_str(
            "static int64_t cerune_i64_add(int64_t left, int64_t right, const char *origin) {\n",
        );
        output.push_str("    if ((right > 0 && left > INT64_MAX - right) ||\n");
        output.push_str("        (right < 0 && left < INT64_MIN - right)) {\n");
        output.push_str("        cerune_runtime_fail(\"integer-overflow\", origin);\n    }\n");
        output.push_str("    return left + right;\n}\n\n");
    }

    if operations.subtract {
        output.push_str(
            "static int64_t cerune_i64_sub(int64_t left, int64_t right, const char *origin) {\n",
        );
        output.push_str("    if ((right < 0 && left > INT64_MAX + right) ||\n");
        output.push_str("        (right > 0 && left < INT64_MIN + right)) {\n");
        output.push_str("        cerune_runtime_fail(\"integer-overflow\", origin);\n    }\n");
        output.push_str("    return left - right;\n}\n\n");
    }

    if operations.multiply {
        output.push_str(
            "static int64_t cerune_i64_mul(int64_t left, int64_t right, const char *origin) {\n",
        );
        output.push_str("    if ((left > 0 && right > 0 && left > INT64_MAX / right) ||\n");
        output.push_str("        (left > 0 && right < 0 && right < INT64_MIN / left) ||\n");
        output.push_str("        (left < 0 && right > 0 && left < INT64_MIN / right) ||\n");
        output.push_str("        (left < 0 && right < 0 && left < INT64_MAX / right)) {\n");
        output.push_str("        cerune_runtime_fail(\"integer-overflow\", origin);\n    }\n");
        output.push_str("    return left * right;\n}\n\n");
    }

    if operations.divide {
        output.push_str(
            "static int64_t cerune_i64_div(int64_t left, int64_t right, const char *origin) {\n",
        );
        output.push_str("    if (right == 0) {\n");
        output.push_str("        cerune_runtime_fail(\"division-by-zero\", origin);\n    }\n");
        output.push_str("    if (left == INT64_MIN && right == -1) {\n");
        output.push_str("        cerune_runtime_fail(\"division-overflow\", origin);\n    }\n");
        output.push_str("    return left / right;\n}\n\n");
    }

    if operations.negate {
        output.push_str("static int64_t cerune_i64_neg(int64_t value, const char *origin) {\n");
        output.push_str("    if (value == INT64_MIN) {\n");
        output.push_str("        cerune_runtime_fail(\"integer-overflow\", origin);\n    }\n");
        output.push_str("    return -value;\n}\n\n");
    }
}

fn emit_call(
    function_id: usize,
    name: &str,
    arguments: &[Expr],
    origin: super::ir::Origin,
    module: &Emission<'_>,
    output: &mut String,
) {
    output.push_str(&function_name(function_id, name));
    output.push('(');
    if module.database {
        if module.functions[function_id].source_function {
            super::database::site(origin, output);
        } else {
            output.push_str("cerune_db_caller");
        }
        if module.caller_site || !arguments.is_empty() {
            output.push_str(", ");
        }
    }
    if module.caller_site {
        if module.functions[function_id].source_function {
            emit_host_site(origin, output);
        } else {
            output.push_str("cerune_host_caller");
        }
        if !arguments.is_empty() {
            output.push_str(", ");
        }
    }
    for (index, argument) in arguments.iter().enumerate() {
        if index > 0 {
            output.push_str(", ");
        }
        emit_expr(argument, module, output);
    }
    output.push(')');
}

fn emit_condition(expr: &Expr, module: &Emission<'_>, output: &mut String) {
    if matches!(&expr.kind, ExprKind::Unary { .. } | ExprKind::Binary { .. }) {
        emit_expr(expr, module, output);
    } else {
        output.push('(');
        emit_expr(expr, module, output);
        output.push(')');
    }
}

fn module_uses_bool(module: &Module) -> bool {
    module.temporaries.iter().any(type_uses_bool)
        || module
            .type_definitions
            .iter()
            .flat_map(|definition| &definition.fields)
            .any(|field| type_uses_bool(&field.ty))
        || module.array_types.iter().any(type_uses_bool)
        || module.statements.iter().any(statement_uses_bool)
        || module.functions.iter().any(|function| {
            function.temporaries.iter().any(type_uses_bool)
                || function.return_type.as_ref().is_some_and(type_uses_bool)
                || function
                    .parameters
                    .iter()
                    .any(|parameter| type_uses_bool(&parameter.ty))
                || function.body.iter().any(statement_uses_bool)
        })
}

fn type_uses_bool(ty: &Type) -> bool {
    match ty {
        Type::Bool => true,
        Type::Array { element, .. } | Type::DynamicArray { element } => type_uses_bool(element),
        Type::String | Type::U64 | Type::I64 | Type::Float | Type::Double | Type::Named(_) => false,
    }
}

fn type_uses_named(ty: &Type) -> bool {
    match ty {
        Type::DynamicArray { .. } => false,
        Type::Named(_) => true,
        Type::Array { element, .. } => type_uses_named(element),
        Type::Bool | Type::String | Type::U64 | Type::I64 | Type::Float | Type::Double => false,
    }
}

fn emit_array_support_recursive(
    ty: &Type,
    module: &Module,
    emitted: &mut Vec<Type>,
    output: &mut String,
) {
    let Type::Array { element, .. } = ty else {
        return;
    };

    emit_array_support_recursive(element, module, emitted, output);
    if !emitted.contains(ty) {
        emit_array_support(ty, module, output);
        emitted.push(ty.clone());
    }
}

fn emit_array_support(ty: &Type, module: &Module, output: &mut String) {
    let Type::Array { element, length } = ty else {
        unreachable!("array support requires an array type")
    };
    let name = array_type_name(element, *length, module);
    output.push_str("typedef struct ");
    output.push_str(&name);
    output.push_str(" {\n    ");
    output.push_str(&c_type(element, module));
    output.push_str(" items[");
    output.push_str(&length.to_string());
    output.push_str("];\n} ");
    output.push_str(&name);
    output.push_str(";\n\n");

    output.push_str("static ");
    output.push_str(&c_type(element, module));
    output.push(' ');
    output.push_str(&array_get_name(element, *length, module));
    output.push('(');
    output.push_str(&name);
    output.push_str(" value, int64_t index, const char *origin) {\n");
    output.push_str("    if (index < 0 || index >= ");
    output.push_str(&length.to_string());
    output.push_str(") {\n");
    output.push_str("        cerune_runtime_fail(\"array-index-out-of-bounds\", origin);\n    }\n");
    output.push_str("    return value.items[index];\n}\n\n");

    if module.array_assignment_types.contains(ty) {
        output.push_str("static ");
        output.push_str(&c_type(element, module));
        output.push_str(" *");
        output.push_str(&array_at_name(element, *length, module));
        output.push('(');
        output.push_str(&name);
        output.push_str(" *value, int64_t index, const char *origin) {\n");
        output.push_str("    if (index < 0 || index >= ");
        output.push_str(&length.to_string());
        output.push_str(") {\n");
        output.push_str(
            "        cerune_runtime_fail(\"array-index-out-of-bounds\", origin);\n    }\n",
        );
        output.push_str("    return &value->items[index];\n}\n\n");
    }
}

fn array_type_name(element: &Type, length: usize, module: &Module) -> String {
    format!(
        "cerune_array_{}_{}",
        array_element_name(element, module),
        length
    )
}

fn array_get_name(element: &Type, length: usize, module: &Module) -> String {
    format!(
        "cerune_array_get_{}_{}",
        array_element_name(element, module),
        length
    )
}

fn array_at_name(element: &Type, length: usize, module: &Module) -> String {
    format!(
        "cerune_array_at_{}_{}",
        array_element_name(element, module),
        length
    )
}

fn array_element_name(element: &Type, module: &Module) -> String {
    match element {
        Type::DynamicArray { element } => {
            format!("dynamic_{}", array_element_name(element, module))
        }
        Type::Bool => "bool".into(),
        Type::String => "string".into(),
        Type::U64 => "u64".into(),
        Type::I64 => "i64".into(),
        Type::Float => "f32".into(),
        Type::Double => "f64".into(),
        Type::Named(id) => {
            let definition = module
                .type_definitions
                .iter()
                .find(|definition| definition.id == *id)
                .expect("C IR should contain the referenced product type");
            format!("type_{}_{}", definition.name, id)
        }
        Type::Array { element, length } => {
            format!("array_{}_{}", array_element_name(element, module), length)
        }
    }
}

fn statement_uses_bool(statement: &Statement) -> bool {
    match statement {
        Statement::FileWriteBytesNew { .. }
        | Statement::FileWriteNew { .. }
        | Statement::Flush { .. } => false,
        Statement::ArrayInitialize { array, value } => {
            array.ty == Type::Bool || value.ty == Type::Bool
        }
        Statement::ArrayIndexCheck { .. } | Statement::ArrayRangeCheck { .. } => false,
        Statement::ArrayOpenSlot { value } | Statement::ArrayManage { value, .. } => {
            value.ty == Type::Bool
        }
        Statement::Binding { ty, value, .. } => *ty == Type::Bool || value.ty == Type::Bool,
        Statement::StringManage { value, .. }
        | Statement::Assignment { value, .. }
        | Statement::Write { value, .. } => value.ty == Type::Bool,
        Statement::Print { format, value, .. } => {
            *format == PrintFormat::Bool || value.ty == Type::Bool
        }
        Statement::Call { arguments, .. } => arguments.iter().any(|value| value.ty == Type::Bool),
        Statement::Return { value, .. } => {
            value.as_ref().is_some_and(|value| value.ty == Type::Bool)
        }
        Statement::If {
            condition,
            then_body,
            else_body,
            ..
        } => {
            condition.ty == Type::Bool
                || then_body.iter().any(statement_uses_bool)
                || else_body.iter().any(statement_uses_bool)
        }
        Statement::While { condition, body } => {
            condition.ty == Type::Bool || body.iter().any(statement_uses_bool)
        }
        Statement::For {
            initializer,
            condition,
            update,
            body,
        } => {
            statement_uses_bool(initializer)
                || condition.ty == Type::Bool
                || statement_uses_bool(update)
                || body.iter().any(statement_uses_bool)
        }
        Statement::Break | Statement::Continue => false,
    }
}

// 型付きのload/storeだけを生成し、要素のコピー規則は共通IRに残します。
fn dynamic_access_name(element: &Type, operation: &str, module: &Module) -> String {
    format!(
        "cerune_dynamic_{operation}_{}",
        array_element_name(element, module)
    )
}
fn emit_dynamic_array_access(element: &Type, module: &Module, output: &mut String) {
    let ty = c_type(element, module);
    let get = dynamic_access_name(element, "get", module);
    let at = dynamic_access_name(element, "at", module);
    writeln!(
        output,
        r#"static {ty} {get}(cerune_dynamic_array value, int64_t index, const char *origin) {{
    if (index < 0 || index >= cerune_array_length(value))
        cerune_runtime_fail("array-index-out-of-bounds", origin);
    assert(value.owner && index < value.owner->initialized);
    return (({ty} *)value.owner->data)[index];
}}
static {ty} *{at}(cerune_dynamic_array *value, int64_t index, const char *origin) {{
    if (index < 0 || index >= cerune_array_length(*value))
        cerune_runtime_fail("array-index-out-of-bounds", origin);
    assert(value->owner && index < value->owner->initialized);
    return &(({ty} *)value->owner->data)[index];
}}
"#
    )
    .unwrap();
}
