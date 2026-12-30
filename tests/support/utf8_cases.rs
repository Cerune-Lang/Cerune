pub const DYNAMIC: (&str, &str) = (
    r#"import "std:string" as s;
mut data: [u8] = array_copy([255u8, 65u8, 0u8, 230u8, 176u8, 180u8, 255u8]);
match s::try_from_utf8_slice(borrow data[1..6]) {
    s::FromUtf8::Ok { text: t } => {
        data[1] = 88u8;
        print(t == "A\0水");
    },
    s::FromUtf8::Invalid { offset: at } => { print(at); },
}
print(s::try_from_utf8_slice(borrow data[2..5]));"#,
    "true\nInvalid{offset: 1}\n",
);

pub const FIXED: (&str, &str) = (
    r#"import "std:string" as s;
fn decode(borrow bytes: [u8]) -> string {
    match s::try_from_utf8_slice(borrow bytes[1..7]) {
        s::FromUtf8::Ok { text: t } => { return t; },
        s::FromUtf8::Invalid { offset: bad } => { print(bad); return "bad"; },
    }
}
mut packet: [u8; 9] = [255u8, 255u8, 230u8, 176u8, 180u8, 0u8, 13u8, 10u8, 255u8];
saved: string = decode(borrow packet[1..9]);
packet[2] = 88u8;
print(saved == "水\0\r\n");
print(saved);
print(s::validate_utf8_slice(borrow packet[3..8]));
print(s::try_from_utf8_slice(borrow packet[8..9]));
print(s::validate_utf8_slice(borrow packet[9..9]));
print(s::try_from_utf8_slice(borrow packet[9..9]));
chunk: [u8; 8] = [99u8, 65u8, 240u8, 159u8, 154u8, 128u8, 66u8, 129u8];
print(s::try_from_utf8_slice(borrow chunk[1..5]));
print(s::try_from_utf8_slice(borrow chunk[1..6]));
print(s::try_from_utf8_slice(borrow chunk[1..8]));
print(saved == "水\0\r\n");"#,
    "true\n水\0\r\n\n0\nInvalid{offset: 0}\n-1\nOk{text: \"\"}\nInvalid{offset: 1}\nOk{text: \"A🚀\"}\nInvalid{offset: 6}\ntrue\n",
);

// The five string slots use 80 bytes. The 17-byte result needs 136 bytes of
// scratch space, and the four bytes of the first dynamic part stay live.
pub const JOIN: (&str, &str) = (
    r#"import "std:string" as s;
mut parts: [string] = array_copy(["left", concat("海", "\0"), "", "e\u{301}🚀", "right"]);
print("before");
saved: string = s::join(borrow parts[1..4], "・");
parts[1] = "new";
print(saved);"#,
    "before\n海\0・・e\u{301}🚀\n",
);

// The first replacement produces 14 UTF-8 bytes in 14 dynamic u8 slots (112 bytes).
pub const EDIT: (&str, &str) = (
    r#"import "std:string::edit" as edit;
import "std:result" as result;

fn show(text: string, needle: string, replacement: string) -> void {
    match edit::replace_all(text, needle, replacement) {
        result::Result::<string, edit::ReplaceError>::Ok { value: output } => { print(output); },
        result::Result::<string, edit::ReplaceError>::Err { error: reason } => { print(reason); },
    }
}

print("before");
show("海x\0x\r\n", "x", "🚀");
print(edit::contains("海\0🚀", "\0🚀"));
print(edit::trim_ascii("\u{b}\t水 \0é\r\n\u{c}"));
show("aaaaa", "aa", "x");
show("aba", "a", "aa");
show("a\0\0b", "\0", "");
show("🚀海🚀", "🚀", "e\u{301}");
show("abc", "", "x");"#,
    "before\n海🚀\0🚀\r\n\ntrue\n水 \0é\nxxa\naabaa\nab\ne\u{301}海e\u{301}\nEmptyNeedle{}\n",
);

// Neither the caller nor the range operations need a dynamic array or string.
pub const RANGE: (&str, &str) = (
    r#"import "std:string" as s;
line: string = "前海\0\r\n海🚀";
print(s::range_equals(line, 3, 9, "海\0\r\n"));
print(s::range_equals(line, 9, 16, "海"));
print(s::range_equals("e\u{301}", 0, 3, "é"));
print(s::find_in(line, 6, 12, "海"));
print(s::find_in(line, 6, 9, "海"));
print(s::find_in(line, 6, 12, "海🚀"));
print(s::find_in(line, 12, 16, "🚀"));
print(s::find_in(line, 16, 16, ""));
print(s::find_in(line, 13, 13, ""));
print(s::valid_range(line, -9223372036854775808, 9223372036854775807));
print(s::range_equals(line, 9223372036854775807, -9223372036854775808, ""));
print(s::find_in(line, 1, 9223372036854775807, "海"));"#,
    "true\nfalse\nfalse\nSome{value: 9}\nNone{}\nNone{}\nSome{value: 12}\nSome{value: 16}\nNone{}\nfalse\nfalse\nNone{}\n",
);
