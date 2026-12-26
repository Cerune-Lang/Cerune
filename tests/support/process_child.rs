// CLI試験用。Ceruneの環境・引数・作業場所と生バイト転送を外部から確認します。
use std::io::{Read, Write};
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["session"] || args == ["partial"] || args == ["late"] || args == ["pressure"] {
        let mut input = std::io::stdin().lock();
        let mut command = [0; 5];
        input.read_exact(&mut command).unwrap();
        assert_eq!(&command, b"DEMO\n");
        let mut output = std::io::stdout().lock();
        if args == ["partial"] {
            output.write_all(b"part").unwrap();
            output.flush().unwrap();
            return;
        }
        if args == ["late"] {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        if args == ["pressure"] {
            std::io::stderr().write_all(&[b'e'; 131072]).unwrap();
        } else {
            std::io::stderr().write_all(b"test-err").unwrap();
        }
        output.write_all(b"probe-id\r\nnext\n").unwrap();
        output.flush().unwrap();
        assert_eq!(input.read(&mut [0]).unwrap(), 0);
        output.write_all(b"done\n").unwrap();
        output.flush().unwrap();
        std::process::exit(7);
    }
    if args == ["hold"] {
        std::fs::write("running-child", b"running").unwrap();
        std::thread::sleep(std::time::Duration::from_secs(20));
        return;
    }
    if args == ["wait-started"] {
        let started = std::time::Instant::now();
        while !std::path::Path::new("running-child").is_file() {
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        return;
    }
    if args.first().map(String::as_str) == Some("sleep") {
        std::thread::sleep(std::time::Duration::from_secs(20));
        return;
    }
    if args.first().map(String::as_str) == Some("check-memory") {
        // The registered test limit is 512 MiB. No pages are written.
        assert!(
            Vec::<u8>::new()
                .try_reserve_exact(513 * 1024 * 1024)
                .is_err()
        );
    }
    let bulk = args == ["bulk"];
    let empty = args == ["empty"];
    if !bulk && !empty && args.first().map(String::as_str) != Some("check-memory") {
        assert_eq!(args, ["echo", "", "日本語", "a\"b", "tail\\", "--"]);
    }
    assert_eq!(std::env::var("CERUNE_CHILD_VALUE").unwrap(), "日本語\r\n");
    assert!(std::env::var_os("CERUNE_PARENT_SENTINEL").is_none());
    assert_eq!(
        std::fs::read("child-directory-marker").unwrap(),
        b"registered cwd"
    );
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).unwrap();
    if bulk {
        assert_eq!(bytes.len(), 4097);
        assert!(bytes.iter().all(|b| *b == 255));
    } else if empty {
        assert!(bytes.is_empty());
    } else {
        assert_eq!(bytes, [255, 0, 13, 10]);
    }
    std::io::stdout().write_all(&bytes).unwrap();
    std::io::stderr().write_all(b"err\0\r\n").unwrap();
    std::process::exit(7);
}
