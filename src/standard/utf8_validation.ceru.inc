{
    n: i64 = array_len(bytes);
    mut i: i64 = 0;
    // A group is all ASCII when no byte sets the high bit. Resume at the
    // start of a mixed group so the scalar checks keep the first error offset.
    while n - i >= 8 {
        if (bytes[i] | bytes[i+1] | bytes[i+2] | bytes[i+3] |
            bytes[i+4] | bytes[i+5] | bytes[i+6] | bytes[i+7]) >= 128u8 { break; }
        i = i + 8;
    }
    while i < n {
        b0: i64 = i64(bytes[i]);
        if b0 <= 127 {
            i = i + 1;
        } else if b0 >= 194 && b0 <= 223 {
            if i + 1 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            if b1 < 128 || b1 > 191 { return i; }
            i = i + 2;
        } else if b0 == 224 {
            if i + 2 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            if b1 < 160 || b1 > 191 || b2 < 128 || b2 > 191 { return i; }
            i = i + 3;
        } else if (b0 >= 225 && b0 <= 236) || (b0 >= 238 && b0 <= 239) {
            if i + 2 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            if b1 < 128 || b1 > 191 || b2 < 128 || b2 > 191 { return i; }
            i = i + 3;
        } else if b0 == 237 {
            if i + 2 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            // Reject UTF-16 surrogates U+D800..U+DFFF (b1 >= 0xA0)
            if b1 < 128 || b1 > 159 || b2 < 128 || b2 > 191 { return i; }
            i = i + 3;
        } else if b0 == 240 {
            if i + 3 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            b3: i64 = i64(bytes[i + 3]);
            if b1 < 144 || b1 > 191 || b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191 { return i; }
            i = i + 4;
        } else if b0 >= 241 && b0 <= 243 {
            if i + 3 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            b3: i64 = i64(bytes[i + 3]);
            if b1 < 128 || b1 > 191 || b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191 { return i; }
            i = i + 4;
        } else if b0 == 244 {
            if i + 3 >= n { return i; }
            b1: i64 = i64(bytes[i + 1]);
            b2: i64 = i64(bytes[i + 2]);
            b3: i64 = i64(bytes[i + 3]);
            // Reject > U+10FFFF (b1 >= 0x90)
            if b1 < 128 || b1 > 143 || b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191 { return i; }
            i = i + 4;
        } else {
            return i;
        }
    }
    return -1;
}
