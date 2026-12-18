//! Keep one handle per listing. Recheck the bytes delivered to the package
//! against the digest computed before the output directory existed.
use super::{SSA, open_input};
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    fs::File,
    io::{self, BufReader, Read, Seek, Write},
    path::Path,
};

pub(super) const TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const LISTING: u64 = 2 * 1024 * 1024 * 1024;
const ORIGINS: u64 = 256 * 1024 * 1024;

fn is_optimized_listing(name: &str) -> bool {
    cerune_lang::mir::ssa::Pass::ALL.into_iter().any(|pass| {
        let [listing, map, _] = crate::ssa_cli::files(pass);
        name == listing || name == map
    })
}

pub(super) fn limit(name: &str) -> Option<u64> {
    match name {
        "program.origins.json" => Some(ORIGINS),
        "program.ceir"
        | "program.mir.txt"
        | "program.lir.txt"
        | "program.origins.s"
        | "program.machine.txt"
        | "program.object-map.txt"
        | "program.link.map" => Some(LISTING),
        _ if SSA.contains(&name) || is_optimized_listing(name) => Some(LISTING),
        _ => None,
    }
}

pub(super) struct Report {
    file: File,
    pub size: u64,
    pub digest: String,
}

impl Report {
    pub(super) fn inspect(path: &Path, limit: u64, remaining: &mut u64) -> Result<Self, String> {
        let (mut file, size) = open_input(path, limit, *remaining)?;
        let digest = read_exactly(&mut file, size, |input| {
            if path.ends_with("program.origins.json") {
                serde_json::from_reader::<_, JsonValue>(BufReader::with_capacity(65536, input))
                    .map_err(|e| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("invalid build JSON: {e}"),
                        )
                    })?;
            } else {
                io::copy(input, &mut io::sink())?;
            }
            Ok(())
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
        *remaining -= size;
        Ok(Self { file, size, digest })
    }

    pub(super) fn copy_to(&mut self, mut output: impl Write) -> io::Result<()> {
        self.file.rewind()?;
        let digest = read_exactly(&mut self.file, self.size, |input| {
            io::copy(input, &mut output)?;
            output.flush()
        })?;
        if digest != self.digest {
            return Err(io::Error::other("release input changed after validation"));
        }
        Ok(())
    }
}

// Read at most one extra byte so a file growing during either pass cannot
// consume unbounded work. Count and hash the very bytes the consumer sees.
fn read_exactly(
    file: &mut File,
    size: u64,
    consume: impl FnOnce(&mut dyn Read) -> io::Result<()>,
) -> io::Result<String> {
    let mut reader = HashReader {
        input: file.take(size),
        hash: Sha256::new(),
    };
    consume(&mut reader)?;
    if reader.input.limit() != 0 || reader.input.get_mut().read(&mut [0])? != 0 {
        return Err(io::Error::other(
            "release input size changed during packaging",
        ));
    }
    Ok(super::hex_digest(&reader.hash.finalize()))
}

struct HashReader<R> {
    input: R,
    hash: Sha256,
}

impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
}

// Walk the entire document through serde_json's normal value parser. In
// particular, validate UTF-8, escapes, numeric range and nesting even for
// fields we do not interpret. Drop each value before reading the next one.
struct JsonValue;

impl<'de> Deserialize<'de> for JsonValue {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        decoder.deserialize_any(Self)
    }
}

