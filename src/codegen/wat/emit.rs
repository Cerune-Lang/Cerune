use std::fmt::Write;

use super::ir::{Function, Instruction, LoopKind, Module, Origin, Type};

pub fn emit(module: &Module) -> String {
    emit_configured(module, false)
}

pub(super) fn emit_configured(module: &Module, trace: bool) -> String {
    emit_module(module, None, trace)
}

pub(super) fn emit_library(module: &Module, exports: &[super::library::Export]) -> String {
    emit_module(module, Some(exports), false)
}

fn emit_module(
    module: &Module,
    exports: Option<&[super::library::Export]>,
    with_trace: bool,
) -> String {
    let mut output = super::trace::WatText::new(with_trace);
    let mut helpers = std::collections::BTreeMap::new();
    let mut uses_failures = module.uses_flush || module.uses_write || super::frame::used(module);
    for instruction in module.instructions.iter().chain(
        module
            .functions
            .iter()
            .flat_map(|function| &function.instructions),
    ) {
        collect_helpers(instruction, &mut helpers, &mut uses_failures);
    }

    writeln!(output, "(module").unwrap();
    if with_trace {
        output.push_str(
            "  (import \"cerune\" \"trace_event_v1\" (func $trace_event_v1 (param i32)))\n",
        );
    }
    if module.uses_clock {
        output.push_str(super::clock::IMPORT);
    }
    if module.uses_database {
        output.push_str(super::database::IMPORT);
    }
    if module.uses_tcp {
        if helpers
            .values()
            .any(|(i, _)| matches!(i,Instruction::Tcp {operation,..} if operation.uses_lease()))
        {
            output.push_str(
                &super::tcp::IMPORT.replace("\"tcp_begin_v1\"", "\"tcp_begin_lease_v1\""),
            );
        } else {
            output.push_str(super::tcp::IMPORT);
        }
        if helpers.values().any(|(i, _)| {
            matches!(
                i,
                Instruction::Tcp {
                    operation: crate::runtime::net::Operation::HttpsGet,
                    ..
                }
            )
        }) {
            output.push_str(
                "  (import \"cerune\" \"https_code_v1\" (func $https_code_v1 (result i32)))\n",
            );
        }
    }
    if module.uses_process {
        output.push_str(super::process::IMPORT);
    }
    if module.uses_arguments {
        output.push_str(super::arguments::IMPORT);
    }
    if module.uses_files {
        output.push_str(super::files::IMPORT);
    }
    if module.uses_input {
        output.push_str(super::input::IMPORT);
    }
    if module.uses_write {
        output.push_str(super::output::IMPORT);
        for kind in super::output::float_kinds(module) {
            output.push_str(&super::output::float_import(kind));
        }
    }
    if uses_failures {
        output.push_str(
            "  (import \"cerune\" \"write_error_byte\" (func $write_error_byte (param i32)))\n",
        );
    }
    if module.uses_flush
        || module.uses_arguments
        || module.uses_files
        || module.uses_clock
        || module.uses_tcp
        || module.uses_process
    {
        output.push_str(
            "  (import \"cerune\" \"flush_stdout_v1\" (func $flush_stdout_v1 (result i32)))\n",
        );
    }
    writeln!(output).unwrap();

    for (name, (instruction, origin)) in helpers {
        emit_helper(instruction, origin, &name, module, &mut output);
    }

    if module.memory_pages > 0 || module.uses_strings {
        writeln!(output, "  (memory {})", module.memory_pages).unwrap();
        writeln!(output).unwrap();
    }

    if module.uses_strings {
        super::string::emit(module, &mut output);
        if let Some(limit) = module.string_heap_limit {
            output.push_str(&super::heap::support(limit, module.string_heap_start));
        }
    }

    if let Some(limit) = module.array_heap_limit {
        output.push_str(&super::array::support(
            limit,
            module.string_heap_start,
            !(module.uses_strings && module.string_heap_limit.is_some()),
            module.uses_fixed_field_views,
        ));
    }
    super::frame::support(module, &mut output);
    super::call::support(module, &mut output);
    if module.uses_write {
        super::output::support(module, &mut output);
    }
    if module.uses_input || module.uses_arguments || module.uses_files || module.uses_database {
        output.push_str(super::utf8::SUPPORT);
    }
    if module.uses_database {
        super::database::support(module, &mut output);
    }
    if module.uses_input {
        output.push_str(&super::input::support(module.string_heap_start));
    }
    if module.uses_arguments {
        super::arguments::support(module, &mut output);
    }
    if module.uses_files {
        super::files::support(module, &mut output);
    }
    if module.uses_clock {
        output.push_str(super::clock::STATE);
    }
    if module.uses_clock || module.uses_tcp || module.uses_process {
        output.push_str(include_str!("diagnostic-number.wat.inc"));
    }
    if module.uses_tcp {
        output.push_str(super::tcp::SUPPORT);
    }
    if module.uses_process {
        super::process::support(module, &mut output);
    }
    for function in &module.functions {
        emit_function(function, module, &mut output);
        writeln!(output).unwrap();
    }

    if let Some(exports) = exports {
        emit_exports(module, exports, &mut output);
    } else {
        writeln!(output, "  (func $main").unwrap();
        if super::frame::used(module) {
            output.push_str("    (local $cerune.frame.base i32) (local $cerune.frame.next i32)\n");
        }

        for local in &module.locals {
            writeln!(
                output,
                "    (local $cerune_{} {})",
                local.name,
                wat_type(local.ty),
            )
            .unwrap();
        }

        if !module.locals.is_empty() {
            writeln!(output).unwrap();
        }

        if module.uses_clock {
            output.push_str("    (global.set $clock.read (i32.const 0))\n");
        }
        if module.uses_tcp {
            output.push_str("    call $cerune_tcp_start\n");
        }
        if module.uses_process {
            output.push_str("    call $cerune_process_start\n");
        }
        if module.uses_files {
            output.push_str("    call $cerune_files_start\n");
        }
        if module.uses_arguments {
            output.push_str("    call $cerune_arguments_start\n");
        }
        if module.entry_frame_size > 0 {
            super::frame::allocate(
                module.entry_frame_size,
                module.entry_origin,
                "    ",
                &mut output,
            );
            output.push_str("    local.set $cerune.frame.base\n");
        }
        for instruction in &module.instructions {
            emit_instruction(instruction, 2, module, None, &mut output);
        }

        if let Some(function_id) = module.explicit_main {
            super::call::enter(module, function_id, None, "    ", &mut output);
            super::frame::allocate(
                module.functions[function_id].frame_size,
                None,
                "    ",
                &mut output,
            );
            if module.uses_database {
                output.push_str("    i32.const 0\n");
            }
            if module.uses_tcp || module.uses_clock {
                super::caller::push(None, false, "    ", &mut output);
            }
            output.function("call", module, function_id, None, "    ");
            writeln!(
                output,
                "    call ${}",
                function_name(&module.functions[function_id])
            )
            .unwrap();
            super::call::leave(module, function_id, "    ", &mut output);
        }

        if module.entry_frame_size > 0 {
            super::frame::release("    ", &mut output);
        }
        writeln!(output, "  )").unwrap();

        writeln!(output, "  (export \"main\" (func $main))").unwrap();
    }

    if module.uses_database {
        super::database::sites(&mut output);
    }
    output.finish()
}

