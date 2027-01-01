//! 定数関数の一命令がレコードの作成・コピーで扱うフィールド数を調べます。
use super::{Activation, ArrayAccess, BytecodeProgram, InstructionKind, IntegerType, Type, Value};

// 配列や文字列のコピーでは参照を共有するので、そのフィールドを 1 個と数えます。
// レコードを直接持つフィールドは、その中のフィールドも一緒にコピーします。
fn width(value: &Value) -> usize {
    let Value::Aggregate { fields, .. } = value else {
        return 0;
    };
    fields
        .iter()
        .fold(fields.len(), |n, field| n.saturating_add(width(field)))
}

pub(super) fn count(
    program: &BytecodeProgram,
    instruction: &InstructionKind,
    current: &Activation<'_>,
) -> usize {
    match (instruction, current.buffers.stack.as_slice()) {
        // ベースの値を引き継ぐ場合も、出力には宣言された全フィールドを並べます。
        (InstructionKind::Construct { type_id, .. }, _) => program
            .type_definitions
            .get(*type_id)
            .map_or(0, |definition| definition.fields.len()),
        (InstructionKind::Load(slot), _) => current
            .buffers
            .slots
            .get(*slot)
            .and_then(Option::as_ref)
            .map_or(0, width),
        (
            InstructionKind::Index {
                element: Type::Named(id),
                length,
            },
            [
                ..,
                Value::Array {
                    element: Type::Named(actual),
                    values,
                },
                Value::Integer(i, IntegerType::I64),
            ],
        ) if id == actual && *length == values.len() => usize::try_from(*i as i64)
            .ok()
            .and_then(|index| values.get(index))
            .map_or(0, width),
        (
            InstructionKind::ArrayAssign { path, .. },
            [.., replacement @ Value::Aggregate { type_id, .. }],
        ) => {
            // 同じ行の各要素と置換値は同じ型です。配列の更新要素数と同様に、
            // 行を単独で所有している場合も行全体をコピーする分を数えます。
            match path.last() {
                Some(ArrayAccess {
                    element: Type::Named(id),
                    length: Some(length),
                }) if id == type_id => length.saturating_mul(width(replacement)),
                _ => 0,
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile_to_bytecode;
    use crate::vm::{
        CONSTANT_RECORD_FIELD_LIMIT, ConstantSteps, VmErrorKind, evaluate_constant_with_limit,
        execute_function_counted, run,
    };

    #[test]
    fn nested_rows_reach_the_field_limit_before_the_array_update_limit() {
        // Item の 2 欄と pos の 2 欄をコピーし、history は配列への参照を共有します。
        // 初期化で 99 × 4、各更新で (1 + 99) × 4、最後の読み出しで 4 を数えます。
        let items = vec!["item"; 99].join(",");
        let source = format!(
            "type Point {{ x: i64, y: i64 }}
             type Item {{ pos: Point, history: [Point; 1] }}
             fn start() -> i64 {{
                 return update(Item {{ pos: Point {{ x: 7, y: 8 }},
                                       history: [Point {{ x: 1, y: 2 }}] }}, 249);
             }}
             fn update(item: Item, n: i64) -> i64 {{
                 mut rows: [Item; 99] = [{items}];
                 mut i: i64 = 0;
                 while i < n {{ rows[0] = rows[1]; i = i + 1; }}
                 return rows[0].pos.x;
             }}
             print(start());"
        );
        let program = compile_to_bytecode(&source).unwrap();
        let (value, _) = evaluate_constant_with_limit(&program, 100_000).unwrap();
        assert!(matches!(value, Value::Integer(7, IntegerType::I64)));

        let program = compile_to_bytecode(&source.replace("249", "250")).unwrap();
        let error = evaluate_constant_with_limit(&program, 100_000).unwrap_err();
        assert!(error.record_field_limit && !error.array_update_limit && error.cause.is_none());
        assert_eq!(error.source_function_id, 1);
        assert_eq!(error.call_sites.len(), 1);
        assert!(matches!(
            program.functions[error.function_id].instructions[error.instruction_index].kind,
            InstructionKind::ArrayAssign { .. }
        ));
        let stopped = evaluate_constant_with_limit(&program, error.steps).unwrap_err();
        assert!(!stopped.record_field_limit && stopped.cause.is_none());
        assert_eq!(stopped.instruction_index, error.instruction_index);
        assert_eq!(run(&program).unwrap(), "7\n");

        let invalid = source.replace(
            "return rows[0].pos.x;",
            "last: Item = rows[0]; return rows[99].pos.x;",
        );
        let program = compile_to_bytecode(&invalid).unwrap();
        let error = evaluate_constant_with_limit(&program, 100_000).unwrap_err();
        assert!(!error.record_field_limit);
        assert_eq!(
            error.cause.unwrap().kind(),
            VmErrorKind::ArrayIndexOutOfBounds {
                index: 99,
                length: 99
            }
        );
    }

    #[test]
    fn helper_constructs_count_inherited_fields() {
        let program = compile_to_bytecode(
            "type Pair { x: i64, y: i64 }
             fn start() -> i64 { return choose(); }
             fn choose() -> i64 {
                 return if true { Pair { ..Pair { x: 1, y: 2 }, x: 7 }.y } else { 0 };
             }",
        )
        .unwrap();
        // 最初に x と y を作り、更新時に新しい x と引き継いだ y を配置します。
        let mut steps = ConstantSteps {
            limit: 1_000,
            record_fields: CONSTANT_RECORD_FIELD_LIMIT - 3,
            remaining_result_bytes: Some(0),
            remaining_concat_bytes: Some(0),
            ..Default::default()
        };
        let (value, _) = execute_function_counted(&program, 0, vec![], None, &mut steps).unwrap();
        assert!(value.is_none());
        assert_eq!(steps.record_fields, CONSTANT_RECORD_FIELD_LIMIT + 1);
        let (id, pc) = steps.stopped.unwrap();
        assert!(program.functions[id].lowering.is_some());
        assert!(matches!(
            program.functions[id].instructions[pc].kind,
            InstructionKind::Construct { has_base: true, .. }
        ));
    }

    #[test]
    fn extracting_a_field_preserves_the_source_and_reports_invalid_ids() {
        let mut program = compile_to_bytecode(
            "type Pair { x: i64, y: i64 }
             p: Pair = Pair { x: 1, y: 2 }; print(p.x); print(p.y); print(p.x);",
        )
        .unwrap();
        assert_eq!(run(&program).unwrap(), "1\n2\n1\n");
        let pc = program
            .instructions
            .iter()
            .position(|i| matches!(i.kind, InstructionKind::FieldGet { .. }))
            .unwrap();
        program.instructions[pc].kind = InstructionKind::FieldGet {
            type_id: 0,
            field_id: usize::MAX,
        };
        let error = run(&program).unwrap_err();
        assert_eq!(error.instruction_index(), pc);
        assert_eq!(
            error.kind(),
            VmErrorKind::InvalidField {
                type_id: 0,
                field_id: usize::MAX
            }
        );
    }
}
