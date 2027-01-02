pub fn all() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    STRINGS.iter().chain(NUMBERS)
}

const NUMBERS: &[(&str, &str)] = &[
    (
        include_str!("../../examples/point_path.ceru"),
        "(10, 20)\n(15, 22)\ntrue\n",
    ),
    (
        include_str!("../../examples/tuple_bindings.ceru"),
        "(12, 51)\n[49, 50, 51]\n",
    ),
    (
        include_str!("../../examples/value_selection.ceru"),
        "divide\n3\n2\n0\n17\n",
    ),
    (
        include_str!("../../examples/ordered_lookup.ceru"),
        "(1, 4)\n15\n(4, 4)\n(0, 2)\n",
    ),
    (
        include_str!("../../examples/packet_fifo.ceru"),
        "(\"full\", 9)\n(7, 2)\n(8, 1)\n(9, 3)\n",
    ),
    (
        include_str!("../../examples/task_deque.ceru"),
        "(\"cancel\", 20)\n(\"run\", 90)\n(\"run\", 10)\n(\"run\", 30)\n",
    ),
    (
        include_str!("../../examples/reachable_blocks.ceru"),
        "0\n1\n2\n5\n4\n3\n6\n7\n(\"unreachable\", 8)\n",
    ),
    (include_str!("../../examples/block_arena.ceru"), "0\n1\n2\n"),
    (include_str!("../../examples/thresholds.ceru"), "4\n2\n"),
    (include_str!("../../examples/count_matching.ceru"), "4\n2\n"),
    (
        include_str!("../../examples/generic_constraints.ceru"),
        "100\n1\n1.5\n0.25\n",
    ),
];