fn emit_exports(
    module: &Module,
    exports: &[super::library::Export],
    output: &mut super::trace::WatText,
) {
    use super::library::ScalarType;
    for (index, export) in exports.iter().enumerate() {
        let function = module
            .functions
            .iter()
            .find(|f| f.id == export.function_id().0)
            .expect("checked export");
        let span = export.span();
        writeln!(
            output,
            "  ;; export {}: function={} file={} bytes={}..{}",
            export.name(),
            export.function_id().0,
            span.source_id().index(),
            span.start(),
            span.end()
        )
        .unwrap();
        write!(output, "  (func $cerune_export_{index}").unwrap();
        for ty in export.parameters() {
            write!(output, " (param {})", ty.name()).unwrap();
        }
        writeln!(output, " (result {})", export.result().name()).unwrap();
        if super::frame::used(module) {
            output.push_str("    (local $cerune.frame.next i32)\n");
        }
        for (i, ty) in export.parameters().iter().enumerate() {
            writeln!(output, "    local.get {i}").unwrap();
            if *ty == ScalarType::I32 {
                writeln!(output, "    i64.extend_i32_s").unwrap();
            }
        }
        super::frame::allocate(function.frame_size, None, "    ", output);
        writeln!(output, "    call ${}", function_name(function)).unwrap();
        if export.result() == ScalarType::I32 {
            writeln!(output, "    i32.wrap_i64").unwrap();
        }
        writeln!(output, "  )").unwrap();
        // Keep names readable; escape bytes that need WAT string encoding.
        let name = export
            .name()
            .as_bytes()
            .iter()
            .map(|b| match b {
                b' '..=b'~' if *b != b'"' && *b != b'\\' => char::from(*b).to_string(),
                _ => format!("\\{b:02x}"),
            })
            .collect::<String>();
        writeln!(
            output,
            "  (export \"{name}\" (func $cerune_export_{index}))"
        )
        .unwrap();
    }
}

