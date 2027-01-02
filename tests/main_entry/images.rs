use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

#[allow(dead_code)]
#[path = "../support/constant_cases.rs"]
mod constant_cases;
#[path = "../support/generic_cases.rs"]
mod generic_cases;
use constant_cases::{PACKET_LABELS, PACKET_OFFSETS, PACKET_RECORD, PACKET_SIZES, PACKET_STATUS};

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cerune"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn cli_and_library_share_images_and_replay_without_the_source_file() {
    const SUM: &str = include_str!("../../experiments/images/triangular.ceru");
    // The failing expression itself has a NodeId above the old limit.
    let late_stop = format!("{}print(1 / 0);", "print(1);".repeat(32));
    let prior_output = "1\n".repeat(32);
    let wide_stop = format!("{}print(1 / 0);", "print(1);".repeat(65));
    let wide_output = "1\n".repeat(65);
    // The entry fits the user allowance. The bundled module takes the total
    // above 32 KiB even when this enum already requires ordered nodes.
    let source = r#"import "std:option" as opt;
        enum E { Data { items: [u8] }, Missing }
        x:=E::Data{items:array_copy_range([0u8],0,0)};
        print(7);print(match x{E::Data{items:b}=>b[0],E::Missing{}=>1u8});"#;
    let extended = format!("{source}{}", " ".repeat(32 * 1024 - source.len()));
    let wide_index = format!(
        "a:[i64;128]=[{}7]; print(a[127]); print(a[128]); print(9);",
        "0,".repeat(127)
    );
    let cases = [
        (
            "mut a:[[[i64];1];1]=[[array_copy([2])]]; b:=a; a[0][0][0]=9; print(b);print(a);",
            true,
            "[[[2]]]\n[[[9]]]\n",
        ),
        (
            "const T:bool=[1,2]==[1,2]; const V:i64=if T {3} else {1/0};print(T);print(V);",
            true,
            "true\n3\n",
        ),
        (PACKET_SIZES.0, true, PACKET_SIZES.1),
        (PACKET_OFFSETS.0, true, PACKET_OFFSETS.1),
        (PACKET_LABELS.0, true, PACKET_LABELS.1),
        (PACKET_RECORD.0, true, PACKET_RECORD.1),
        (PACKET_STATUS.0, true, PACKET_STATUS.1),
        (wide_index.as_str(), false, "7\n"),
        (
            include_str!("../../examples/constants.ceru"),
            true,
            "128\n18446744073709551615\n9\nfalse\n15\n1.5\n2\n10\n10\n99\n定数\0\r\n\n",
        ),
        (
            r#"const READY:bool=true; const LABEL:string="look"; if READY {print(LABEL);} print(7/0);"#,
            false,
            "look\n",
        ),
        (
            "print(7);print(convert<f32>(16777217));print(9);",
            false,
            "7\n",
        ),
        (
            "print(round_ties_even<i32>(2.5));print(saturating_ceil<u8>(255.5));",
            true,
            "2\n255\n",
        ),
        (
            include_str!("../../examples/match_values.ceru"),
            true,
            "空\n空欄\n未登録\n[3, 4]\n[0, 18446744073709551615]\n",
        ),
        (
            include_str!("../../examples/array_length.ceru"),
            true,
            "集計\n4\n20\n4\n118\n20\n型と長さ\n2\n3\n2\n9\n2\n2\n2\n",
        ),
        (extended.as_str(), false, "7\n"),
        (
            r#"import "std:collections" as c;
            a:[i64;3]=[1,2,3]; print(c::get(borrow a[1..3],1));"#,
            true,
            "Some{value: 3}\n",
        ),
        (
            include_str!("../../examples/line_sizes.ceru"),
            true,
            "Some{value: (3, 3)}\nSome{value: (0, 3)}\nNone{}\n",
        ),
        (
            include_str!("../../examples/sample_window.ceru"),
            true,
            "59\n80\n0\n4294967295\n2\n12\n1\n64538327\n1478294467\n",
        ),
        (
            include_str!("../../experiments/images/packet.ceru"),
            true,
            "0\n6\n",
        ),
        (
            "enum E{Data{items:[u8]},Missing} x:=E::Data{items:array_copy_range([0u8],0,0)};print(7);print(match x{E::Data{items:b}=>b[0],E::Missing{}=>1u8});",
            false,
            "7\n",
        ),
        (
            include_str!("../../experiments/images/section.ceru"),
            true,
            "true\nfalse\ntrue\n",
        ),
        (
            "fn row(n:i64)->[i64;1]{print(n);return [1/n];}print(row(1)==row(0));",
            false,
            "1\n0\n",
        ),
        (
            include_str!("../../experiments/images/byte_search.ceru"),
            true,
            "true\nSome{value: 2}\nNone{}\nNone{}\n",
        ),
        (
            include_str!("../../examples/string_range.ceru"),
            true,
            "4\n21\n",
        ),
        (
            include_str!("../../examples/string_join.ceru"),
            true,
            "東京 → 品川 → 川崎 → 横浜\n品川・川崎\n東京,,横浜\n東京横浜\n",
        ),
        (
            include_str!("../../experiments/images/utf8_slice.ceru"),
            true,
            "Ok{text: \"海\\0\"}\nInvalid{offset: 0}\nOk{text: \"\"}\n",
        ),
        (
            r#"import "std:string" as t;
            print(t::try_byte_at("ab",2)); print(t::byte_at("ab",2));"#,
            false,
            "OutOfBounds{}\n",
        ),
        (
            r#"import "std:string" as text;
            fn decode(borrow row:[u8])->string {
                return match text::try_from_utf8_slice(borrow row) {
                    text::FromUtf8::Ok{text:s} => s,
                    text::FromUtf8::Invalid{offset:_} => "invalid",
                };
            }
            mut b:[u8;3]=[255,65,255]; s:=decode(borrow b[1..2]);
            b[1]=66; print(s); print(decode(borrow b));"#,
            true,
            "A\ninvalid\n",
        ),
        (
            r#"import "std:string" as t;
            mut data:[u8]=array_copy([65u8,13u8,10u8]);
            s:=t::try_from_utf8(data); data[0]=66; print(s); print(t::from_utf8(data));"#,
            true,
            "Ok{text: \"A\\r\\n\"}\nB\r\n\n",
        ),
        (
            r#"type Child{s:string} enum E{A{v:Child},B} x:=E::A{v:Child{s:concat("a","b")}};print(x);"#,
            true,
            "A{v: {s: \"ab\"}}\n",
        ),
        (
            r#"enum E{A{v:[string;1]},B} x:=E::A{v:[concat("a","b")]};print(x);"#,
            true,
            "A{v: [\"ab\"]}\n",
        ),
        (
            r#"enum E{A{x:string,y:string},B{z:string},C}
            mut v:=E::A{x:concat("s","ky"),y:concat("bl","ue")}; w:=v;
            v=E::B{z:concat("mo","on")}; print(w); print(v); v=E::C{};print(v);"#,
            true,
            "A{x: \"sky\", y: \"blue\"}\nB{z: \"moon\"}\nC{}\n",
        ),
        (
            r#"import "std:bytes" as bytes;
header: [u8; 6] = [127, 69, 76, 70, 2, 1];
print(bytes::read_le(borrow header, 0, 4));
print(bytes::read_le(borrow header[1..3], 0, 4));"#,
            true,
            "Some{value: 1179403647}\nNone{}\n",
        ),
        (
            r#"import "std:bytes" as b; a:[u8;1]=[3]; print(7);print(b::find(borrow a[0..2],borrow a));"#,
            false,
            "7\n",
        ),
        (r#"import "std:bytes" as b; print(1);"#, true, "1\n"),
        (r#"import "std:time" as t; print(1);"#, true, "1\n"),
        (
            include_str!("../../experiments/images/borrowed_slice.ceru"),
            true,
            "30\n[20, 30]\n[10, 99, 30, 40]\n",
        ),
        (
            include_str!("../../examples/dynamic_arrays/borrowed_parameter.ceru"),
            true,
            "60\n[10, 20, 30]\n[99, 20, 30]\n",
        ),
        (
            r#"fn head(borrow xs: [string]) -> string { return xs[0]; }
            a: [string;2] = [concat("a","b"),"c"]; print(head(borrow a));"#,
            true,
            "ab\n",
        ),
        (
            "fn combine(borrow xs: [i64], ys: [i64], borrow zs: [i64]) -> i64 {
                return xs[0]+ys[0]+zs[0];
            }
            a: [i64] = array_copy([5]); print(combine(borrow a, a, borrow a));",
            true,
            "15\n",
        ),
        (
            "fn size(borrow xs: [i64]) -> i64 { return array_len(xs); }
            a: [i64;2] = [1,2]; print(size(borrow a[2..2]));",
            true,
            "0\n",
        ),
        (
            "fn first(borrow xs: [i64]) -> i64 { return xs[0]; }
            a: [i64;3] = [10,20,30]; print(7); print(first(borrow a[1..1]));",
            false,
            "7\n",
        ),
        (
            "fn first(borrow xs: [i64]) -> i64 { return xs[0]; }
            a: [i64] = array_copy([10,20,30]); print(7); print(first(borrow a[1..4]));",
            false,
            "7\n",
        ),
        (
            include_str!("../../experiments/images/optional_byte.ceru"),
            true,
            "0\n255\n-1\n",
        ),
        (
            r#"import "std:random" as r; import "std:math" as m;
            print(r::next_u31(1337u32)); print(m::min(4i64,6i64));"#,
            true,
            "64538327\n4\n",
        ),
        (
            "type P { s:[[i64];2] } p: = P{s:[array_copy([2]),array_copy([3])]}; print(p.s[0][0]);",
            true,
            "2\n",
        ),
        (
            "type P { s:[[i64];2] } p: = P{s:[array_copy([2]),array_copy([3])]}; q: = p; print(q.s[0][0]);",
            true,
            "2\n",
        ),
        (
            "type P { n:i64, s:[[i64];2] }
            p:=P{n:8,s:[array_copy([2]),array_copy([3])]}; q:=p;
            print(q.n); print(q.s[1][0]);",
            true,
            "8\n3\n",
        ),
        (
            r#"type P { title:string, s:[[i64];1] }
            p:=P{title:concat("x","y"),s:[array_copy([2])]}; q:=p; print(q.s);"#,
            true,
            "[[2]]\n",
        ),
        (
            "type P { t:[[i64];1], s:[[i64];1] }
            p:=P{t:[array_copy([3])],s:[array_copy([2])]}; q:=p;print(q.s);",
            true,
            "[[2]]\n",
        ),
        (
            include_str!("../../experiments/images/packet_queue.ceru"),
            true,
            "true\nfalse\n[{header: [7, 2], payload: [65, 66]}]\n",
        ),
        (
            "fn save(rows:[[i64];2])->[[i64];2]{ return rows; }
            mut rows:[[i64];2]=[array_copy([1,2]),array_copy_range([3],0,0)];
            saved:=save(rows); rows[0][0]=7; print(saved); print(rows);",
            true,
            "[[1, 2], []]\n[[7, 2], []]\n",
        ),
        (
            r#"mut rows:[[string];2]=[array_copy([concat("a","b")]),array_copy(["c"])];
            saved:=rows; rows[0][0]="d"; print(saved); print(rows);"#,
            true,
            "[[\"ab\"], [\"c\"]]\n[[\"d\"], [\"c\"]]\n",
        ),
        (
            r#"mut a:[[string]]=array_copy([array_copy(["b"])]);
            item:=array_copy([concat("r","t")]);array_reserve(a,2);
            print(array_try_push(a,item)); print(array_try_push(a,item));print(a);"#,
            true,
            "true\nfalse\n[[\"b\"], [\"rt\"]]\n",
        ),
        (
            "type P { s:[[i64]] } p: = P{s:array_copy([array_copy([2])])}; q: = p; print(q.s[0][0]);",
            true,
            "2\n",
        ),
        (
            "type T{s:[[i64;2]]} t: = T{s:array_copy([[2,3]])}; b:=t; print(b.s[0][1]);",
            true,
            "3\n",
        ),
        (
            include_str!("../../experiments/images/series.ceru"),
            true,
            "9\n14\n19\n14\n",
        ),
        (
            r#"type Row { s:string, vs:[i64] }
               type Pack { row:Row }
               fn keep(x:Pack)->Pack { return x; }
               p: = Pack{row:Row{s:concat("a","b"),vs:array_copy([3,4])}};
               q: = keep(p); print(p.row.vs[0]); print(q);"#,
            true,
            "3\n{row: {s: \"ab\", vs: [3, 4]}}\n",
        ),
        (
            "type Box { row:[i64] }
             mut list: = array_copy([Box{row:array_copy([2,7])}]);
             old: = list;
             list[0] = Box{row:array_copy([8,9])};
             print(list); print(old);",
            true,
            "[{row: [8, 9]}]\n[{row: [2, 7]}]\n",
        ),
        (
            "type Data { values:[i64], n:i64 }
             a: = Data{n:0, values:array_copy([1,2])};
             b: = Data{..a, values:array_copy([3,4])};
             print(a.values[0]); print(b.values[0]);",
            true,
            "1\n3\n",
        ),
        (
            include_str!("../../experiments/images/forecast.ceru"),
            true,
            "青空\n夕焼け\n青空\n",
        ),
        (
            r#"type Pair<T>{a:T,b:T}
               p:=Pair::<string>{a:concat("s","ky"),b:"cloud"};
               q:=Pair::<string>{..p,a:"mist"};
               print(p.a);print(q.a);print(q.b);"#,
            true,
            "sky\nmist\ncloud\n",
        ),
        (
            r#"type P{x:string} type Row{a:[P;2],b:string}
               r:=Row{a:[P{x:"a"},P{x:concat("b","c")}],b:"d"};
               copy:=r;print(copy.a[1].x);print(r.b);"#,
            true,
            "bc\nd\n",
        ),
        (
            include_str!("../../experiments/images/labels.ceru"),
            true,
            "雲\n青空!\n",
        ),
        (
            r#"fn label(a:[string;1])->string{return a[0];} print(label([concat("a","b")]));"#,
            true,
            "ab\n",
        ),
        (
            r#"fn echo(x:[string;1])->[string;1]{return x;} a:=echo([concat("a","b")]);print(a[0]);"#,
            true,
            "ab\n",
        ),
        (r#"a:=[concat("a","b")];print(array_len(a));"#, true, "1\n"),
        (
            r#"a:=[concat("a","b")];print(2);print(a[1]);"#,
            false,
            "2\n",
        ),
        (
            r#"mut a:=[concat("a","b")];print(7);a[1]=concat("a","b");"#,
            false,
            "7\n",
        ),
        (
            r#"mut a:=[concat("a","b")]; a=["c"];print(a[0]);"#,
            true,
            "c\n",
        ),
        (r#"print([concat("a","b")][0]);"#, true, "ab\n"),
        (
            r#"a:=[concat("a","b")]; print(concat(a[0],a[0]));"#,
            true,
            "abab\n",
        ),
        (
            r#"mut a:=[concat("a","b")]; b:=a; a[0]="z";print(b[0]);"#,
            true,
            "ab\n",
        ),
        (r#"a:=[concat("a","b")]; b:=a[0];print(b);"#, true, "ab\n"),
        (late_stop.as_str(), false, prior_output.as_str()),
        (wide_stop.as_str(), false, wide_output.as_str()),
        (
            include_str!("../../examples/dynamic_arrays/nested.ceru"),
            true,
            include_str!("../fixtures/dynamic-arrays/nested.stdout"),
        ),
        (
            include_str!("../../examples/formatting/infer.ceru"),
            true,
            "6\n[9, 4]\n[2, 4]\n0\n3\n1\n5\n4\n18446744073709551615\n1.5\n日本語\nfalse\n",
        ),
        (
            include_str!("../../examples/dynamic_arrays/borrowed_range.ceru"),
            true,
            "0\n20\n1\n30\n90\n",
        ),
        (
            include_str!("../../examples/ir_stages/owned_values.ceru"),
            true,
            "[\"こんにちは\", \"Cerune\"]\n[\"こんにちは！\", \"Cerune\"]\n[\"反復\"]\n",
        ),
        (
            include_str!("../../examples/bubble_sort.ceru"),
            true,
            "1\n2\n3\n4\n5\n8\n",
        ),
        (
            r#"mut first: string = concat("桜", "");
            saved: = first;
            first = concat(first, "!");
            print(first);
            print(saved[3]);"#,
            false,
            "桜!\n",
        ),
        (
            include_str!("../../examples/greeting.ceru"),
            true,
            "こんにちは、世界\nこんにちは、Cerune\n",
        ),
        (
            include_str!("../../experiments/images/joined.ceru"),
            true,
            "Cerune\nCerune!\n",
        ),
        (
            r#"print(5);print(concat("桜\0","\r\n雪"));"#,
            true,
            "5\n桜\0\r\n雪\n",
        ),
        (
            r#"fn f(s:string,b:bool)->string{if b{return s;}return concat(s,"!");}print(f("x",true));"#,
            true,
            "x\n",
        ),
        (
            r#"fn f(s:string)->void{print(s);} f(concat("a","b"));"#,
            true,
            "ab\n",
        ),
        (
            r#"mut s:string="";while byte_len(s)<2 {s=concat(s,"x");}print(s);"#,
            true,
            "xx\n",
        ),
        (
            r#"fn label(text:string,number:i64)->string{print(number);return concat(text,"!");}print(label("call",30));"#,
            true,
            "30\ncall!\n",
        ),
        (
            r#"print(concat(concat("a","b"),concat("c",".")));"#,
            true,
            "abc.\n",
        ),
        (
            r#"mut x:string=concat("a","b"); x="c";print(x);"#,
            true,
            "c\n",
        ),
        (
            r#"s:=concat("a","b");print(s[1]);print(byte_len(s));"#,
            true,
            "98\n2\n",
        ),
        (r#"s:=concat("a","b");print(s);print(s[2]);"#, false, "ab\n"),
        (r#"print(true && (concat("a","b")=="ab"));"#, true, "true\n"),
        (r#"print(concat("",""));"#, true, "\n"),
        (r#"print(concat("a","b")[0]);"#, true, "97\n"),
        (
            include_str!("../../examples/shopping_total.ceru"),
            true,
            "450\n50\n",
        ),
        (
            "mut a:[i64;3]=[1,2,3];for(n:i64 in a){a[2]=9;if n==2{continue;}print(n);}print(a[2]);",
            true,
            "1\n3\n9\n",
        ),
        (
            "xs: [i64;1] = [7]; for (x:i64 in xs) {} print(xs[0]);",
            true,
            "7\n",
        ),
        (
            include_str!("../../experiments/images/changed.ceru"),
            true,
            "37\n40\n-21\n",
        ),
        (
            "values:[i64;1]=[7];print(\"before\");print(values[1]);",
            false,
            "before\n",
        ),
        (
            "fn rhs()->i64{print(99);return 1;}mut a:[i64;1]=[1];print(7);a[-1]=rhs();",
            false,
            "7\n",
        ),
        (
            "mut b:[bool;2]=[true,false]; b[1]=b[0] && true;print(b[1]);print(array_len(b));",
            true,
            "true\n2\n",
        ),
        (
            "a:[string;2]=[\"a\\0b\",\"日本語\"];print(a[0]);print(a[1]);",
            true,
            "a\0b\n日本語\n",
        ),
        (
            include_str!("../../experiments/images/channel.ceru"),
            true,
            "0\n5\n7\n",
        ),
        (
            "print(false && 1 / 0 == 0); print(!false); print(~0u8); print(true != false);",
            true,
            "false\ntrue\n255\ntrue\n",
        ),
        (
            "print(wrapping_add(255u8,1u8));print(wrapping_sub(0u8,1u8));print(wrapping_mul(128u8,2u8));",
            true,
            "0\n255\n0\n",
        ),
        (
            "mut i:i64=2; while i>0 {print(i); i=i-1;} print(3 / i);",
            false,
            "2\n1\n",
        ),
        ("print(1);print(-128i8 / -1i8);", false, "1\n"),
        ("print(7 % 3);print(1u8 << 8u8);", false, "1\n"),
        (
            "v:f32=1.5;factor:f32=0.5;print(v * factor); print(5.0/2.0);",
            true,
            "0.75\n2.5\n",
        ),
        (
            include_str!("../../experiments/lean/nested_loop_control.ceru"),
            true,
            "2\n3\n254\n255\n",
        ),
        (
            include_str!("../../experiments/lean/for_update_failure.ceru"),
            false,
            "",
        ),
        (
            concat!(
                include_str!("../../experiments/lean/for_control.ceru"),
                "\nprint(advance(254));"
            ),
            false,
            "5\n6\n254\n255\n",
        ),
        (
            "for(mut i:u8=255;i<1;i=i+1){print(9);}
             for(mut i:u8=255;true;i=i+1){print(i);break;}
             for(mut i:i64=0;i<4 && i<3;i=i+1){if i<2 {continue;} print(i);}
             for(mut b:bool=true;b;b=b && false){print(b);continue;}",
            true,
            "255\n2\ntrue\n",
        ),
        (
            concat!(
                include_str!("../../experiments/lean/branch.ceru"),
                "\nprint(choose(254));"
            ),
            false,
            "1\n127\n129\n130\n255\n",
        ),
        (
            "fn mark(n:i64)->bool{print(n);return n<3;}
             print(false && mark(1));
             print(true || mark(2));
             if (false || mark(3)) || (true && mark(2)) {print(4);}
             mut n:i64=0;while n<1 || (n<2 && mark(n)) {n=n+1;}
             print(n);",
            true,
            "false\ntrue\n3\n2\n4\n1\n2\n",
        ),
        (
            include_str!("../../experiments/images/label.ceru"),
            true,
            "桜\0\r\n\n6\n161\ntrue\ntrue\nfalse\n",
        ),
        (r#"print("start");print("桜"[3]);"#, false, "start\n"),
        (
            include_str!("../../experiments/images/levels.ceru"),
            true,
            "255\ntrue\n18446744073709551615\n",
        ),
        (
            "fn f(n:u8)->u8{return n+1u8;} print(9);print(f(255u8));",
            false,
            "9\n",
        ),
        (
            include_str!("../../experiments/images/sky.ceru"),
            true,
            "青空\n雲\n青空\n",
        ),
        (
            "a:[i64]=array_copy_range([1],1,1);print(array_len(a));",
            true,
            "0\n",
        ),
        (
            "print(7);a:[i64]=array_copy_range([3,4],1,3);print(a[0]);",
            false,
            "7\n",
        ),
        (
            "a:[i64]=array_copy([1,2]);b:=array_append(a,3);print(b[2]);",
            true,
            "3\n",
        ),
        (
            r#"mut a:[string]=array_copy([concat("a","b")]);a[0]=concat(a[0],"!");print(a[0]);"#,
            true,
            "ab!\n",
        ),
        (
            "fn f(a:[i64])->i64{return a[0];}print(f(array_copy([1])));",
            true,
            "1\n",
        ),
        (
            "fn rhs()->i64{print(99);return 1;}mut a:[i64]=array_copy([1]);print(7);a[-1]=rhs();",
            false,
            "7\n",
        ),
        (
            include_str!("../../experiments/images/display.ceru"),
            true,
            "[\"月曜\", \"火曜\"]\n[\"月曜\", \"風\\n雨\"]\n",
        ),
        (
            r#"print(["青\0\r\n","\\\""]);"#,
            true,
            "[\"青\\0\\r\\n\", \"\\\\\\\"\"]\n",
        ),
        ("print(array_copy_range([1],0,0));", true, "[]\n"),
        (
            "mut a: [[i64]]=array_copy([array_copy([1])]);item: = array_copy([2]);print(array_try_push(a, item));print(a);",
            true,
            "false\n[[1]]\n",
        ),
        (
            "mut a: [[i64]]=array_copy([array_copy([1])]);item: = array_copy([2]);array_reserve(a, 3);print(array_try_push(a, item));print(a);",
            true,
            "true\n[[1], [2]]\n",
        ),
        (
            r#"mut a: [[string;1]]=array_copy([["a"]]);item: = ["b"];array_reserve(a,2);print(array_try_push(a,item));print(a);"#,
            true,
            "true\n[[\"a\"], [\"b\"]]\n",
        ),
        (
            include_str!("../../examples/matrix_vector_product.ceru"),
            true,
            "14\n32\n50\n",
        ),
        (
            include_str!("../../examples/runtime_failures/array_update.ceru"),
            false,
            "4\n",
        ),
        (
            include_str!("../../examples/dynamic_arrays/repeat_empty.ceru"),
            true,
            "seed\ncount\n[]\n0\n",
        ),
        (
            "mut m:[[i64]]=array_copy([array_copy([1,2,3])]);copy:=m;m[0][1]=8;print(m);print(copy);",
            true,
            "[[1, 8, 3]]\n[[1, 2, 3]]\n",
        ),
        (
            r#"mut m:[[string]]=array_copy([array_copy(["a"])]);m[0][0]=concat("b","c");print(m);"#,
            true,
            "[[\"bc\"]]\n",
        ),
        (
            "a: [[i64]]=array_copy([array_copy([3])]);b:=array_append(a,array_copy([1]));print(b);",
            true,
            "[[3], [1]]\n",
        ),
        (
            r#"fn row()->i64{print("row");return 0;}fn col()->i64{print("column");return 3;}fn rhs()->i64{print("rhs");return 1/0;}mut m:[[i64]]=array_copy([array_copy([1,2,3])]);m[row()][col()]=rhs();print("end");"#,
            false,
            "row\ncolumn\n",
        ),
        (
            "fn show(a:[i64;2])->void{print(a);}show([9,8]);",
            true,
            "[9, 8]\n",
        ),
        (
            "print([true,false]);print([1.5,-2.0]);",
            true,
            "[true, false]\n[1.5, -2]\n",
        ),
        (
            include_str!("../../examples/matrix_composition.ceru"),
            true,
            "0\n3\n2\n0\n4\n5\n15\n8\n",
        ),
        (
            include_str!("../../examples/packet_counter.ceru"),
            true,
            "packet counter\n9223372036854775808\n9223372036854775809\n1\n3\ntrue\n9\ntrue\n受信\0\r\n\n",
        ),
        (
            "type Data { p:Point } type Point { x:i64, y:i64 }
             fn mark(n:i64)->i64{print(n);return n;}
             fn start()->Point{print(1);return Point{y:mark(2),x:mark(3)};}
             d:=Data{p:Point{..start(),y:mark(4)}};print(d.p.x);print(d.p.y);",
            true,
            "1\n2\n3\n4\n3\n4\n",
        ),
        (
            r#"type Size { bytes:i64 } p:=Size{bytes:byte_len(concat("a","bc"))};print(p.bytes);"#,
            true,
            "3\n",
        ),
        (
            "type P { x:i64, y:i64 } fn bad()->i64{print(8);return 1/0;}
             fn later()->i64{print(9);return 2;} print(7); p:=P{y:bad(),x:later()};print(p.x);",
            false,
            "7\n8\n",
        ),
        (
            include_str!("../../examples/match_guards.ceru"),
            true,
            "対象\n負数?\n正数?\n7\nEmpty{}\nfalse\n1\n",
        ),
        (
            include_str!("../../examples/bounded_sequence.ceru"),
            true,
            "0\n1\n[7, 0, 0, 0]\n[99, 0, 0, 0]\nFull{rejected: 50}\nInvalidLength{length: -1}\n",
        ),
        (
            r#"enum Lookup { Found { text:string }, Missing }
            fn label(x:Lookup)->string {
              return match x {
                Lookup::Found{text:t} if byte_len(t)>0=>t,
                Lookup::Found{text:_}=>"empty",
                Lookup::Missing{}=>"missing",
              };
            }
            print(label(Lookup::Found{text:"空"}));print(label(Lookup::Missing{}));"#,
            true,
            "空\nmissing\n",
        ),
        (
            "enum Item{Value{n:i64}, Empty}
             fn probe(n:i64)->bool{print(n);return 10/n>0;}
             fn get(x:Item)->i64{return match x{
                 Item::Value{n:n} if probe(n)=>n,
                 Item::Value{n:_}=>1, Item::Empty{}=>2,
             };}
             print(get(Item::Empty{}));print(get(Item::Value{n:0}));print(99);",
            false,
            "2\n0\n",
        ),
        (
            "enum S { V { n:i64 }, Empty }
             fn get(x:S)->i64 { S::V{n:a} = x else {return -1;}; return a; }
             print(get(S::Empty{}));print(get(S::V{n:4}));",
            true,
            "-1\n4\n",
        ),
        (
            "enum S { A { x:i64 }, B }
             fn f(s:S)->i64 {return match s {
                 S::A{x:n} if n>0=>f(S::A{x:n-1}), S::A{x:_}=>8, S::B{}=>9,
             };}
             print(f(S::A{x:2}));print(f(S::A{x:3}));",
            false,
            "8\n",
        ),
        (
            r#"enum S { V{x:i64}, B }
            x:=S::V{x:4};
            print(concat("a","b"));
            y:=match x{S::V{x:n} if n>0=>n,S::V{x:_}=>-1,S::B{}=>0,};
            print(y);print(x);print(S::V{x:-1});"#,
            true,
            "ab\n4\nV{x: 4}\nV{x: -1}\n",
        ),
        (
            "type N{n:i64} enum S{A{v:N},B}
             x:=S::B{}; ys:=array_copy([2,3]);print(ys[1]);print(x);
             print(S::A{v:N{n:7}});",
            true,
            "3\nB{}\nA{v: {n: 7}}\n",
        ),
        (
            "fn mark(n:i64)->i64{print(n);return n;}
             type P{x:i64=mark(1),y:i64,z:i64=mark(3),w:i64}
             p:=P{w:mark(4),y:mark(2)}; q:=P{..p,y:mark(8)};
             print(q.x);print(q.y);print(p.y);",
            true,
            "4\n2\n1\n3\n8\n1\n8\n2\n",
        ),
        (
            "type P{x:i64=12/0,y:i64}
             fn show()->i64{print(5);return 9;}
             print(false && P{y:show()}.x==0);print(P{y:show()});",
            false,
            "false\n5\n",
        ),
        (
            "type P{x:i64=12/0} p:=P{x:4}; print(P{..p}.x);",
            true,
            "4\n",
        ),
        (
            include_str!("../../examples/sum_values.ceru"),
            true,
            "subject\nlimit\npacket\ndefault\n99\n10\n18446744073709551615\ndata\nchanged\nempty\n",
        ),
        (
            include_str!("../../examples/process_execution/async_registered.ceru"),
            true,
            "before\nUnconfigured{}\n",
        ),
        (SUM, true, "0\n55\n"),
        (
            include_str!("../../experiments/images/instruction.ceru"),
            true,
            "16777729\n1\n513\n",
        ),
        (
            r#"print(u32(concat("A","B")[0]));print(u8(65));print("AB"[2]);"#,
            false,
            "65\n65\n",
        ),
        (
            "print(false && u8(256) == 0u8);print(3);print(convert<u8>(256));",
            false,
            "false\n3\n",
        ),
        ("print(127);print(i8(128u64));", false, "127\n"),
        ("print(i64(18446744073709551615u64));", false, ""),
        (
            "fn f(n:i64)->i64{return n+1;} fn main()->void{print(7);print(f(9223372036854775807));}",
            false,
            "7\n",
        ),
        (
            "fn f(n:i64)->i64{return f(n);}print(5);print(f(1));",
            false,
            "5\n",
        ),
    ];
    const SPLIT: &str = include_str!("../../examples/split_fields.ceru");
    const PACKET_FIFO: &str = include_str!("../../examples/packet_fifo.ceru");
    const TASK_DEQUE: &str = include_str!("../../examples/task_deque.ceru");
    const REACHABLE: &str = include_str!("../../examples/reachable_blocks.ceru");
    const BLOCK_ARENA: &str = include_str!("../../examples/block_arena.ceru");
    const SYMBOL_ORDER: &str = include_str!("../../examples/symbol_order.ceru");
    const THRESHOLDS: &str = include_str!("../../examples/thresholds.ceru");
    const VISIT: &str = include_str!("../../examples/visit_lines.ceru");
    const MATCHING: &str = include_str!("../../examples/count_matching.ceru");
    const LOOKUP: &str = include_str!("../../examples/lookup_binding.ceru");
    let example_output = |example: &str| {
        generic_cases::all()
            .find_map(|&(source, output)| (source == example).then_some(output))
            .unwrap()
    };
    // The predicate in thresholds and count_matching is the second call, inside count.
    // Splitting reaches the fifth call while checking UTF-8 positions.
    // Sorting reaches the fourth inside the string comparison.
    // Cursor validation runs on call three for FIFO. Deque calls FIFO, adding one frame.
    // The arena example calls main, arena::get and collections::get.
    for (src, ok, expected, depth) in cases
        .into_iter()
        .map(|(src, ok, expected)| (src, ok, expected, 3))
        .chain([
            (PACKET_FIFO, false, "", 2),
            (PACKET_FIFO, true, example_output(PACKET_FIFO), 3),
            (TASK_DEQUE, false, "", 3),
            (TASK_DEQUE, true, example_output(TASK_DEQUE), 4),
            (REACHABLE, false, "", 4),
            (REACHABLE, true, example_output(REACHABLE), 5),
            (BLOCK_ARENA, false, "", 2),
            (BLOCK_ARENA, true, example_output(BLOCK_ARENA), 3),
            (SYMBOL_ORDER, false, "", 3),
            (SYMBOL_ORDER, true, example_output(SYMBOL_ORDER), 4),
            (THRESHOLDS, false, "", 1),
            (THRESHOLDS, true, example_output(THRESHOLDS), 2),
            (VISIT, false, "", 1),
            (VISIT, true, example_output(VISIT), 2),
            (MATCHING, false, "", 1),
            (MATCHING, true, example_output(MATCHING), 2),
            (LOOKUP, true, example_output(LOOKUP), 3),
            (SPLIT, false, "", 4),
            (SPLIT, true, "tags\n3\n4\n0\n1\n0\n", 5),
        ])
    {
        let limit = std::num::NonZeroU32::new(depth).unwrap();
        let limit_arg = limit.to_string();
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("demo.ceru"), src).unwrap();
        let baseline = cli(
            dir,
            &[
                "run",
                "demo.ceru",
                "--call-depth-limit",
                &limit_arg,
                "--trace",
                "source.trace",
                "--diagnostic-format",
                "runtime-v1",
            ],
        );
        assert_eq!(baseline.status.success(), ok, "{baseline:?}");
        assert_eq!(baseline.stdout, expected.as_bytes());
        let uses_dispatch = [SYMBOL_ORDER, THRESHOLDS, MATCHING, VISIT, LOOKUP].contains(&src);
        if !ok
            && ([SPLIT, PACKET_FIFO, TASK_DEQUE, REACHABLE, BLOCK_ARENA].contains(&src)
                || uses_dispatch)
        {
            let reason = format!("cerune: call-v1 reason=depth-limit limit={depth} ");
            assert!(baseline.stderr.starts_with(reason.as_bytes()));
        }
        for route in ["ir", "vm"] {
            let built = cli(
                dir,
                &[
                    "build",
                    route,
                    "demo.ceru",
                    "--call-depth-limit",
                    &limit_arg,
                    "--include-sources",
                    "-o",
                    route,
                ],
            );
            assert!(built.status.success(), "{built:?}");
            assert!(built.stdout.is_empty() && built.stderr.is_empty());
            let original = fs::read(dir.join(route)).unwrap();
            let (ast, sources) =
                cerune_lang::modules::parse_inline_with_sources("demo.ceru", src).unwrap();
            let program = cerune_lang::ir::builder::build(&ast).unwrap();
            if [
                PACKET_OFFSETS.0,
                PACKET_LABELS.0,
                PACKET_RECORD.0,
                PACKET_STATUS.0,
            ]
            .contains(&src)
            {
                let inspected = cli(dir, &["inspect-image", route, route, "--json"]);
                assert!(
                    inspected.status.success() && inspected.stderr.is_empty(),
                    "{inspected:?}"
                );
                let report: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
                assert_eq!(report["route"], route);
                let names: &[&str] = if src == PACKET_STATUS.0 {
                    assert_eq!(
                        report["format_version"],
                        if route == "ir" { 69 } else { 62 }
                    );
                    &["PARTIAL", "COMPLETE", "REMAINING"]
                } else if src == PACKET_RECORD.0 {
                    assert_eq!(
                        report["format_version"],
                        if route == "ir" { 68 } else { 61 }
                    );
                    assert!(!report.to_string().contains("東京"));
                    &["SECOND"]
                } else if src == PACKET_LABELS.0 {
                    assert_eq!(
                        report["format_version"],
                        if route == "ir" { 67 } else { 60 }
                    );
                    assert!(!report.to_string().contains("東京"));
                    &["LABELS", "TOTAL"]
                } else {
                    &["OFFSETS"]
                };
                let evaluations: Vec<_> = names
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let constant = &program.constant_definitions[i + 1];
                        assert_eq!(constant.name, *name);
                        let steps = constant.evaluation_steps.unwrap();
                        assert!(steps > 0);
                        serde_json::json!({"id": constant.id, "evaluation_steps": steps})
                    })
                    .collect();
                assert_eq!(
                    report["constant_evaluations"],
                    serde_json::json!(evaluations)
                );
            }
            let api = if route == "ir" {
                let loaded = cerune_lang::ir::image::load_ir(&original[..]).unwrap();
                if uses_dispatch {
                    assert_eq!(
                        loaded.format_version(),
                        if src == SYMBOL_ORDER { 76 } else { 70 }
                    );
                }
                assert_eq!(loaded.program(), &program);
                assert_eq!(loaded.call_depth_limit(), limit);
                cerune_lang::ir::image::save_ir_with_sources(&program, &sources, limit)
            } else {
                let loaded = cerune_lang::ir::image::load_vm(&original[..]).unwrap();
                if uses_dispatch {
                    assert_eq!(
                        loaded.format_version(),
                        if src == SYMBOL_ORDER { 69 } else { 63 }
                    );
                }
                assert_eq!(loaded.call_depth_limit(), limit);
                if [PACKET_LABELS.0, PACKET_RECORD.0, PACKET_STATUS.0].contains(&src) {
                    assert_eq!(loaded.constants(), program.constant_definitions.as_slice());
                }
                assert_eq!(
                    cerune_lang::bytecode::format_program(loaded.program()),
                    cerune_lang::bytecode::format_program(
                        &cerune_lang::bytecode::lower(&program).unwrap()
                    )
                );
                cerune_lang::ir::image::save_vm_with_sources(&program, &sources, limit)
            }
            .unwrap();
            assert_eq!(original, api);
            fs::write(dir.join(format!("{route}.api")), api).unwrap();

            let overwrite = cli(
                dir,
                &[
                    "build",
                    route,
                    "demo.ceru",
                    "--include-sources",
                    "-o",
                    route,
                ],
            );
            assert!(!overwrite.status.success());
            assert_eq!(original, fs::read(dir.join(route)).unwrap());
        }
        fs::remove_file(dir.join("demo.ceru")).unwrap();
        for route in ["ir", "vm"] {
            if src == SUM {
                use cerune_lang::{
                    embedding::{HostValue, IrRoute, invoke_function},
                    ir::image::{load_ir, load_vm},
                };
                let file = fs::File::open(dir.join(route)).unwrap();
                let sum = match route {
                    "ir" => load_ir(file)
                        .unwrap()
                        .resolve_function("sum", IrRoute::Hir)
                        .unwrap(),
                    _ => load_vm(file).unwrap().resolve_function("sum").unwrap(),
                };
                assert_eq!(sum.call_depth_limit().unwrap().get(), 3);
                for (n, expected) in [(0, 0), (10, 55), (11, 66)] {
                    let result = invoke_function(&sum, &[HostValue::I64(n)]).unwrap();
                    assert_eq!(result.return_value(), Some(&HostValue::I64(expected)));
                    assert!(result.output().is_empty());
                }
            }
            for record in [true, false] {
                let trace = format!("{route}.trace");
                let from_api = format!("{route}.api");
                let mut args = vec![
                    "run-image",
                    route,
                    if record { &from_api } else { route },
                    "--diagnostic-format",
                    "runtime-v1",
                ];
                if record {
                    args.extend(["--trace", &trace]);
                }
                let r = cli(dir, &args);
                assert_eq!(r.status, baseline.status, "{r:?}");
                assert_eq!(r.stdout, baseline.stdout);
                assert_eq!(r.stderr, baseline.stderr);
                if record {
                    assert_eq!(
                        fs::read(dir.join(trace)).unwrap(),
                        fs::read(dir.join("source.trace")).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn images_use_the_saved_limit_and_release_dead_temporaries() {
    let live = r#"s:=concat("a","b");print(s);print(concat(s,"!"));"#;
    for (src, bytes, ok, expected) in [
        (
            include_str!("../../experiments/images/labels.ceru"),
            "13",
            true,
            "雲\n青空!\n",
        ),
        (
            include_str!("../../experiments/images/labels.ceru"),
            "12",
            false,
            "",
        ),
        (
            r#"print([concat("a","b")][0]); print(concat("c","d"));"#,
            "2",
            true,
            "ab\ncd\n",
        ),
        (live, "4", false, "ab\n"),
        (live, "5", true, "ab\nab!\n"),
        (
            r#"print(concat("a","b"));print(concat("c","d"));"#,
            "2",
            true,
            "ab\ncd\n",
        ),
        (
            r#"print(false && (concat("a","b")=="ab"));"#,
            "0",
            true,
            "false\n",
        ),
        (
            r#"fn label(s:string)->string{return concat(s,"!");}print(label("ok"));"#,
            "3",
            true,
            "ok!\n",
        ),
    ] {
        compare_heap(src, "--string-heap-limit", bytes, ok, expected);
    }
}

#[test]
fn images_count_every_array_until_its_last_owner_releases_it() {
    let sky = include_str!("../../experiments/images/sky.ceru");
    let matrix = "mut m:[[i64]]=array_copy([array_copy([1,2,3])]);m[0][1]=8;print(m[0][1]);";
    compare_heap(matrix, "--array-heap-limit", "64", true, "8\n");
    compare_heap(matrix, "--array-heap-limit", "63", false, "");
    let display = "fn show(a:[i64])->void{print(a);}a:=[1,2];show(array_copy(a));";
    compare_heap(display, "--array-heap-limit", "16", true, "[1, 2]\n");
    compare_heap(display, "--array-heap-limit", "15", false, "");
    compare_heap(sky, "--array-heap-limit", "32", true, "青空\n雲\n青空\n");
    compare_heap(sky, "--array-heap-limit", "31", false, "");
    compare_heap(sky, "--array-heap-limit", "15", false, "");
    compare_heap(
        "print(array_copy([1])[0]);print(array_copy([2])[0]);",
        "--array-heap-limit",
        "8",
        true,
        "1\n2\n",
    );
    compare_heap(
        r#"print(array_copy([concat("a","b")])[0]);print(concat("c","d"));"#,
        "--string-heap-limit",
        "2",
        true,
        "ab\ncd\n",
    );
}

#[test]
fn saved_push_keeps_the_copy_and_reports_the_reservation_site() {
    let retry = include_str!("../../examples/dynamic_arrays/reserve_retry.ceru");
    compare_heap(
        retry,
        "--array-heap-limit",
        "32",
        true,
        "false\ntrue\n[10, 20]\n3\n[10]\n",
    );
    compare_heap(retry, "--array-heap-limit", "31", false, "false\n");
    let last_slot = "
        mut a: [bool] = array_copy([true]);
        array_reserve(a, 2);
        array_reserve(a, 1);
        print(array_try_push(a, array_try_push(a, false)));
        print(a);
    ";
    compare_heap(
        last_slot,
        "--array-heap-limit",
        "16",
        true,
        "false\n[true, false]\n",
    );
    // Even a full array evaluates its item once. A successful string push
    // must retain the copied payload when the temporary is released.
    let strings = r#"
        fn item()->string { print(8);return concat("青","空"); }
        mut a:[string]=array_copy(["夕"]);
        print(array_try_push(a,item()));
        array_reserve(a,2);
        print(array_try_push(a,item()));
        print(a[1]);
    "#;
    compare_heap(
        strings,
        "--string-heap-limit",
        "6",
        true,
        "8\nfalse\n8\ntrue\n青空\n",
    );
    compare_heap(strings, "--string-heap-limit", "5", false, "8\n");
}

#[test]
fn saved_record_arrays_keep_allocation_copy_and_reservation_sites() {
    // Each Reading occupies 16 bytes. Keep the first copy while growing
    // the other from one to two elements.
    let readings = include_str!("../../experiments/images/readings.ceru");
    compare_heap(readings, "--array-heap-limit", "15", false, "");
    compare_heap(readings, "--array-heap-limit", "31", false, "");
    compare_heap(readings, "--array-heap-limit", "47", false, "14\n");
    compare_heap(
        readings,
        "--array-heap-limit",
        "48",
        true,
        "14\ntrue\n[{hour: 8, degrees: 15}, {hour: 12, degrees: 19}]\n[{hour: 8, degrees: 14}]\n",
    );

    // Four i64 fields and one u8 occupy five eight-byte slots.
    let nested = "type P{x:i64,y:i64} type Row{d:[P;2], id:u8}
        mut rows:[Row]=array_copy([Row{d:[P{x:4,y:7},P{x:8,y:5}],id:3u8}]);
        print(rows[0].d[1].x);array_reserve(rows,2);print(array_capacity(rows));";
    compare_heap(nested, "--array-heap-limit", "39", false, "");
    compare_heap(nested, "--array-heap-limit", "79", false, "8\n");
    compare_heap(nested, "--array-heap-limit", "80", true, "8\n2\n");
}

#[test]
fn saved_forecast_counts_string_payloads_and_the_two_arrays() {
    let src = include_str!("../../experiments/images/forecast.ceru");
    let expected = "青空\n夕焼け\n青空\n";
    compare_heap(src, "--string-heap-limit", "15", true, expected);
    compare_heap(src, "--string-heap-limit", "14", false, "青空\n");
    compare_heap(src, "--array-heap-limit", "32", true, expected);
    compare_heap(src, "--array-heap-limit", "31", false, "");
}

#[test]
fn saved_fixed_rows_copy_each_row_before_the_source_changes() {
    let src = include_str!("../../experiments/images/rows.ceru");
    compare_heap(src, "--array-heap-limit", "31", false, "[[2], [3]]\n");
    compare_heap(
        src,
        "--array-heap-limit",
        "32",
        true,
        "[[2], [3]]\n[[2], [3]]\n[[9], [3]]\n",
    );
}

#[test]
fn saved_nested_fixed_rows_preserve_the_copy_site_and_live_bytes() {
    let src = "mut a:[[[i64];1];1]=[[array_copy([2])]];print(a);
        b:=a; a[0][0][0]=9; print(b); print(a);";
    compare_heap(src, "--array-heap-limit", "15", false, "[[[2]]]\n");
    compare_heap(
        src,
        "--array-heap-limit",
        "16",
        true,
        "[[[2]]]\n[[[2]]]\n[[[9]]]\n",
    );
}

#[test]
fn saved_record_copies_keep_each_fixed_row_when_the_original_is_replaced() {
    let titled = r#"type P { title:string, s:[[i64];1] }
        mut p:=P{title:concat("x","y"),s:[array_copy([2])]};
        print(p.title);
        q:=p;
        p=P{title:"new",s:[array_copy([9])]};
        print(q); print(p);"#;
    // The old row, the saved copy and the replacement each hold one i64.
    compare_heap(titled, "--array-heap-limit", "15", false, "xy\n");
    compare_heap(
        titled,
        "--array-heap-limit",
        "24",
        true,
        "xy\n{title: \"xy\", s: [[2]]}\n{title: \"new\", s: [[9]]}\n",
    );

    let pair = "type P { t:[[i64];1], s:[[i64];1] }
        mut p:=P{t:[array_copy([3])],s:[array_copy([2])]};
        print(p.t[0][0]);
        q:=p;
        p=P{t:[array_copy([8])],s:[array_copy([9])]};
        print(q); print(p);";
    // At 31 bytes the first row fits in the copy, but the second needs 32.
    compare_heap(pair, "--array-heap-limit", "31", false, "3\n");
    compare_heap(
        pair,
        "--array-heap-limit",
        "48",
        true,
        "3\n{t: [[3]], s: [[2]]}\n{t: [[8]], s: [[9]]}\n",
    );
}

#[test]
fn saved_push_copies_a_fixed_header_and_the_dynamic_values() {
    let src = "type Row { head:[i64;1], values:[i64] }
        mut row:=Row{head:[7],values:array_copy([1])};
        mut rows:[Row]=array_repeat::<Row>(row,0);
        array_reserve(rows,1); print(array_capacity(rows));
        print(array_try_push(rows,row));
        row=Row{head:[9],values:array_copy([2])};
        print(array_try_push(rows,row));
        print(rows); print(row);";
    // The reserved row uses 24 bytes. The original and pushed values need
    // another 8 bytes each, and the replacement needs 8 more.
    compare_heap(src, "--array-heap-limit", "39", false, "1\n");
    compare_heap(
        src,
        "--array-heap-limit",
        "48",
        true,
        "1\ntrue\nfalse\n[{head: [7], values: [1]}]\n{head: [9], values: [2]}\n",
    );
}

#[test]
fn saved_packet_rows_copy_only_the_selected_payload() {
    let src = include_str!("../../experiments/images/packets.ceru");
    // Each live array holds two 24-byte packets and one 8-byte element.
    // The original and its copy coexist until the assignment completes.
    compare_heap(src, "--array-heap-limit", "111", false, "");
    compare_heap(
        src,
        "--array-heap-limit",
        "112",
        true,
        "[Data{bytes: [6]}, Missing{}]\n[Missing{}, Missing{}]\n",
    );
}

#[test]
fn saved_full_array_evaluates_a_packet_but_skips_the_payload_copy() {
    let src = r#"enum P { Data{xs:[u8]}, Empty }
mut m:[P]=array_repeat::<P>(P::Empty{},0);
array_reserve(m,1);
print(array_try_push(m,P::Data{xs:array_copy([3u8])}));
print(array_try_push(m,P::Data{xs:array_copy([7u8,8u8])}));
print(m);"#;
    // The reserved slot (24), first argument (8) and its copy (8) need 40.
    // With 32 still live the second argument needs 16, even though the array
    // is full. At 48 the argument fits but an extra copy would not.
    compare_heap(src, "--array-heap-limit", "39", false, "");
    compare_heap(src, "--array-heap-limit", "40", false, "true\n");
    compare_heap(
        src,
        "--array-heap-limit",
        "48",
        true,
        "true\nfalse\n[Data{xs: [3]}]\n",
    );
}

#[test]
fn saved_series_copies_fields_before_replacement() {
    let src = include_str!("../../experiments/images/series.ceru");
    // Two readings occupy 16 bytes. The old value stays live until the
    // replacement is ready, so the final allocation needs a third block.
    for bytes in ["15", "31"] {
        compare_heap(src, "--array-heap-limit", bytes, false, "");
    }
    compare_heap(src, "--array-heap-limit", "47", false, "9\n14\n");
    compare_heap(src, "--array-heap-limit", "48", true, "9\n14\n19\n14\n");
}

#[test]
fn saved_decoding_charges_only_the_selected_bytes_and_releases_them() {
    let src = r#"import "std:string" as t;
        b:[u8;6]=[255,230,181,183,0,255];
        print(t::try_from_utf8_slice(borrow b[1..3]));
        print(t::try_from_utf8_slice(borrow b[1..5]));
        print(t::try_from_utf8_slice(borrow b[1..5]));"#;
    compare_saved_heap(
        src,
        "--string-heap-limit",
        "3",
        false,
        "Invalid{offset: 0}\n",
        "3",
    );
    compare_saved_heap(
        src,
        "--string-heap-limit",
        "4",
        true,
        "Invalid{offset: 0}\nOk{text: \"海\\0\"}\nOk{text: \"海\\0\"}\n",
        "3",
    );
}

fn compare_heap(src: &str, limit: &str, bytes: &str, ok: bool, expected: &str) {
    compare_saved_heap(src, limit, bytes, ok, expected, "1");
}

#[test]
fn saved_position_if_visits_the_same_readings_as_a_direct_loop() {
    let measurements = "
        fn over(sample: i64) -> bool { print(sample); return sample > 18; }
        readings: [i64; 5] = [17, 19, 23, 20, 26];";
    let direct = r#"import "std:option" as opt;
        fn first_over(borrow values: [i64]) -> opt::Option<i64> {
            for (mut i: i64 = 0; i < array_len(values); i = i + 1) {
                if over(values[i]) { return opt::Option::<i64>::Some { value: i }; }
            }
            return opt::Option::<i64>::None {};
        }"#;
    for src in [
        format!("{direct}\n{measurements}\nprint(first_over(borrow readings));"),
        format!(
            r#"import "std:collections::search" as items;
            {measurements}
            print(items::position_if(borrow readings, fn over));"#
        ),
    ] {
        // The two values before Some show exactly which calls to over ran, in order.
        compare_saved_heap(
            &src,
            "--array-heap-limit",
            "0",
            true,
            "17\n19\nSome{value: 1}\n",
            "2",
        );
    }
}

#[test]
fn saved_array_copies_in_nested_blocks_match_source() {
    let source = r#"
mut i: i64 = 0;
while i < 2 {
    if i == 0 {
        print(array_copy(["x","y"]));
    } else {
        for (mut j: i64 = 0; j < 1; j = j + 1) {
            print(array_copy(["a","b"]));
        }
    }
    i = i + 1;
}"#;
    compare_saved_heap(
        source,
        "--array-heap-limit",
        "32",
        true,
        "[\"x\", \"y\"]\n[\"a\", \"b\"]\n",
        "3",
    );
    compare_saved_heap(source, "--array-heap-limit", "31", false, "", "3");
}

fn compare_saved_heap(src: &str, limit: &str, bytes: &str, ok: bool, expected: &str, depth: &str) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("text.ceru"), src).unwrap();
    let source = cli(
        dir,
        &[
            "run",
            "text.ceru",
            "--call-depth-limit",
            depth,
            limit,
            bytes,
            "--trace",
            "source",
            "--diagnostic-format",
            "runtime-v1",
        ],
    );
    assert_eq!(source.stdout, expected.as_bytes(), "{source:?}");
    assert_eq!(source.status.success(), ok, "{source:?}");
    if !ok {
        assert!(String::from_utf8_lossy(&source.stderr).contains("allocation-limit-exceeded"));
    }
    for route in ["ir", "vm"] {
        let built = cli(
            dir,
            &[
                "build",
                route,
                "text.ceru",
                "--call-depth-limit",
                depth,
                limit,
                bytes,
                "--include-sources",
                "-o",
                route,
            ],
        );
        assert!(built.status.success(), "{built:?}");
        let trace = format!("{route}.trace");
        let replay = cli(
            dir,
            &[
                "run-image",
                route,
                route,
                "--diagnostic-format",
                "runtime-v1",
                "--trace",
                &trace,
            ],
        );
        assert_eq!(replay.status, source.status, "{replay:?}");
        assert_eq!(replay.stdout, source.stdout);
        assert_eq!(replay.stderr, source.stderr);
        assert_eq!(
            fs::read(dir.join(trace)).unwrap(),
            fs::read(dir.join("source")).unwrap()
        );
    }
}

#[test]
fn unsupported_aggregate_copies_stop_before_writing_an_image() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let src = r#"enum E{A{v:[[string;1];1]},B} x:=E::A{v:[[concat("a","b")]]};print(x);"#;
    fs::write(dir.join("record.ceru"), src).unwrap();
    assert!(cli(dir, &["run", "record.ceru"]).status.success());
    for route in ["ir", "vm"] {
        let built = cli(
            dir,
            &[
                "build",
                route,
                "record.ceru",
                "--include-sources",
                "-o",
                "image",
            ],
        );
        assert!(
            !built.status.success() && built.stdout.is_empty(),
            "{built:?}"
        );
        assert!(
            String::from_utf8_lossy(&built.stderr)
                .contains("unsupported managed field in enum payload"),
            "{built:?}"
        );
        assert!(!dir.join("image").exists());
    }
}

#[test]
fn standalone_images_keep_file_diagnostics_and_resolve_only_bundled_imports() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("local.ceru"), "pub fn x() -> i64 { return 1; }").unwrap();
    for (src, reason) in [
        ("print(missing);", "at in.ceru:1:7 (file=0)"),
        ("print(;", "at in.ceru:1:7 (file=0)"),
        (
            r#"import "std:net::tcp" as tcp; print(1);"#,
            "images do not support TCP",
        ),
        (
            "pub fn x() -> i64 { return 1; }",
            "public declarations require",
        ),
        (
            r#"import "local.ceru" as c; print(c::x());"#,
            "relative imports require",
        ),
        (
            r#"import "std:unknown" as c; print(1);"#,
            "unknown standard module",
        ),
    ] {
        fs::write(root.join("in.ceru"), src).unwrap();
        for route in ["ir", "vm"] {
            let result = cli(
                root,
                &["build", route, "in.ceru", "--include-sources", "-o", "out"],
            );
            assert!(!root.join("out").exists());
            assert!(
                !result.status.success() && result.stdout.is_empty(),
                "{result:?}"
            );
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(reason),
                "{result:?}"
            );
        }
    }
}

#[test]
fn bad_images_and_unsupported_inputs_reject_before_any_output() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("bad"), "not JSON").unwrap();
    fs::write(root.join("ok.ceru"), "print(3);").unwrap();
    fs::write(
        root.join("rank.ceru"),
        "print(5);items: = [[[[[[[[[1]]]]]]]]];print(items[0][0][0][0][0][0][0][0][0]);",
    )
    .unwrap();
    fs::write(
        root.join("imports.ceru"),
        "import \"std:time\" as t; print(1);",
    )
    .unwrap();
    for target in ["ir", "vm"] {
        for args in [
            vec![
                "build",
                target,
                "rank.ceru",
                "--include-sources",
                "-o",
                "test",
            ],
            vec![
                "build",
                target,
                "imports.ceru",
                "--include-sources",
                "--clock-samples-ns",
                "0",
                "-o",
                "test",
            ],
            vec!["build", target, "ok.ceru", "-o", "test"],
            vec!["run-image", target, "bad", "--trace", "test"],
            vec!["run-image", target, "bad", "--file-root", "."],
        ] {
            let out = cli(root, &args);
            assert!(
                !out.status.success() && out.stdout.is_empty(),
                "{args:?}: {out:?}"
            );
            assert!(!root.join("test").exists());
        }
    }
}

// Files emitted by master at 13ef31b1. A round trip with today's writer and
// reader would miss a field rename made in both places.
#[test]
fn read_existing_ir6_and_vm1_without_rebuilding() {
    const OLD_TRACE: &[u8] = include_bytes!("../fixtures/images/next.jsonl");
    for (route, bytes) in [
        (
            "ir",
            include_bytes!("../fixtures/images/next.ir6.json").as_slice(),
        ),
        (
            "vm",
            include_bytes!("../fixtures/images/next.vm1.json").as_slice(),
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("next.json"), bytes).unwrap();
        for record in [false, true] {
            let mut args = vec![
                "run-image",
                route,
                "next.json",
                "--diagnostic-format",
                "runtime-v1",
            ];
            if record {
                args.extend(["--trace", "events.jsonl"]);
            }
            let output = cli(dir, &args);
            assert_eq!(output.status.code(), Some(1), "{route}: {output:?}");
            assert_eq!(output.stdout, b"7\n");
            assert_eq!(
                output.stderr,
                b"cerune: runtime-v1 code=integer-overflow node=1 bytes=55..60\n"
            );
            let trace = dir.join("events.jsonl");
            if record {
                assert_eq!(fs::read(trace).unwrap(), OLD_TRACE);
            } else {
                assert!(!trace.exists());
            }
        }
    }
}