pub const STRINGS: &[(&str, &str)] = &[
    (
        include_str!("../../examples/visit_lines.ceru"),
        concat!(
            "add\n\nload\n",
            "(\"ops.txt\", 1, \"add\")\n",
            "(\"ops.txt\", 2, \"\")\n",
            "(\"ops.txt\", 3, \"load\")\n",
        ),
    ),
    (
        include_str!("../../examples/matching_rows.ceru"),
        "[1, 3, 4]\n-港 08:30\n+港 08:45\n+空港 09:30\n[1, 2]\n[]\n",
    ),
    (
        include_str!("../../examples/symbol_order.ceru"),
        concat!(
            "(1, \"add\", 7)\n",
            "(4, \"add\", 12)\n",
            "(3, \"append\", 11)\n",
            "(0, \"size\", 3)\n",
            "(2, \"size\", 10)\n",
            "{name: \"size\", line: 3}\n",
        ),
    ),
    (
        r#"type Samples { data:[i64] }
        fn add(values:Samples)->Samples {
            return Samples{data:array_append(values.data,99)};
        }
        original: = Samples{data:array_copy([1,2])};
        next: = invoke(fn add,original);
        print(next.data); print(original.data);"#,
        "[1, 2, 99]\n[1, 2]\n",
    ),
    (
        r#"enum Reading { Value { n:u8 }, Missing }
        fn decode(p:(u8,bool))->Reading {
            (n,valid): = p;
            return if valid { Reading::Value{n:n} } else { Reading::Missing{} };
        }
        print(invoke(fn decode,(255,true)));
        print(invoke(fn decode,(0,false)));"#,
        "Value{n: 255}\nMissing{}\n",
    ),
    (
        include_str!("../../examples/lookup_binding.ceru"),
        "Some{value: (2, 30)}\nSome{value: (0, 10)}\nSome{value: (1, 30)}\nNone{}\n",
    ),
    (
        include_str!("../../examples/modules/checks.ceru"),
        r#"Ok{value: 0.30000000000000004}
Err{error: Condition{}}
Err{error: OutsideTolerance{}}
Ok{value: "青"}
"#,
    ),
    (
        r#"fn join(a: string, b: string) -> string { print(4); return concat(a, b); }
fn drop_tail(a: string, b: string) -> string { print(99); return a; }
fn select(which: bool) -> fn(string, string) -> string {
    print(1);
    if which { return fn join; }
    return fn drop_tail;
}
fn step(n: i64, s: string) -> string { print(n); return concat(s, "!"); }
fn display(s: string) -> void { print(s); }
out: = invoke(select(true), step(2, "日\0"), step(3, "本"));
invoke(fn display, out);"#,
        "1\n2\n3\n4\n日\0!本!\n",
    ),
    (
        include_str!("../../examples/generic_inference.ceru"),
        "空\n3\n3\n255\n",
    ),
    (
        include_str!("../../examples/generic_functions.ceru"),
        "型と長さ\n6\n9223372036854775809\n4\n日本語\n変更\n\0\r\n\n保存\ntrue\n8\n選択\n",
    ),
    (
        include_str!("../../examples/modules/total.ceru"),
        "skipped\nskipped\n7\n",
    ),
    (
        include_str!("../../examples/generic_evaluation_order.ceru"),
        "評価順\n配列\n添字\n2\n末尾\nfalse\ntrue\n",
    ),
    (
        r#"
        fn echo<T>(value: T) -> T { return value; }
        fn cast<T>(value: i64) -> T { return convert<T>(value); }
        print("types");
        print(echo::<i8>(-128)); print(echo::<u8>(255));
        print(echo::<i16>(-32768)); print(echo::<u16>(65535));
        print(echo::<i32>(-2147483648)); print(echo::<u32>(4294967295));
        print(echo::<i64>(-9223372036854775808)); print(echo::<u64>(18446744073709551615));
        print(echo::<f32>(1.5)); print(echo::<f64>(2.5)); print(echo::<bool>(true));
        print(cast::<u8>(42));
    "#,
        "types\n-128\n255\n-32768\n65535\n-2147483648\n4294967295\n-9223372036854775808\n18446744073709551615\n1.5\n2.5\ntrue\n42\n",
    ),
    (
        r#"import "std:bytes" as bytes;
import "std:option" as opt;

fn read(borrow data: [u8], at: i64) -> opt::Option<u64> {
    print(at);
    return bytes::read_le(borrow data, at, 1);
}

fn sum(borrow data: [u8]) -> opt::Option<u64> {
    b0: u64 = read(borrow data, 0)?;
    b1: u64 = read(borrow data, 1)?;
    b2: u64 = read(borrow data, 2)?;
    b3: u64 = read(borrow data, 3)?;
    b4: u64 = read(borrow data, 4)?;
    b5: u64 = read(borrow data, 5)?;
    b6: u64 = read(borrow data, 6)?;
    b7: u64 = read(borrow data, 7)?;
    return opt::Option::<u64>::Some { value: b0 + b1 + b2 + b3 + b4 + b5 + b6 + b7 };
}

packet: [u8] = array_copy([1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8]);
print(sum(borrow packet));
print(sum(borrow packet[0..3]));"#,
        "0\n1\n2\n3\n4\n5\n6\n7\nSome{value: 36}\n0\n1\n2\n3\nNone{}\n",
    ),
    (
        include_str!("../../examples/modules/port.ceru"),
        "8080\ninvalid decimal\noutside 1..65535\noutside 1..65535\n443\n",
    ),
    (
        r#"
        import "std:option" as a;
        import "std:option" as b;
        fn get(n:i64)->a::Option<i64>{
            print(n);
            if n<0 {return a::Option::<i64>::None {};}
            return a::Option::<i64>::Some {value:n};
        }
        fn add(x:i64,y:i64)->b::Option<i64>{
            mut left:i64=get(x)?;
            right:i64=get(y)?;
            left=left+right;
            print("added");
            return b::Option::<i64>::Some {value:left};
        }
        fn example(x:i64,y:i64)->void{
            match add(x,y) {
                a::Option::<i64>::Some {value:n}=>{print(n);},
                b::Option::<i64>::None {}=>{print("none");},
            }
        }
        example(-1,9); example(3,-2); example(4,5);
        "#,
        "-1\nnone\n3\n-2\nnone\n4\n5\nadded\n9\n",
    ),
    (
        include_str!("../../examples/modules/option_result.ceru"),
        "42\nempty\n",
    ),
    (
        r#"
        import "std:option" as opt;
        import "std:option" as other;
        import "std:result" as res;
        enum Fault { Empty, Bad { at: i64 } }
        fn wrap<T>(value: T) -> opt::Option<T> { return other::Option::<T>::Some {value: value}; }
        mut bytes: [u8] = array_copy([7u8, 9u8]);
        saved: res::Result<opt::Option<[u8]>, Fault> =
            res::Result::<opt::Option<[u8]>, Fault>::Ok { value: wrap::<[u8]>(bytes) };
        bytes[0] = 42u8;
        match saved {
            res::Result::<opt::Option<[u8]>, Fault>::Ok { value: inner } => {
                match inner {
                    other::Option::<[u8]>::Some { value: data } => { print(data); },
                    other::Option::<[u8]>::None {} => { print("none"); },
                }
            },
            res::Result::<opt::Option<[u8]>, Fault>::Err { error: why } => { print(why); },
        }
        print(bytes);
    "#,
        "[7, 9]\n[42, 9]\n",
    ),
    (
        include_str!("../../examples/runtime_conversion.ceru"),
        "integer-conversion-out-of-range\n0\n255\ninteger-conversion-out-of-range\ncontinued\n",
    ),
    (
        include_str!("../../examples/runtime_conditions.ceru"),
        "0\n8\n4\n2\n8\n4\ndivision-by-zero\ncontinued\n",
    ),
    (
        include_str!("../../examples/runtime_capture.ceru"),
        "4\ndivision-by-zero\ncontinued\n",
    ),
    (
        r#"import "std:runtime" as rt;
fn tiny(n:i8)->i8 { print("tiny"); return 8i8 / n; }
fn later()->i8 { print("later"); return 1i8; }
fn choose(a:i8, b:i8)->u64 { print("choose"); return 18446744073709551615u64; }
fn packet(n:i8)->u64 {
    mut code: i8 = n;
    if n == 0 { code = tiny(n); } else { print(tiny(n)); }
    value: u64 = choose(code, later());
    return value;
}
fn report(n:i8)->void {
    match rt::attempt::<u64>(packet(n)) {
        rt::result::Result::<u64,rt::Stop>::Ok {value:v} => { print(v); },
        rt::result::Result::<u64,rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
report(0); print(packet(2)); report(2);"#,
        "tiny\ndivision-by-zero\ntiny\n4\nlater\nchoose\n18446744073709551615\ntiny\n4\nlater\nchoose\n18446744073709551615\n",
    ),
    (
        include_str!("../../examples/runtime_float.ceru"),
        "42\nconversion-inexact\nconversion-negative-zero\nconversion-not-finite\nconversion-out-of-range\n255\n0.5\nconversion-nan\nconversion-inexact\ncontinued\n",
    ),
    (
        include_str!("../../examples/runtime_arithmetic.ceru"),
        "20\ninteger-overflow\ninteger-overflow\n18446744073709551615\ninvalid-shift-count\n16\n",
    ),
    (
        include_str!("../../examples/generic_pairs.ceru"),
        "海\n空\n3\n5\n9\n",
    ),
];