fn collect_helpers<'a>(
    instruction: &'a Instruction,
    helpers: &mut std::collections::BTreeMap<String, (&'a Instruction, Origin)>,
    uses_failures: &mut bool,
) {
    match instruction {
        Instruction::Located {
            origin,
            instruction,
        } => {
            if !matches!(instruction.as_ref(), Instruction::StringByteAt) {
                *uses_failures = true;
            }
            helpers.insert(
                super::failure::helper_name(instruction, *origin),
                (instruction, *origin),
            );
        }
        Instruction::Output { origin, .. } => {
            *uses_failures = true;
            helpers.insert(
                super::failure::helper_name(instruction, *origin),
                (instruction, *origin),
            );
        }
        Instruction::Failure(_) => *uses_failures = true,
        Instruction::If {
            then_instructions,
            else_instructions,
            ..
        }
        | Instruction::IfBool {
            then_instructions,
            else_instructions,
        } => {
            for child in then_instructions.iter().chain(else_instructions) {
                collect_helpers(child, helpers, uses_failures);
            }
        }
        Instruction::Loop {
            condition_instructions,
            body_instructions,
            update_instructions,
            ..
        } => {
            for child in condition_instructions
                .iter()
                .chain(body_instructions)
                .chain(update_instructions)
            {
                collect_helpers(child, helpers, uses_failures);
            }
        }
        _ => {}
    }
}

fn emit_helper(
    instruction: &Instruction,
    origin: Origin,
    name: &str,
    module: &Module,
    output: &mut super::trace::WatText,
) {
    match instruction {
        Instruction::Output { kind, newline, .. } => {
            super::output::located(kind, *newline, origin, name, output)
        }
        Instruction::ArrayReserve { .. }
        | Instruction::ArrayAllocate { .. }
        | Instruction::ArrayAddress
        | Instruction::ArrayIndexCheck
        | Instruction::ArrayRangeCheck => super::array::checked(instruction, origin, name, output),
        Instruction::ArgumentCount | Instruction::ArgumentGet => {
            super::arguments::located(instruction, origin, name, output)
        }
        Instruction::DatabaseRun { request, outcome } => {
            super::database::located(module, *request, *outcome, name, output)
        }
        Instruction::MonotonicNs => super::clock::located(origin, name, output),
        Instruction::Tcp { operation, outcome } => {
            super::tcp::located(module, *operation, *outcome, origin, name, output)
        }
        Instruction::ProcessRun { request, outcome } => {
            super::process::located(module, *request, *outcome, origin, name, output)
        }
        Instruction::ReadLine => super::input::located(origin, name, output),
        Instruction::FileReadText
        | Instruction::FileWriteNew
        | Instruction::FileReadBytes
        | Instruction::FileWriteBytesNew => {
            super::files::located(instruction, origin, name, output)
        }
        Instruction::StringByteAt => super::string::byte_at(name, output),
        Instruction::StringConcat => super::heap::concat(origin, name, output),
        Instruction::StringFromUtf8Bytes => super::heap::from_utf8_bytes(origin, name, output),
        Instruction::ConvertNumeric { conversion } => {
            super::conversion::emit_support(*conversion, origin, name, output)
        }
        Instruction::IntegerBinary { op, ty } => {
            super::integer::emit_support(*op, *ty, origin, name, output)
        }
        Instruction::CheckIntegerRange { ty, failure } => {
            writeln!(output, "  (func ${name} (param $value i64) (result i64)").unwrap();
            super::failure::emit_if(
                &format!(
                    "    local.get $value\n    i64.const {}\n    i64.lt_s\n    local.get $value\n    i64.const {}\n    i64.gt_s\n    i32.or\n",
                    ty.minimum(),
                    ty.maximum()
                ),
                *failure,
                origin,
                output,
            );
            output.push_str("    local.get $value\n  )\n\n");
        }
        Instruction::CheckedI64Add
        | Instruction::CheckedI64Sub
        | Instruction::CheckedI64Mul
        | Instruction::CheckedI64DivS => {
            super::integer::emit_signed(instruction, origin, name, output)
        }
        _ => unreachable!("only checked operations have specialized helpers"),
    }
}

