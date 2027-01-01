use std::fmt::Write;

use super::{
    AssignmentProjection, BinaryOp, Expr, ExprKind, FieldValueOrigin, Program, ReturnType,
    Statement, StatementKind, Type, UnaryOp,
};

fn emit_constraints(output: &mut String, origin: &crate::ast::GenericOrigin) {
    for (p, actual) in origin.parameters.iter().zip(&origin.arguments) {
        if let Some((kind, at)) = p.constraint {
            writeln!(
                output,
                ";   constraint {}: {} = {} [source={} bytes={}..{}]",
                p.name,
                kind.name(),
                actual,
                at.source_id().index(),
                at.start(),
                at.end()
            )
            .unwrap();
        }
    }
}

pub fn emit(program: &Program) -> String {
    let mut output = String::new();
    writeln!(output, "; Cerune IR v0.2").unwrap();
    if program.first_dynamic_array_span().is_some() {
        writeln!(
            output,
            "; array-heap-limit={} bytes (live element storage)",
            program.array_heap_limit
        )
        .unwrap();
    }
    let ownership_lowered = super::string_usage::string_heap_limit(program).is_some();
    if ownership_lowered {
        writeln!(
            output,
            "; string-heap-limit={} bytes (live dynamic payload)",
            program.string_heap_limit
        )
        .unwrap();
    }
    writeln!(
        output,
        "; #N identifies one statement or expression in this compilation"
    )
    .unwrap();

    if !program.constant_definitions.is_empty()
        || !program.type_definitions.is_empty()
        || !program.function_definitions.is_empty()
        || !program.statements.is_empty()
    {
        writeln!(output).unwrap();
    }

    for definition in &program.constant_definitions {
        write!(
            output,
            "const %{}@{}: {} = ",
            definition.name,
            definition.id,
            type_name(&definition.ty, program)
        )
        .unwrap();
        emit_expr(&definition.initializer, program, &mut output);
        output.push_str(" => ");
        emit_expr(&definition.value, program, &mut output);
        writeln!(output, " [compile-time]").unwrap();
        if let Some(steps) = definition.evaluation_steps {
            writeln!(output, "  evaluation steps={steps}").unwrap();
        }
        for span in &definition.array_length_uses {
            writeln!(
                output,
                "  array-length %{}@{} => {} [source={} bytes={}..{}]",
                definition.name,
                definition.id,
                match definition.value.kind {
                    super::ExprKind::Integer(n) => n,
                    _ => unreachable!(),
                },
                span.source_id().index(),
                span.start(),
                span.end()
            )
            .unwrap();
        }
    }
    for definition in &program.type_definitions {
        if let Some(variants) = &definition.variants {
            writeln!(
                output,
                "enum %{}@{} tags [{}]",
                definition.name,
                definition.id.0,
                variants
                    .iter()
                    .enumerate()
                    .map(|(id, name)| format!("{name}={id}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .unwrap();
        }
        if let Some(origin) = &definition.generic_origin {
            writeln!(
                output,
                "; instantiate {} {}<{}> [definition source={} bytes={}..{}]",
                if definition.variants.is_some() {
                    "enum"
                } else {
                    "type"
                },
                origin.template,
                origin.arguments.join(", "),
                origin.definition.source_id().index(),
                origin.definition.start(),
                origin.definition.end()
            )
            .unwrap();
            emit_constraints(&mut output, origin);
            for usage in &origin.calls {
                writeln!(
                    output,
                    ";   use [source={} bytes={}..{}]",
                    usage.span.source_id().index(),
                    usage.span.start(),
                    usage.span.end()
                )
                .unwrap();
            }
        }
        writeln!(output, "type %{}@{} {{", definition.name, definition.id.0).unwrap();
        for field in &definition.fields {
            write!(
                output,
                "  field %{}@{}: {}",
                field.name,
                field.id.0,
                type_name(&field.ty, program)
            )
            .unwrap();
            if let Some(default) = &field.default {
                output.push_str(" = ");
                emit_expr(default, program, &mut output);
            }
            writeln!(output).unwrap();
        }
        writeln!(output, "}}").unwrap();
        if !program.function_definitions.is_empty() || !program.statements.is_empty() {
            writeln!(output).unwrap();
        }
    }

    for (index, function) in program.function_definitions.iter().enumerate() {
        if let Some(kind) = function.lowering {
            let name = match kind {
                super::LoweringKind::SliceView => "slice-view",
                super::LoweringKind::AggregateEquality => "aggregate-equality",
                super::LoweringKind::AggregateDisplay => "aggregate-display",
                super::LoweringKind::MatchBinding => "match-binding",
                super::LoweringKind::StopCapture => "stop-capture",
                super::LoweringKind::FunctionDispatch => "function-dispatch",
                super::LoweringKind::MatchSelect => "match-selection",
                super::LoweringKind::IfValue => "if-value",
                super::LoweringKind::OwnershipExpression => "ownership-expression",
                super::LoweringKind::OwnershipRetain => "ownership-retain",
                super::LoweringKind::OwnershipRelease => "ownership-release",
                super::LoweringKind::OwnershipReplace => "ownership-replace",
            };
            writeln!(
                output,
                "; lower {name} [generated source={} bytes={}..{}]",
                function.span.source_id().index(),
                function.span.start(),
                function.span.end()
            )
            .unwrap();
        }
        if let Some(origin) = &function.generic_origin {
            writeln!(
                output,
                "; instantiate {}::<{}> [definition source={} bytes={}..{}]",
                origin.template,
                origin.arguments.join(", "),
                origin.definition.source_id().index(),
                origin.definition.start(),
                origin.definition.end()
            )
            .unwrap();
            emit_constraints(&mut output, origin);
            for call in &origin.calls {
                let usage = if call.function_value {
                    "function value"
                } else {
                    "call"
                };
                writeln!(
                    output,
                    ";   {usage} [source={} bytes={}..{}]",
                    call.span.source_id().index(),
                    call.span.start(),
                    call.span.end()
                )
                .unwrap();
                if call.inferred || call.function_value {
                    let label = if call.inferred {
                        "inferred"
                    } else {
                        "specified"
                    };
                    for (arg, span) in origin.arguments.iter().zip(&call.argument_spans) {
                        writeln!(
                            output,
                            ";     {label} {arg} from [source={} bytes={}..{}]",
                            span.source_id().index(),
                            span.start(),
                            span.end()
                        )
                        .unwrap();
                    }
                }
            }
        }
        if ownership_lowered {
            let arguments = match function.argument_ownership() {
                super::ArgumentOwnership::Owned => "owned".to_string(),
                super::ArgumentOwnership::Borrowed => "borrowed".to_string(),
                super::ArgumentOwnership::Mixed { borrowed_indices } => {
                    format!("borrowed-indices={borrowed_indices:?}")
                }
            };
            writeln!(output, "; ownership arguments={arguments}").unwrap();
        }
        if function.is_const {
            output.push_str("const ");
        }
        write!(output, "fn %{}@{}(", function.name, function.id.0).unwrap();
        for (parameter_index, parameter) in function.parameters.iter().enumerate() {
            if parameter_index > 0 {
                output.push_str(", ");
            }
            if parameter.borrow.is_some() {
                output.push_str("borrow ");
            }
            write!(
                output,
                "%{}@{}: {}",
                parameter.name,
                parameter.id.0,
                type_name(&parameter.ty, program)
            )
            .unwrap();
        }
        if let Some(name) = &function.external {
            let result = match &function.return_type {
                ReturnType::Void => "void".to_owned(),
                ReturnType::Value(ty) => type_name(ty, program),
            };
            writeln!(output, ") -> {result} extern \"C\" {name:?};").unwrap();
            continue;
        }
        match &function.return_type {
            ReturnType::Void => writeln!(output, ") -> void {{").unwrap(),
            ReturnType::Value(ty) => {
                writeln!(output, ") -> {} {{", type_name(ty, program)).unwrap()
            }
        }
        for statement in &function.body {
            emit_statement(statement, 1, program, &mut output);
        }
        writeln!(output, "}}").unwrap();
        if index + 1 < program.function_definitions.len() || !program.statements.is_empty() {
            writeln!(output).unwrap();
        }
    }

    for statement in &program.statements {
        emit_statement(statement, 0, program, &mut output);
    }

    output
}

fn emit_statement(statement: &Statement, indent: usize, program: &Program, output: &mut String) {
    let prefix = "  ".repeat(indent);
    let node = format!("#{} ", statement.id.0);

    match &statement.kind {
        StatementKind::ArrayInitialize { array, value } => {
            write!(output, "{prefix}{node}array.initialize-next ").unwrap();
            emit_expr(array, program, output);
            output.push_str(", ");
            emit_expr(value, program, output);
            output.push('\n');
        }
        StatementKind::ArrayOpenSlot { value } => {
            write!(output, "{prefix}{node}array.open-slot ").unwrap();
            emit_expr(value, program, output);
            output.push('\n');
        }
        StatementKind::ArrayRetain { value } | StatementKind::ArrayFree { value } => {
            write!(
                output,
                "{prefix}{node}{} ",
                if matches!(statement.kind, StatementKind::ArrayRetain { .. }) {
                    "array.retain-owner"
                } else {
                    "array.free-elements"
                }
            )
            .unwrap();
            emit_expr(value, program, output);
            output.push('\n');
        }
        StatementKind::ArrayIndexCheck { length, index } => {
            write!(output, "{prefix}{node}array.check-index ").unwrap();
            emit_expr(length, program, output);
            output.push_str(", ");
            emit_expr(index, program, output);
            output.push('\n');
        }
        StatementKind::ArrayRangeCheck { length, start, end } => {
            write!(output, "{prefix}{node}array.check-range ").unwrap();
            emit_expr(length, program, output);
            output.push_str(", ");
            emit_expr(start, program, output);
            output.push_str(", ");
            emit_expr(end, program, output);
            output.push('\n');
        }

        StatementKind::Binding {
            borrowed,
            id,
            mutable,
            name,
            ty,
            value,
        } => {
            if *mutable {
                output.push_str(&prefix);
                output.push_str(&node);
                output.push_str("mut ");
            } else {
                output.push_str(&prefix);
                output.push_str(&node);
            }
            if *borrowed {
                output.push_str("read ");
            }
            write!(output, "%{name}@{}: {} = ", id.0, type_name(ty, program)).unwrap();
            emit_expr(value, program, output);
            writeln!(output).unwrap();
        }
        StatementKind::Assignment { target, value } => {
            write!(
                output,
                "{prefix}{node}set %{}@{}:{}",
                target.name,
                target.id.0,
                type_name(&target.root_ty, program)
            )
            .unwrap();
            for projection in &target.projections {
                let (AssignmentProjection::Index { index, .. }
                | AssignmentProjection::DynamicIndex { index, .. }) = projection;
                output.push('[');
                emit_expr(index, program, output);
                output.push(']');
            }
            if !target.projections.is_empty() {
                write!(output, ":{}", type_name(&target.ty, program)).unwrap();
            }
            output.push_str(" = ");
            emit_expr(value, program, output);
            writeln!(output).unwrap();
        }
        StatementKind::StringManage { value, retain } => {
            write!(
                output,
                "{prefix}{node}string.{} ",
                if *retain { "retain" } else { "release" }
            )
            .unwrap();
            emit_expr(value, program, output);
            writeln!(output).unwrap();
        }
        StatementKind::Write { value, quoted } => {
            write!(
                output,
                "{prefix}{node}write{} ",
                if *quoted { ".quoted" } else { "" }
            )
            .unwrap();
            emit_expr(value, program, output);
            writeln!(output).unwrap();
        }
        StatementKind::FileWriteNew {
            name,
            text,
            max_bytes,
        } => {
            write!(output, "{prefix}{node}file.write_new.utf8(").unwrap();
            emit_expr(name, program, output);
            output.push_str(", ");
            emit_expr(text, program, output);
            output.push_str(", ");
            emit_expr(max_bytes, program, output);
            writeln!(output, ")").unwrap();
        }
        StatementKind::FileWriteBytesNew {
            name,
            bytes,
            max_bytes,
        } => {
            write!(output, "{prefix}{node}file.write_bytes_new(").unwrap();
            emit_expr(name, program, output);
            output.push_str(", ");
            emit_expr(bytes, program, output);
            output.push_str(", ");
            emit_expr(max_bytes, program, output);
            writeln!(output, ")").unwrap();
        }
        StatementKind::Flush => {
            writeln!(output, "{prefix}{node}flush.stdout").unwrap();
        }
        StatementKind::Print { value } => {
            write!(
                output,
                "{prefix}{node}print.{} ",
                type_name(&value.ty, program)
            )
            .unwrap();
            emit_expr(value, program, output);
            writeln!(output).unwrap();
        }
        StatementKind::Call {
            function_id,
            function_name,
            arguments,
        } => {
            write!(
                output,
                "{prefix}{node}call %{function_name}@{}(",
                function_id.0
            )
            .unwrap();
            emit_arguments(arguments, program, output);
            writeln!(output, ")").unwrap();
        }
        StatementKind::Return { value } => {
            write!(output, "{prefix}{node}return").unwrap();
            if let Some(value) = value {
                output.push(' ');
                emit_expr(value, program, output);
            }
            writeln!(output).unwrap();
        }
        StatementKind::If {
            branch,
            condition,
            then_body,
            else_body,
        } => {
            write!(output, "{prefix}{node}if.bool ").unwrap();
            emit_expr(condition, program, output);
            match branch {
                super::BranchOrigin::Condition => {}
                super::BranchOrigin::Protected(id) => {
                    write!(output, " [source-condition={}]", id.0).unwrap()
                }
                super::BranchOrigin::Check => output.push_str(" [attempt-check]"),
            }
            writeln!(output, " {{").unwrap();
            for statement in then_body {
                emit_statement(statement, indent + 1, program, output);
            }
            write!(output, "{prefix}}}").unwrap();

            if else_body.is_empty() {
                writeln!(output).unwrap();
            } else {
                writeln!(output, " else {{").unwrap();
                for statement in else_body {
                    emit_statement(statement, indent + 1, program, output);
                }
                writeln!(output, "{prefix}}}").unwrap();
            }
        }
        StatementKind::While { condition, body } => {
            write!(output, "{prefix}{node}while.bool ").unwrap();
            emit_expr(condition, program, output);
            writeln!(output, " {{").unwrap();
            for statement in body {
                emit_statement(statement, indent + 1, program, output);
            }
            writeln!(output, "{prefix}}}").unwrap();
        }
        StatementKind::For {
            initializer,
            condition,
            update,
            body,
        } => {
            writeln!(output, "{prefix}{node}for.loop {{").unwrap();
            writeln!(output, "{prefix}  start {{").unwrap();
            emit_statement(initializer, indent + 2, program, output);
            writeln!(output, "{prefix}  }}").unwrap();
            write!(output, "{prefix}  condition.bool ").unwrap();
            emit_expr(condition, program, output);
            writeln!(output).unwrap();
            writeln!(output, "{prefix}  body {{").unwrap();
            for statement in body {
                emit_statement(statement, indent + 2, program, output);
            }
            writeln!(output, "{prefix}  }}").unwrap();
            writeln!(output, "{prefix}  update {{").unwrap();
            emit_statement(update, indent + 2, program, output);
            writeln!(output, "{prefix}  }}").unwrap();
            writeln!(output, "{prefix}}}").unwrap();
        }
        StatementKind::Break => {
            writeln!(output, "{prefix}{node}break").unwrap();
        }
        StatementKind::Continue => {
            writeln!(output, "{prefix}{node}continue").unwrap();
        }
    }
}

fn emit_expr(expr: &Expr, program: &Program, output: &mut String) {
    write!(output, "#{} ", expr.id.0).unwrap();

    match &expr.kind {
        ExprKind::BorrowedLength { source } => {
            write!(output, "array.borrowed-length(#{})", source.0).unwrap();
        }
        ExprKind::ArrayRepeat { value, count } => {
            output.push_str("array.repeat(");
            emit_expr(value, program, output);
            output.push_str(", ");
            emit_expr(count, program, output);
            output.push(')');
        }
        ExprKind::ArrayTryPush { source, item } => {
            output.push_str("array.try-push(");
            emit_expr(source, program, output);
            output.push_str(", ");
            emit_expr(item, program, output);
            output.push(')');
        }
        ExprKind::ArrayCopy { value, range }
        | ExprKind::ArrayAppend {
            source: value,
            range,
            ..
        } => {
            output.push_str(if matches!(expr.kind, ExprKind::ArrayAppend { .. }) {
                "array.append("
            } else {
                "array.copy("
            });
            emit_expr(value, program, output);
            if let Some((start, end)) = range {
                output.push_str(", ");
                emit_expr(start, program, output);
                output.push_str(", ");
                emit_expr(end, program, output);
            }
            if let ExprKind::ArrayAppend { item, .. } = &expr.kind {
                output.push_str(", ");
                emit_expr(item, program, output);
            }
            output.push(')');
        }
        ExprKind::ArrayReserve {
            array,
            total,
            element_width,
        } => {
            write!(output, "array.reserve<width={element_width}>(").unwrap();
            emit_expr(array, program, output);
            output.push_str(", ");
            emit_expr(total, program, output);
            output.push(')');
        }
        ExprKind::ArrayAllocate {
            length,
            element_width,
        } => {
            write!(output, "array.allocate-elements width={element_width}(").unwrap();
            emit_expr(length, program, output);
            output.push(')');
        }
        ExprKind::ArrayReleaseOwner { value } => {
            output.push_str("array.release-owner-last(");
            emit_expr(value, program, output);
            output.push(')');
        }

        ExprKind::Let {
            name, value, body, ..
        } => {
            write!(output, "match-bind {name} = ").unwrap();
            emit_expr(value, program, output);
            output.push_str(" in ");
            emit_expr(body, program, output);
        }
        ExprKind::Conditional {
            condition,
            then_value,
            else_value,
            syntax,
        } => {
            output.push_str(match syntax {
                crate::source::SelectionSyntax::If => "if-value ",
                crate::source::SelectionSyntax::Match => "match-select ",
            });
            emit_expr(condition, program, output);
            output.push_str(" then ");
            emit_expr(then_value, program, output);
            output.push_str(" else ");
            emit_expr(else_value, program, output);
        }
        ExprKind::Constant { id, value } => {
            write!(
                output,
                "const %{}@{} => ",
                program.constant_definitions[*id].name, id
            )
            .unwrap();
            emit_expr(value, program, output);
        }
        ExprKind::ArrayCapacity { value } => {
            output.push_str("array.capacity(");
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::ArrayLength { value } => {
            output.push_str("array_len(");
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::StringConcat { left, right } => {
            output.push_str("string.concat.allocate-copy(");
            emit_expr(left, program, output);
            output.push_str(", ");
            emit_expr(right, program, output);
            output.push(')');
        }
        ExprKind::MonotonicNs => output.push_str("time.monotonic_ns()"),
        ExprKind::ArgumentCount => output.push_str("arguments.count()"),
        ExprKind::ArgumentGet { index } => {
            output.push_str("arguments.get(");
            emit_expr(index, program, output);
            output.push(')');
        }
        ExprKind::DatabaseRun { request } => {
            output.push_str("db.run(");
            emit_expr(request, program, output);
            output.push(')');
        }
        ExprKind::FfiCall {
            operation,
            arguments,
        } => {
            write!(output, "ffi.{}(", operation.name()).unwrap();
            emit_arguments(arguments, program, output);
            write!(output, "):{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Task {
            operation,
            arguments,
        } => {
            write!(output, "task.{}(", operation.name()).unwrap();
            emit_arguments(arguments, program, output);
            write!(output, "):{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Tcp {
            operation,
            arguments,
        } => {
            write!(output, "tcp.{}(", operation.name()).unwrap();
            emit_arguments(arguments, program, output);
            write!(output, "):{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::ProcessRun { request } => {
            output.push_str("process.run(");
            emit_expr(request, program, output);
            output.push(')');
        }
        ExprKind::FileReadText { name, max_bytes } => {
            output.push_str("file.read_text.utf8(");
            emit_expr(name, program, output);
            output.push_str(", ");
            emit_expr(max_bytes, program, output);
            output.push(')');
        }
        ExprKind::FileReadBytes { name, max_bytes } => {
            output.push_str("file.read_bytes(");
            emit_expr(name, program, output);
            output.push_str(", ");
            emit_expr(max_bytes, program, output);
            output.push(')');
        }
        ExprKind::ReadLine { max_bytes } => {
            output.push_str("input.read_line.utf8(");
            emit_expr(max_bytes, program, output);
            output.push(')');
        }
        ExprKind::StringByteAt { value, index } => {
            output.push_str("byte_at.string(");
            emit_expr(value, program, output);
            output.push_str(", ");
            emit_expr(index, program, output);
            output.push(')');
        }
        ExprKind::StringByteLength { value } => {
            output.push_str("byte_len.string(");
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
            output.push_str("from_utf8_bytes.string(");
            emit_expr(bytes, program, output);
            output.push_str(", ");
            emit_expr(start, program, output);
            output.push_str("..");
            emit_expr(end, program, output);
            output.push(')');
        }
        ExprKind::ConvertNumeric {
            mode,
            value,
            from,
            to,
            syntax,
        } => {
            let spelling = syntax.name();
            write!(
                output,
                "convert.{}.{}->{}[{spelling}](",
                mode.name(),
                from.name(),
                to.name()
            )
            .unwrap();
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::ConvertInteger {
            value,
            from,
            to,
            syntax,
        } => {
            let spelling = syntax.name();
            write!(
                output,
                "convert.checked.{}->{}[{spelling}](",
                from.name(),
                to.name()
            )
            .unwrap();
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::Boolean(value) => {
            write!(output, "{value}:bool").unwrap();
        }
        ExprKind::String(value) => {
            // 改行や制御文字をエスケープし、一つの観測行に収めます。
            write!(output, "{value:?}:string").unwrap();
        }
        ExprKind::Integer(value) => {
            write!(output, "{value}{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Float { text } => {
            write!(output, "{text}{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::BorrowFixed {
            id,
            name,
            path,
            length,
        } => {
            write!(output, "array.borrow-fixed(%{name}@{}", id.0).unwrap();
            for field in path {
                write!(output, ".{}", field.field_name).unwrap();
            }
            write!(output, ", {length})").unwrap();
        }
        ExprKind::Variable { id, name } => {
            write!(output, "%{name}@{}:{}", id.0, type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Construct {
            type_id,
            type_name,
            base,
            fields,
        } => {
            write!(output, "construct %{type_name}@{} {{", type_id.0).unwrap();
            if let Some(base) = base {
                output.push_str(" base = ");
                emit_expr(base, program, output);
                output.push_str(" [copy];");
            }
            for field in fields {
                write!(output, " field %{}@{} = ", field.name, field.id.0).unwrap();
                emit_expr(&field.value, program, output);
                match field.origin {
                    FieldValueOrigin::Generated { .. } => output.push_str(" [generated]"),
                    FieldValueOrigin::Explicit { .. } => output.push_str(" [explicit]"),
                    FieldValueOrigin::Default { .. } => output.push_str(" [default]"),
                }
                output.push(';');
            }
            output.push_str(" }");
        }
        ExprKind::FieldAccess {
            field_id,
            field_name,
            base,
            ..
        } => {
            output.push_str("field(");
            emit_expr(base, program, output);
            write!(
                output,
                ", %{field_name}@{}):{}",
                field_id.0,
                type_name(&expr.ty, program)
            )
            .unwrap();
        }
        ExprKind::Array(values) => {
            output.push_str("array[");
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push_str(", ");
                }
                emit_expr(value, program, output);
            }
            write!(output, "]:{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Index { base, index } => {
            output.push_str("index(");
            emit_expr(base, program, output);
            output.push_str(", ");
            emit_expr(index, program, output);
            write!(output, "):{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Call {
            function_id,
            function_name,
            arguments,
        } => {
            write!(output, "call %{function_name}@{}(", function_id.0).unwrap();
            emit_arguments(arguments, program, output);
            write!(output, "):{}", type_name(&expr.ty, program)).unwrap();
        }
        ExprKind::Unary { op, value } => {
            write!(
                output,
                "{}.{}(",
                unary_name(*op),
                type_name(&expr.ty, program)
            )
            .unwrap();
            emit_expr(value, program, output);
            output.push(')');
        }
        ExprKind::Logical { op, left, right } => {
            output.push_str(match op {
                super::LogicalOp::And => "and.short_circuit.bool(",
                super::LogicalOp::Or => "or.short_circuit.bool(",
            });
            emit_expr(left, program, output);
            output.push_str(", ");
            emit_expr(right, program, output);
            output.push(')');
        }
        ExprKind::Binary { op, left, right } => {
            let operation_type = if is_comparison(*op) {
                &left.ty
            } else {
                &expr.ty
            };

            write!(
                output,
                "{}.{}(",
                binary_name(*op),
                type_name(operation_type, program)
            )
            .unwrap();
            emit_expr(left, program, output);
            output.push_str(", ");
            emit_expr(right, program, output);
            output.push(')');
        }
    }
}

fn emit_arguments(arguments: &[Expr], program: &Program, output: &mut String) {
    for (index, argument) in arguments.iter().enumerate() {
        if index > 0 {
            output.push_str(", ");
        }
        emit_expr(argument, program, output);
    }
}

fn type_name(ty: &Type, program: &Program) -> String {
    match ty {
        Type::Bool => "bool".into(),
        Type::String => "string".into(),
        Type::Integer(integer) => integer.name().into(),
        Type::F32 => "f32".into(),
        Type::F64 => "f64".into(),
        Type::Named(id) => {
            let definition = &program.type_definitions[id.0];
            format!("%{}@{}", definition.name, id.0)
        }
        Type::DynamicArray { element } => format!("[{}]", type_name(element, program)),
        Type::Array { element, length } => {
            format!("[{}; {length}]", type_name(element, program))
        }
    }
}

fn unary_name(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Negate => "neg",
        UnaryOp::Not => "not",
        UnaryOp::BitNot => "bit_not",
    }
}

fn binary_name(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "add",
        BinaryOp::Subtract => "sub",
        BinaryOp::Multiply => "mul",
        BinaryOp::Divide => "div",
        BinaryOp::Remainder => "rem",
        BinaryOp::BitAnd => "bit_and",
        BinaryOp::BitOr => "bit_or",
        BinaryOp::BitXor => "bit_xor",
        BinaryOp::Wrapping(op) => op.name(),
        BinaryOp::ShiftLeft => "shl.checked",
        BinaryOp::ShiftRight => "shr",
        BinaryOp::Equal => "eq",
        BinaryOp::NotEqual => "ne",
        BinaryOp::Less => "lt",
        BinaryOp::LessEqual => "le",
        BinaryOp::Greater => "gt",
        BinaryOp::GreaterEqual => "ge",
    }
}

const fn is_comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}

#[cfg(test)]
mod tests {
    use crate::ast::{
        BinaryOp as AstBinaryOp, Expr as AstExpr, ExprKind as AstExprKind, Item as AstItem,
        Program as AstProgram, Stmt, StmtKind as AstStmtKind, TypeRef, TypeSpec,
    };
    use crate::ir::builder::build;
    use crate::source::Span;

    use super::emit;

    fn ast_expr(kind: AstExprKind) -> AstExpr {
        AstExpr {
            kind,
            span: Span::empty(0),
        }
    }

    fn ast_stmt(kind: AstStmtKind) -> Stmt {
        Stmt {
            kind,
            span: Span::empty(0),
        }
    }

    #[test]
    fn emits_resolved_types() {
        let ast = AstProgram {
            items: vec![
                AstItem::Statement(ast_stmt(AstStmtKind::Binding {
                    mutable: false,
                    name: "x".into(),
                    type_spec: TypeSpec::Explicit(TypeRef {
                        kind: crate::ast::TypeRefKind::Named("f32".into()),
                        span: Span::empty(0),
                    }),
                    value: ast_expr(AstExprKind::Binary {
                        op: AstBinaryOp::Add,
                        left: Box::new(ast_expr(AstExprKind::Float {
                            text: "0.1".into(),
                            explicit_type: None,
                        })),
                        right: Box::new(ast_expr(AstExprKind::Float {
                            text: "0.2".into(),
                            explicit_type: None,
                        })),
                    }),
                })),
                AstItem::Statement(ast_stmt(AstStmtKind::Print {
                    value: ast_expr(AstExprKind::Variable("x".into())),
                })),
            ],
        };

        let text = emit(&build(&ast).unwrap());
        assert_eq!(
            text,
            concat!(
                "; Cerune IR v0.2\n",
                "; #N identifies one statement or expression in this compilation\n\n",
                "#0 %x@0: f32 = #1 add.f32(#2 0.1f32, #3 0.2f32)\n",
                "#4 print.f32 #5 %x@0:f32\n",
            )
        );
    }
}
