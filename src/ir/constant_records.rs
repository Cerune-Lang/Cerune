//! 定数関数の値を保存するときに展開する配列要素とフィールドを数えます。
use super::{Type, TypeDefinition, TypeId};
use std::collections::HashMap;

const MAX_ITEMS: usize = 100_000;
const MAX_DEPTH: usize = 128;
const ARRAY_LIMIT: &str = "const fn array exceeds 100000 elements including nested arrays";
const VALUE_LIMIT: &str = "const fn value exceeds 100000 fields and array elements";
const DEPTH_LIMIT: &str = "const fn value exceeds type depth 128";

/// `[[i64; 3]; 2]` は行が 2 個と整数が 6 個で、合計 8 個です。
/// この配列をレコードのフィールドに置くと、そのフィールドも 1 個に数えます。
pub(super) fn check(ty: &Type, types: &[TypeDefinition]) -> Result<(), &'static str> {
    measure(ty, types, 0, &mut HashMap::new()).map(|_| ())
}

#[derive(Clone, Copy)]
struct Size {
    items: usize,
    levels: usize,
}

// 同じ型が複数のフィールドに現れるときは、計算済みの個数と深さを各位置で使います。
// 計算中の型を None として登録し、フィールドからその型に戻る循環を検出します。
fn measure(
    ty: &Type,
    types: &[TypeDefinition],
    depth: usize,
    records: &mut HashMap<TypeId, Option<Size>>,
) -> Result<Size, &'static str> {
    if depth >= MAX_DEPTH {
        return Err(DEPTH_LIMIT);
    }
    let mut size = Size {
        items: 0,
        levels: 1,
    };
    match ty {
        Type::Bool | Type::Integer(_) | Type::F32 | Type::F64 | Type::String => {}
        Type::DynamicArray { .. } => return Err("const fn requires fixed arrays"),
        Type::Array { element, length } => {
            if *length == 0 {
                return Err("array length must be greater than zero");
            }
            let child = measure(element, types, depth + 1, records)?;
            size.items = length.saturating_mul(1 + child.items);
            size.levels += child.levels;
            if size.items > MAX_ITEMS {
                return Err(if records.is_empty() {
                    ARRAY_LIMIT
                } else {
                    VALUE_LIMIT
                });
            }
        }
        Type::Named(id) => {
            if let Some(&entry) = records.get(id) {
                let known = entry.ok_or("cyclic record type in const fn")?;
                if depth + known.levels > MAX_DEPTH {
                    return Err(DEPTH_LIMIT);
                }
                return Ok(known);
            }
            let record = types
                .get(id.0)
                .filter(|record| record.id == *id)
                .ok_or("unknown record type in const fn")?;
            // 列挙値にもタグと全候補のペイロードを格納します。
            // 非選択のフィールドも初期値を持つので、宣言順に全て数えます。
            if crate::ast::is_tuple_type(&record.name) {
                return Err("const fn does not support tuples");
            }
            records.insert(*id, None);
            for field in &record.fields {
                let child = measure(&field.ty, types, depth + 1, records)?;
                size.items += 1 + child.items;
                if size.items > MAX_ITEMS {
                    return Err(VALUE_LIMIT);
                }
                size.levels = size.levels.max(1 + child.levels);
            }
            records.insert(*id, Some(size));
        }
    }
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{FieldDefinition, FieldId};
    use crate::source::Span;

    fn array(element: Type, length: usize) -> Type {
        Type::Array {
            element: Box::new(element),
            length,
        }
    }

    fn record(id: usize, fields: Vec<Type>) -> TypeDefinition {
        TypeDefinition {
            generic_origin: None,
            variants: None,
            id: TypeId(id),
            name: format!("R{id}"),
            span: Span::empty(0),
            fields: fields
                .into_iter()
                .enumerate()
                .map(|(i, ty)| FieldDefinition {
                    id: FieldId(i),
                    name: format!("f{i}"),
                    ty,
                    default: None,
                    span: Span::empty(0),
                })
                .collect(),
        }
    }

    #[test]
    fn nested_arrays_keep_their_original_count_and_diagnostic() {
        let rows = |n| array(array(Type::Bool, 1), n);
        assert_eq!(check(&rows(50_000), &[]), Ok(()));
        assert_eq!(check(&rows(50_001), &[]), Err(ARRAY_LIMIT));
        assert_eq!(check(&rows(usize::MAX), &[]), Err(ARRAY_LIMIT));
        let deep = (1..MAX_DEPTH).fold(Type::Bool, |ty, _| array(ty, 1));
        assert_eq!(check(&deep, &[]), Ok(()));
        assert_eq!(check(&array(deep, 1), &[]), Err(DEPTH_LIMIT));
    }

    #[test]
    fn shared_records_count_each_field_and_array_element() {
        // 1 組に 2 フィールドと 2 × 3 個の子フィールドがあります。
        // 配列の要素も含めると 1 組は 9 個で、配列を持つフィールドを加えると
        // 1 + 11,111 × 9 = 100,000 個です。
        let pairs = array(Type::Named(TypeId(1)), 11_111);
        let mut types = [
            record(0, vec![pairs.clone()]),
            record(1, vec![Type::Named(TypeId(2)), Type::Named(TypeId(2))]),
            record(2, vec![Type::String, Type::F32, Type::F64]),
        ];
        let root = Type::Named(TypeId(0));
        assert_eq!(check(&root, &types), Ok(()));
        types[0] = record(0, vec![pairs, Type::Bool]);
        assert_eq!(check(&root, &types), Err(VALUE_LIMIT));
    }

    #[test]
    fn arrays_check_the_tag_and_inactive_fields_of_an_enum() {
        let ty = Type::Named(TypeId(0));
        let mut choice = record(
            0,
            vec![Type::Integer(crate::types::IntegerType::I64), Type::Bool],
        );
        choice.variants = Some(vec!["Some".into(), "None".into()]);
        let types = std::slice::from_ref(&choice);
        assert_eq!(check(&array(ty.clone(), 33_333), types), Ok(()));
        assert_eq!(check(&array(ty.clone(), 33_334), types), Err(VALUE_LIMIT));
        choice.fields[1].ty = Type::DynamicArray {
            element: Box::new(Type::Bool),
        };
        assert_eq!(check(&ty, &[choice]), Err("const fn requires fixed arrays"));
    }

    #[test]
    fn invalid_records_are_rejected_even_inside_an_array() {
        let root = array(Type::Named(TypeId(0)), 1);
        assert!(check(&root, &[]).is_err());
        assert!(check(&root, &[record(1, vec![])]).is_err());
        let parent = record(0, vec![Type::Named(TypeId(1))]);
        let mut types = [
            parent,
            record(1, vec![Type::Integer(crate::types::IntegerType::I64)]),
        ];
        types[1].name = "$tuple_0".into();
        assert_eq!(
            check(&root, &types),
            Err("const fn does not support tuples")
        );
        types[1] = record(1, vec![root.clone()]);
        assert_eq!(check(&root, &types), Err("cyclic record type in const fn"));
    }

    #[test]
    fn a_cached_record_still_counts_towards_the_depth_of_its_next_use() {
        let child = Type::Named(TypeId(1));
        let deep = (0..MAX_DEPTH - 3).fold(child.clone(), |ty, _| array(ty, 1));
        let types = [
            record(0, vec![child, deep]),
            record(1, vec![array(Type::String, 1)]),
        ];
        assert_eq!(check(&Type::Named(TypeId(0)), &types), Err(DEPTH_LIMIT));
    }
}