fn emit_function(function: &Function, module: &Module, output: &mut super::trace::WatText) {
    write!(output, "  (func ${}", function_name(function)).unwrap();
    for parameter in &function.parameters {
        write!(
            output,
            " (param $cerune_{} {})",
            parameter.name,
            wat_type(parameter.ty)
        )
        .unwrap();
    }
    write!(output, " (param $cerune.frame.base i32)").unwrap();
    if module.uses_database {
        output.push_str(" (param $cerune.db.caller i32)");
    }
    if module.uses_tcp || module.uses_clock {
        output.push_str(" (param $caller.node i64) (param $caller.source i64) (param $caller.start i64) (param $caller.end i64)");
    }
    if let Some(return_type) = function.return_type {
        write!(output, " (result {})", wat_type(return_type)).unwrap();
    }
    writeln!(output).unwrap();

    if super::frame::used(module) {
        output.push_str("    (local $cerune.frame.next i32)\n");
    }
    writeln!(
        output,
        "    ;; function={} private-frame-bytes={}",
        function.id, function.frame_size
    )
    .unwrap();
    for local in &function.locals {
        writeln!(
            output,
            "    (local $cerune_{} {})",
            local.name,
            wat_type(local.ty)
        )
        .unwrap();
    }
    if !function.locals.is_empty() {
        writeln!(output).unwrap();
    }
    for instruction in &function.instructions {
        emit_instruction(instruction, 2, module, Some(function), output);
    }
    write!(output, "  )").unwrap();
}

fn function_name(function: &Function) -> String {
    format!(
        "cerune_fn_{}_{}",
        function.name.replace('$', "_"),
        function.id
    )
}

