// The four scalars occupy 2, 1, 3 and 4 bytes. Check every byte and both sides.
pub const WALK: (&str, &str) = (
    r#"import "std:string::scalars" as s;
fn visit(count: i64, item: s::Scalar) -> i64 {
    print((count, item.value, item.start, item.end));
    return count + 1;
}
text: string = "é\0水🚀";
for (mut i: i64 = -1; i <= 11; i = i + 1) {
    print(s::next(text, i));
}
print(s::fold("", 7, fn visit));
print(s::fold(text, 7, fn visit));"#,
    concat!(
        "OutOfBounds{}\nValue{scalar: {value: 233, start: 0, end: 2}}\nInside{}\n",
        "Value{scalar: {value: 0, start: 2, end: 3}}\n",
        "Value{scalar: {value: 27700, start: 3, end: 6}}\nInside{}\nInside{}\n",
        "Value{scalar: {value: 128640, start: 6, end: 10}}\n",
        "Inside{}\nInside{}\nInside{}\nEnd{}\nOutOfBounds{}\n",
        "7\n",
        "(7, 233, 0, 2)\n(8, 0, 2, 3)\n",
        "(9, 27700, 3, 6)\n(10, 128640, 6, 10)\n11\n",
    ),
);

pub const STOP: &str = r#"import "std:string::scalars" as s;
const INPUT: string = "é\0🚀";
fn divide(state: i64, item: s::Scalar) -> i64 {
    print((state, item.value, item.start));
    return state / i64(item.value);
}
print(s::fold(INPUT, 466, fn divide));
print("after");"#;

pub fn check_stop(stdout: &[u8], record: &str) {
    assert_eq!(stdout, b"(466, 233, 0)\n(2, 0, 2)\n");
    let expression = "state / i64(item.value)";
    let start = STOP.find(expression).unwrap();
    let end = start + expression.len();
    assert!(
        record.starts_with("runtime-v1 code=division-by-zero node=")
            && record.ends_with(&format!(" file=1 bytes={start}..{end}")),
        "{record}"
    );
}