impl<'de> Visitor<'de> for JsonValue {
    type Value = Self;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self, A::Error> {
        while items.next_element::<Self>()?.is_some() {}
        Ok(self)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self, A::Error> {
        while entries.next_entry::<Self, Self>()?.is_some() {}
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn report_limits_count_bytes_and_preserve_remaining_space_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.machine.txt");
        fs::write(&path, b"abc").unwrap();
        let mut remaining = 5;
        let first = Report::inspect(&path, 3, &mut remaining).unwrap();
        assert_eq!(first.size, 3);
        assert_eq!(remaining, 2);
        let error = Report::inspect(&path, 3, &mut remaining).err().unwrap();
        assert!(
            error.contains("program.machine.txt") && error.contains("3 bytes, 2 bytes remaining")
        );
        assert_eq!(remaining, 2);
        let error = Report::inspect(&path, 2, &mut remaining).err().unwrap();
        assert!(error.contains("3 bytes, file limit 2 bytes"));
        assert_eq!(remaining, 2);
        fs::write(&path, b"xy").unwrap();
        Report::inspect(&path, 3, &mut remaining).unwrap();
        assert_eq!(remaining, 0);
        assert_eq!(limit("program.o"), None);
        assert_eq!(limit("runtime.json"), None);
        assert_eq!(limit("program.ssa-map.txt"), Some(LISTING));
        assert_eq!(limit("program.origins.json"), Some(ORIGINS));
    }

    #[test]
    fn each_optimization_streams_its_ssa_and_map_but_keeps_the_json_limit() {
        for pass in cerune_lang::mir::ssa::Pass::ALL {
            let [listing, map, evidence] = crate::ssa_cli::files(pass);
            assert_eq!(limit(listing), Some(LISTING), "{listing}");
            assert_eq!(limit(map), Some(LISTING), "{map}");
            assert_eq!(limit(evidence), None, "{evidence}");
        }
        assert_eq!(limit("program.unknown.ssa.txt"), None);
        assert_eq!(limit("program.unknown.ssa-map.txt"), None);
    }

    #[test]
    fn changed_contents_size_or_failed_write_cannot_pass_the_second_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.machine.txt");
        fs::write(&path, b"abc").unwrap();
        let mut remaining = 3;
        let mut report = Report::inspect(&path, 3, &mut remaining).unwrap();
        assert_eq!(report.digest, super::super::hash(b"abc"));
        let mut short = [0; 2];
        let failure = report.copy_to(&mut short[..]).unwrap_err();
        assert_eq!(failure.kind(), io::ErrorKind::WriteZero);
        assert_eq!(&short, b"ab");
        let mut copy = Vec::new();
        report.copy_to(&mut copy).unwrap();
        assert_eq!(&copy, b"abc");
        for changed in ["xyz", "ab", "abcd"] {
            fs::write(&path, changed).unwrap();
            let failure = report.copy_to(io::sink()).unwrap_err();
            assert!(failure.to_string().contains("changed"));
        }
    }

    #[test]
    fn replacement_at_the_original_path_does_not_change_the_open_report() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.lir.txt");
        fs::write(&path, b"once").unwrap();
        let mut remaining = 4;
        let mut report = Report::inspect(&path, 4, &mut remaining).unwrap();
        fs::rename(&path, dir.path().join("prior")).unwrap();
        fs::write(&path, b"next").unwrap();
        let mut copy = Vec::new();
        report.copy_to(&mut copy).unwrap();
        assert_eq!(&copy, b"once");
    }

    #[test]
    fn origins_keep_full_json_syntax_and_utf8_checks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("program.origins.json");
        let deeper = format!("{}0{}", "[".repeat(129), "]".repeat(129));
        for bytes in [
            br#"{"a":[true,null,"x",-2,0,1.5,{"tag":"\u2605"}]}"#.as_slice(),
            br#"{"key":"\ud800"}"#,
            br#"{"key":1e999}"#,
            b"{\"key\":\"\xff\"}",
            b"{\"\xff\":0}",
            b"{\"key\": [1,]}",
            b"{} []",
            deeper.as_bytes(),
            b"",
        ] {
            fs::write(&path, bytes).unwrap();
            let mut remaining = TOTAL;
            let report = Report::inspect(&path, ORIGINS, &mut remaining);
            assert_eq!(
                report.is_ok(),
                serde_json::from_slice::<serde_json::Value>(bytes).is_ok(),
                "{bytes:?}"
            );
            if let Ok(report) = report {
                assert_eq!(report.digest, super::super::hash(bytes));
            } else {
                assert_eq!(remaining, TOTAL);
            }
        }
    }
}
