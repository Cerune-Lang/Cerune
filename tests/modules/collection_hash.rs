use super::{
    check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{ir_executor, modules};

fn replay(source: &str, expected: &str) {
    check_saved(&modules::from_source(source).unwrap(), expected, 12);
}

#[test]
fn declared_symbols_and_references_preserve_source_order() {
    replay(
        include_str!("../../examples/symbol_index.ceru"),
        include_str!("../fixtures/dynamic-arrays/symbol-index.stdout"),
    );
}

#[test]
fn the_first_vacancy_can_follow_a_collision_at_the_last_slot() {
    let source = r#"import "std:collections" as col;
import "std:collections::hash" as hash;
import "std:result" as res;
fn last(n:i64)->u64 { print("hash"); return 18446744073709551615u64; }
fn eq(x:i64,y:i64)->bool { print((x,y)); return x==y; }
fn project(x:i64)->i64 { print(x); return x % 10; }
fn main()->void {
    data: = [12,17,22,13,42];
    ops: = hash::keys(fn last,fn eq);
    res::Result::<hash::HashMap<i64,i64>,col::InsertError>::Ok { value: d } = hash::try_index_by(borrow data[0..3],fn project,ops,2) else {return;};
    print(d.keys.slots);
    print(d.keys.items);
    print(d.values);
    print(hash::get(borrow d, 7));
    print(hash::get(borrow d, 1));
    print(hash::try_index_by(borrow data,fn project,ops,2));
}"#;
    let build = "12\n(2, 2)\nhash\n17\n(7, 7)\nhash\n(2, 7)\n22\n(2, 2)\nhash\n(2, 2)\n";
    let expected = format!(
        "{build}[1, -1, -1, 0]\n[2, 7]\n[22, 17]\n\
         hash\n(2, 7)\n(7, 7)\nSome{{value: 17}}\nhash\n(2, 1)\n(7, 1)\nNone{{}}\n\
         {build}13\n(3, 3)\nhash\n(2, 3)\n(7, 3)\nErr{{error: Full{{}}}}\n"
    );
    replay(source, &expected);
    let ir = cerune_lang::compile_to_ir(source).unwrap();
    let (result, trace) = ir_executor::run_with_trace(&ir, 50000);
    assert_eq!(trace.incomplete(), None);
    assert_eq!(result.unwrap(), expected);
}

#[test]
fn registration_checks_the_limit_then_the_key_then_the_slot() {
    let source = r#"import "std:collections" as col;
import "std:collections::hash" as hash;
import "std:result" as res;
fn h(n:i64)->u64 { print(100); return 0u64; }
fn eq(x:i64,y:i64)->bool { print(200); return x==y; }
fn k(n:i64)->i64 { print(n); return n; }
fn main()->void {
    ops: = hash::keys(fn h,fn eq);
    data: = [7,1];
    print(hash::try_index_by(borrow data,fn k,ops,-1));
    print(hash::try_collect(borrow data,ops,-1));
    print(hash::try_index_by(borrow data,fn k,ops,0));
    print(hash::try_collect(borrow data,ops,0));
    res::Result::<hash::HashMap<i64,i64>,col::InsertError>::Ok {value:d} = hash::try_index_by(borrow data[2..2],fn k,ops,9223372036854775807) else{return;};
    print(hash::get(borrow d,3));
    res::Result::<hash::HashSet<i64>,col::InsertError>::Ok {value:s} = hash::try_collect(borrow data[0..0],ops,0) else{return;};
    print(hash::contains(borrow s,1));
    print(hash::try_collect(borrow data,ops,1));
}"#;
    replay(
        source,
        concat!(
            "Err{error: InvalidLimit{}}\nErr{error: InvalidLimit{}}\n",
            "7\n200\nErr{error: Full{}}\n200\nErr{error: Full{}}\nNone{}\nfalse\n",
            "200\n100\n200\n100\n200\nErr{error: Full{}}\n",
        ),
    );
}

#[test]
fn signed_zero_keeps_the_first_key_and_nan_fails_the_self_check() {
    let source = r#"import "std:collections" as col;
import "std:collections::hash" as hash;
import "std:result" as res;
fn zero(x:f64)->u64 {return 0u64;}
fn same(x:f64,y:f64)->bool{return x==y;}
fn id(n:f64)->f64{return n;}
fn main()->void {
    data: = [-0.0,0.0,0.0/0.0];
    ops: = hash::keys(fn zero,fn same);
    res::Result::<hash::HashMap<f64,f64>,col::InsertError>::Ok {value:d} = hash::try_index_by(borrow data[0..2],fn id,ops,1) else{return;};
    print(d.keys.items);
    print(hash::get(borrow d,-0.0));
    print(hash::try_index_by(borrow data,fn id,ops,1));
    print(hash::try_collect(borrow data,ops,2));
}"#;
    replay(
        source,
        "[-0]\nSome{value: 0}\nErr{error: InvalidKey{}}\nErr{error: InvalidKey{}}\n",
    );
}

#[test]
fn captured_rules_travel_with_the_table_and_control_lookup() {
    let source = r#"import "std:collections" as col;
import "std:collections::hash" as hash;
import "std:result" as res;
fn id(n:u64)->u64{return n;}
fn rules(unit:u64)->hash::KeyOps<u64>{
    return hash::keys(fn [unit:u64](a:u64)->u64 {return a%unit;},fn [unit:u64](a:u64,b:u64)->bool{return a%unit==b%unit;});
}
fn main()->void{
    rows:[u64;4] = [11,12,21,31];
    res::Result::<hash::HashMap<u64,u64>,col::InsertError>::Ok { value:index } = hash::try_index_by(borrow rows,fn id,rules(10u64),2) else{return;};
    print((index.keys.items[0],index.values[0]));
    print(hash::get(borrow index,51u64));
    print(hash::position(borrow index.keys,2u64));
    res::Result::<hash::HashSet<u64>,col::InsertError>::Ok {value:seen} = hash::try_collect(borrow rows,rules(10u64),2) else{return;};
    print(seen.items);
    print(hash::contains(borrow seen,42u64));
}"#;
    replay(
        source,
        "(11, 31)\nSome{value: 31}\nSome{value: 1}\n[11, 12]\ntrue\n",
    );
}

#[test]
fn string_keys_use_every_byte_including_nul_and_keep_distinct_spellings() {
    let source = r#"import "std:collections" as col;
import "std:collections::hash" as hash;
import "std:result" as res;
fn main()->void{
    rows: = ["", "日本", "é", "é", "a\0b", "a", "日本"];
    ops: = hash::string_keys();
    print(invoke(ops.hash, "hello"));
    res::Result::<hash::HashSet<string>,col::InsertError>::Ok {value:s} = hash::try_collect(borrow rows,ops,9223372036854775807) else{return;};
    print(array_len(s.items));
    for (n:string in borrow rows) { print(hash::position(borrow s,n)); }
    print(hash::position(borrow s, "a\0"));
}"#;
    replay(
        source,
        concat!(
            "1335831723\n6\nSome{value: 0}\nSome{value: 1}\nSome{value: 2}\nSome{value: 3}\n",
            "Some{value: 4}\nSome{value: 5}\nSome{value: 1}\nNone{}\n",
        ),
    );
}

#[test]
fn input_and_returned_nested_arrays_own_their_values() {
    replay(
        include_str!("../fixtures/dynamic-arrays/hash-records.ceru"),
        include_str!("../fixtures/dynamic-arrays/hash-records.stdout"),
    );
}

#[test]
fn hand_built_tables_have_bounded_probes_and_checked_row_numbers() {
    let source = r#"import "std:collections::hash" as hash;
fn main()->void {
    ops: = hash::string_keys();
    broken: = hash::HashSet::<string>{ops:ops,items:array_copy(["a"]),slots:array_copy([0,0])};
    print(hash::contains(borrow broken,"b"));
    wrong: = hash::HashSet::<string>{ops:ops,items:array_copy(["a"]),slots:array_copy([99,-2])};
    print(hash::position(borrow wrong,"a"));
    short: = hash::HashMap::<string,i64>{keys:broken,values:array_empty::<i64>()};
    print(hash::is_valid_set(borrow broken));
    print(hash::is_valid_set(borrow wrong));
    print(hash::is_valid_map(borrow short));
    print(hash::get(borrow short,"a"));
}"#;
    check_output(
        &cerune_lang::compile_to_ir(source).unwrap(),
        "false\nNone{}\nfalse\nfalse\nfalse\nNone{}\n",
    );
}

#[test]
fn validation_detects_equal_keys_at_different_hashes() {
    let source = r#"import "std:collections::hash" as hash;
        fn key(n:u64)->u64 { return n; }
        fn same(a:u64,b:u64)->bool {return a%2u64==b%2u64;}
        index: = hash::HashSet::<u64> {
            ops:hash::keys(fn key,fn same), items:array_copy([1u64,3u64]),
            slots:array_copy([-1,0,-1,1])
        };
        print(hash::is_valid_set(borrow index));"#;
    replay(source, "false\n");
}

#[test]
fn the_first_callback_stop_keeps_its_caller_output_and_site() {
    let source = r#"import "std:collections::hash" as hash;
fn h(n:i64)->u64 { print(n); return 0u64; }
fn eq(x:i64,y:i64)->bool { if x != y {print(55); return 5 / (x - 2) == 0;} return true; }
rows: = [2,4,8];
print(hash::try_collect(borrow rows,hash::keys(fn h,fn eq),2));"#;
    let module = modules::from_source(source).unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "division-by-zero",
        "5 / (x - 2)",
        "2\n4\n55\n",
    );
}
