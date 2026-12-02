use std::{fs, path::Path, process::Output};

pub(super) const SOURCE: &str = include_str!("../../examples/files/little_endian_fields.ceru");

pub(super) fn check(root: &Path, run: impl Fn() -> Output) {
    let input = b"\0ab\rCDEF\n12345678\xff";
    let expected = [
        0x00, 0x34, 0x12, 0x0d, 0xef, 0xcd, 0xab, 0x89, 0x0a, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba,
        0xdc, 0xfe, 0xff,
    ];
    let source = root.join("input.bin");
    let destination = root.join("fields.bin");
    for len in [16, 17, input.len()] {
        fs::write(&source, &input[..len]).unwrap();
        let out = run();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert_eq!(fs::read(&source).unwrap(), &input[..len]);
        if len == 16 {
            assert_eq!(out.stdout, b"expected at least 17 bytes\n");
            assert!(!destination.try_exists().unwrap());
        } else {
            assert_eq!(out.stdout, b"wrote fields.bin\n");
            assert_eq!(fs::read(&destination).unwrap(), &expected[..len]);
            fs::remove_file(&destination).unwrap();
        }
    }
}