fn emit_instruction(
    instruction: &Instruction,
    indent: usize,
    module: &Module,
    current: Option<&Function>,
    output: &mut super::trace::WatText,
) {
    let prefix = "  ".repeat(indent);

    match instruction {
        Instruction::Flush { origin } => {
            let record =
                crate::runtime::output::flush_failure_record(crate::runtime::output::Origin {
                    node_id: origin.node_id,
                    span: origin.span,
                });
            writeln!(output, "{prefix}call $flush_stdout_v1\n{prefix}if").unwrap();
            if output.tracing() {
                output.event(
                    crate::codegen::trace::flush_row(origin.node_id, origin.span),
                    &prefix,
                );
            }
            for b in format!("cerune: {record}\n").bytes() {
                writeln!(
                    output,
                    "{prefix}  i32.const {b}\n{prefix}  call $write_error_byte"
                )
                .unwrap();
            }
            writeln!(output, "{prefix}  unreachable\n{prefix}end").unwrap();
        }
        Instruction::Located {
            origin,
            instruction,
        } => {
            if matches!(&**instruction, Instruction::DatabaseRun { .. }) {
                let fallback = output.db_site(*origin);
                if current.is_some() {
                    writeln!(output,"{prefix}(select (local.get $cerune.db.caller) (i32.const {fallback}) (local.get $cerune.db.caller))").unwrap();
                } else {
                    writeln!(output, "{prefix}i32.const {fallback}").unwrap();
                }
            }
            if matches!(
                instruction.as_ref(),
                Instruction::Tcp { .. } | Instruction::MonotonicNs
            ) {
                super::caller::push(None, current.is_some(), &prefix, output);
            }
            writeln!(
                output,
                "{prefix}call ${}",
                super::failure::helper_name(instruction, *origin)
            )
            .unwrap();
        }
        Instruction::Failure(record) => super::failure::emit(*record, &prefix, output),
        Instruction::Output { origin, .. } => {
            writeln!(
                output,
                "{prefix}call ${}",
                super::failure::helper_name(instruction, *origin)
            )
            .unwrap();
        }
        Instruction::I64LtU => writeln!(output, "{prefix}i64.lt_u").unwrap(),
        Instruction::I64LeU => writeln!(output, "{prefix}i64.le_u").unwrap(),
        Instruction::I64GtU => writeln!(output, "{prefix}i64.gt_u").unwrap(),
        Instruction::I64GeU => writeln!(output, "{prefix}i64.ge_u").unwrap(),
        Instruction::ArrayReserve { .. }
        | Instruction::ArrayAllocate { .. }
        | Instruction::ArrayAddress
        | Instruction::ArrayIndexCheck
        | Instruction::ArrayRangeCheck => unreachable!("checked arrays carry their source origin"),
        Instruction::ArrayInitAddress => {
            writeln!(output, "{prefix}call $cerune_array_init_address").unwrap()
        }
        Instruction::ArrayInitialized => {
            writeln!(output, "{prefix}call $cerune_array_initialized").unwrap()
        }
        Instruction::ArrayCapacity => {
            writeln!(output, "{prefix}call $cerune_array_capacity").unwrap()
        }
        Instruction::ArrayLength => writeln!(output, "{prefix}call $cerune_array_length").unwrap(),
        Instruction::ArrayOpenSlot => {
            writeln!(output, "{prefix}call $cerune_array_open_slot").unwrap()
        }
        Instruction::ArrayRetain => writeln!(output, "{prefix}call $cerune_array_retain").unwrap(),
        Instruction::ArrayReleaseOwner => {
            writeln!(output, "{prefix}call $cerune_array_release_owner").unwrap()
        }
        Instruction::ArrayFree => writeln!(output, "{prefix}call $cerune_array_free").unwrap(),
        Instruction::ArgumentCount | Instruction::ArgumentGet => {
            unreachable!("arguments carry source origin")
        }
        Instruction::MonotonicNs
        | Instruction::Tcp { .. }
        | Instruction::DatabaseRun { .. }
        | Instruction::ProcessRun { .. } => {
            unreachable!("host calls carry a source origin")
        }
        Instruction::ReadLine => unreachable!("input carries its source origin"),
        Instruction::FileReadText
        | Instruction::FileWriteNew
        | Instruction::FileReadBytes
        | Instruction::FileWriteBytesNew => {
            unreachable!("files carry their source origin")
        }
        Instruction::StringByteAt => unreachable!("byte access carries its source origin"),
        Instruction::StringConcat => unreachable!("concat carries its source origin"),
        Instruction::StringFromUtf8Bytes => {
            unreachable!("string_from_utf8_bytes carries its source origin")
        }
        Instruction::StringManage { retain } => {
            writeln!(
                output,
                "{prefix}call $cerune_string_{}",
                if *retain { "retain" } else { "release" }
            )
            .unwrap();
        }
        Instruction::StringEqual => writeln!(output, "{prefix}call $cerune_string_equal").unwrap(),
        Instruction::StringNotEqual => {
            writeln!(output, "{prefix}call $cerune_string_equal\n{prefix}i32.eqz").unwrap()
        }
        Instruction::ConvertNumeric { conversion } => {
            writeln!(output, "{prefix}call ${}", conversion.helper()).unwrap();
        }
        Instruction::IntegerBinary { op, ty } => {
            writeln!(output, "{prefix}call ${}", op.helper(*ty)).unwrap();
        }
        Instruction::CheckIntegerRange { ty, .. } => {
            writeln!(output, "{prefix}call $cerune_check_{}", ty.name()).unwrap();
        }
        Instruction::FrameAddress(offset) => {
            writeln!(
                output,
                "{prefix}local.get $cerune.frame.base\n{prefix}i32.const {}\n{prefix}i32.add",
                *offset as u32
            )
            .unwrap();
        }
        Instruction::I32Const(value) => {
            writeln!(output, "{prefix}i32.const {value}").unwrap();
        }

        Instruction::I64Const(value) => {
            writeln!(output, "{prefix}i64.const {value}").unwrap();
        }

        Instruction::F32Const(text) => {
            writeln!(output, "{prefix}f32.const {text}").unwrap();
        }

        Instruction::F64Const(text) => {
            writeln!(output, "{prefix}f64.const {text}").unwrap();
        }

        Instruction::LocalGet(name) => {
            writeln!(output, "{prefix}local.get $cerune_{name}").unwrap();
        }

        Instruction::LocalSet(name) => {
            writeln!(output, "{prefix}local.set $cerune_{name}").unwrap();
        }

        Instruction::I32Load { offset } => emit_memory("i32.load", *offset, &prefix, output),
        Instruction::I64Load { offset } => emit_memory("i64.load", *offset, &prefix, output),
        Instruction::F32Load { offset } => emit_memory("f32.load", *offset, &prefix, output),
        Instruction::F64Load { offset } => emit_memory("f64.load", *offset, &prefix, output),
        Instruction::I32Store { offset } => emit_memory("i32.store", *offset, &prefix, output),
        Instruction::I64Store { offset } => emit_memory("i64.store", *offset, &prefix, output),
        Instruction::F32Store { offset } => emit_memory("f32.store", *offset, &prefix, output),
        Instruction::F64Store { offset } => emit_memory("f64.store", *offset, &prefix, output),

        Instruction::I32WrapI64 => emit_simple("i32.wrap_i64", &prefix, output),
        Instruction::I32Add => emit_simple("i32.add", &prefix, output),
        Instruction::I32Mul => emit_simple("i32.mul", &prefix, output),
        Instruction::Unreachable => emit_simple("unreachable", &prefix, output),

        Instruction::If {
            then_instructions,
            else_instructions,
            ..
        }
        | Instruction::IfBool {
            then_instructions,
            else_instructions,
        } => {
            let result = if matches!(instruction, Instruction::IfBool { .. }) {
                " (result i32)"
            } else {
                ""
            };
            let site = match instruction {
                Instruction::If { condition, .. }
                    if output.tracing() && current.is_none_or(|f| f.trace_conditions) =>
                {
                    *condition
                }
                _ => None,
            };
            writeln!(output, "{prefix}if{result}").unwrap();
            if let Some(site) = site {
                output.branch(true, site, &prefix);
            }
            for instruction in then_instructions {
                emit_instruction(instruction, indent + 1, module, current, output);
            }
            if !else_instructions.is_empty() || site.is_some() {
                writeln!(output, "{prefix}else").unwrap();
                if let Some(site) = site {
                    output.branch(false, site, &prefix);
                }
                for instruction in else_instructions {
                    emit_instruction(instruction, indent + 1, module, current, output);
                }
            }
            writeln!(output, "{prefix}end").unwrap();
        }

        Instruction::Loop {
            kind,
            id,
            condition_instructions,
            body_instructions,
            update_instructions,
        } => {
            let name = loop_name(*kind);
            writeln!(output, "{prefix}block ${name}_end_{id}").unwrap();
            writeln!(output, "{prefix}  loop ${name}_condition_{id}").unwrap();
            for instruction in condition_instructions {
                emit_instruction(instruction, indent + 2, module, current, output);
            }
            writeln!(output, "{prefix}    i32.eqz").unwrap();
            writeln!(output, "{prefix}    br_if ${name}_end_{id}").unwrap();
            writeln!(output, "{prefix}    block ${name}_continue_{id}").unwrap();
            for instruction in body_instructions {
                emit_instruction(instruction, indent + 3, module, current, output);
            }
            writeln!(output, "{prefix}    end").unwrap();
            for instruction in update_instructions {
                emit_instruction(instruction, indent + 2, module, current, output);
            }
            writeln!(output, "{prefix}    br ${name}_condition_{id}").unwrap();
            writeln!(output, "{prefix}  end").unwrap();
            writeln!(output, "{prefix}end").unwrap();
        }

        Instruction::Break { kind, id } => {
            writeln!(output, "{prefix}br ${}_end_{id}", loop_name(*kind)).unwrap();
        }

        Instruction::Continue { kind, id } => {
            writeln!(output, "{prefix}br ${}_continue_{id}", loop_name(*kind)).unwrap();
        }

        Instruction::Call {
            function_id,
            origin,
        } => {
            super::call::enter(module, *function_id, Some(*origin), &prefix, output);
            super::frame::allocate(
                module.functions[*function_id].frame_size,
                Some(*origin),
                &prefix,
                output,
            );
            if module.uses_database {
                if module.source_functions[*function_id] {
                    let site = output.db_site(*origin);
                    writeln!(output, "{prefix}i32.const {site}").unwrap();
                } else if current.is_some() {
                    writeln!(output, "{prefix}local.get $cerune.db.caller").unwrap();
                } else {
                    writeln!(output, "{prefix}i32.const 0").unwrap();
                }
            }
            if module.uses_tcp || module.uses_clock {
                super::caller::push(
                    module.source_functions[*function_id].then_some(*origin),
                    current.is_some(),
                    &prefix,
                    output,
                );
            }
            output.function("call", module, *function_id, Some(*origin), &prefix);
            writeln!(
                output,
                "{prefix}call ${}",
                function_name(&module.functions[*function_id])
            )
            .unwrap();
            super::call::leave(module, *function_id, &prefix, output);
        }

        Instruction::Return(origin) => {
            if let Some(f) = current {
                output.function("return", module, f.id, *origin, &prefix);
            }
            if super::frame::used(module) {
                super::frame::release(&prefix, output);
            }
            emit_simple("return", &prefix, output);
        }

        Instruction::CheckedI64Add => emit_simple("call $cerune_i64_add", &prefix, output),
        Instruction::CheckedI64Sub => emit_simple("call $cerune_i64_sub", &prefix, output),
        Instruction::CheckedI64Mul => emit_simple("call $cerune_i64_mul", &prefix, output),
        Instruction::CheckedI64DivS => emit_simple("i64.div_s", &prefix, output),
        Instruction::I64Eq => emit_simple("i64.eq", &prefix, output),
        Instruction::I64Ne => emit_simple("i64.ne", &prefix, output),
        Instruction::I64LtS => emit_simple("i64.lt_s", &prefix, output),
        Instruction::I64LeS => emit_simple("i64.le_s", &prefix, output),
        Instruction::I64GtS => emit_simple("i64.gt_s", &prefix, output),
        Instruction::I64GeS => emit_simple("i64.ge_s", &prefix, output),

        Instruction::I32Eq => emit_simple("i32.eq", &prefix, output),
        Instruction::I32Ne => emit_simple("i32.ne", &prefix, output),
        Instruction::I32Eqz => emit_simple("i32.eqz", &prefix, output),

        Instruction::F32Add => emit_simple("f32.add", &prefix, output),
        Instruction::F32Sub => emit_simple("f32.sub", &prefix, output),
        Instruction::F32Mul => emit_simple("f32.mul", &prefix, output),
        Instruction::F32Div => emit_simple("f32.div", &prefix, output),
        Instruction::F32Neg => emit_simple("f32.neg", &prefix, output),
        Instruction::F32Eq => emit_simple("f32.eq", &prefix, output),
        Instruction::F32Ne => emit_simple("f32.ne", &prefix, output),
        Instruction::F32Lt => emit_simple("f32.lt", &prefix, output),
        Instruction::F32Le => emit_simple("f32.le", &prefix, output),
        Instruction::F32Gt => emit_simple("f32.gt", &prefix, output),
        Instruction::F32Ge => emit_simple("f32.ge", &prefix, output),

        Instruction::F64Add => emit_simple("f64.add", &prefix, output),
        Instruction::F64Sub => emit_simple("f64.sub", &prefix, output),
        Instruction::F64Mul => emit_simple("f64.mul", &prefix, output),
        Instruction::F64Div => emit_simple("f64.div", &prefix, output),
        Instruction::F64Neg => emit_simple("f64.neg", &prefix, output),
        Instruction::F64Eq => emit_simple("f64.eq", &prefix, output),
        Instruction::F64Ne => emit_simple("f64.ne", &prefix, output),
        Instruction::F64Lt => emit_simple("f64.lt", &prefix, output),
        Instruction::F64Le => emit_simple("f64.le", &prefix, output),
        Instruction::F64Gt => emit_simple("f64.gt", &prefix, output),
        Instruction::F64Ge => emit_simple("f64.ge", &prefix, output),
    }
}

fn emit_simple(instruction: &str, prefix: &str, output: &mut String) {
    writeln!(output, "{prefix}{instruction}").unwrap();
}

fn emit_memory(instruction: &str, offset: u32, prefix: &str, output: &mut String) {
    if offset == 0 {
        writeln!(output, "{prefix}{instruction}").unwrap();
    } else {
        writeln!(output, "{prefix}{instruction} offset={offset}").unwrap();
    }
}

fn wat_type(ty: Type) -> &'static str {
    match ty {
        Type::DynamicArray | Type::String | Type::Bool => "i32",
        Type::I64 => "i64",
        Type::F32 => "f32",
        Type::F64 => "f64",
        Type::Pointer => "i32",
    }
}

fn loop_name(kind: LoopKind) -> &'static str {
    match kind {
        LoopKind::While => "while",
        LoopKind::For => "for",
    }
}
