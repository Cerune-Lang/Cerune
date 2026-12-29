//! Compare stdout as bytes arrive. Keep the first offset, never the output text.
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum Ending {
    Lf,
    Crlf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LineEndingDifference {
    line: usize,
    expected: Ending,
    actual: Ending,
}

impl Ending {
    fn name(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }
}

impl std::fmt::Display for LineEndingDifference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "line {}, expected {}, got {}",
            self.line,
            self.expected.name(),
            self.actual.name()
        )
    }
}

// Both the test worker and the native pipe reader return only comparison
// metadata. An incomplete worker has no byte count.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Report {
    stdout_bytes: Option<u64>,
    first_difference: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stdout_line_ending: Option<LineEndingDifference>,
}

// The bytes before the first difference are identical in both streams.
// The offset can fall inside a UTF-8 character, so work on bytes throughout.
fn position(prefix: &[u8]) -> (usize, usize) {
    let mut line = 1;
    let mut start = 0;
    for (index, &byte) in prefix.iter().enumerate() {
        if byte == b'\n' {
            line += 1;
            start = index + 1;
        }
    }
    (line, prefix.len() - start + 1)
}

impl Report {
    pub(super) fn matched(&self) -> bool {
        self.stdout_bytes.is_some() && self.first_difference.is_none()
    }

    pub(super) fn message(&self, expected: &str) -> Option<String> {
        let offset = self.first_difference?;
        let message = format!("stdout differs at byte {offset}");
        if let Some(ending) = self.stdout_line_ending {
            return Some(format!("{message} ({ending})"));
        }
        let Some(prefix) = expected.as_bytes().get(..offset as usize) else {
            return Some(message);
        };
        let (line, byte) = position(prefix);
        let end = if self.stdout_bytes == Some(offset) {
            ", actual output ended"
        } else if offset == expected.len() as u64 {
            ", expected output ended"
        } else {
            ""
        };
        Some(format!("{message} (line {line}, byte {byte}{end})"))
    }
}

pub(super) struct Comparison<'a> {
    expected: &'a [u8],
    bytes: u64,
    difference: Option<usize>,
    pending_cr: bool,
    line_ending: Option<LineEndingDifference>,
}

impl<'a> Comparison<'a> {
    pub(super) fn new(expected: &'a [u8]) -> Self {
        Self {
            expected,
            bytes: 0,
            difference: None,
            pending_cr: false,
            line_ending: None,
        }
    }

    pub(super) fn finish(self) -> Report {
        let first_difference = self
            .difference
            .map(|i| i as u64)
            .or_else(|| (self.bytes < self.expected.len() as u64).then_some(self.bytes));
        Report {
            stdout_bytes: Some(self.bytes),
            first_difference,
            stdout_line_ending: self.line_ending,
        }
    }

    fn observe(&mut self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        let start = self.bytes as usize;
        self.bytes += chunk.len() as u64;
        if let Some(offset) = self.difference {
            // A CR at the end of a write is ambiguous until the next byte.
            if self.pending_cr {
                self.pending_cr = false;
                if chunk[0] == b'\n' {
                    self.record(offset, Ending::Lf, Ending::Crlf);
                }
            }
            return;
        }
        let rest = &self.expected[start..];
        if rest.starts_with(chunk) {
            return;
        }
        let matched = rest.iter().zip(chunk).take_while(|(a, b)| a == b).count();
        let offset = start + matched;
        self.difference = Some(offset);
        // An LF immediately after a shared CR is already part of a CRLF.
        if self.expected[..offset].ends_with(b"\r") {
            return;
        }
        match (&rest[matched..], &chunk[matched..]) {
            ([b'\r', b'\n', ..], [b'\n', ..]) => self.record(offset, Ending::Crlf, Ending::Lf),
            ([b'\n', ..], [b'\r', b'\n', ..]) => self.record(offset, Ending::Lf, Ending::Crlf),
            ([b'\n', ..], [b'\r']) => self.pending_cr = true,
            _ => {}
        }
    }

    fn record(&mut self, offset: usize, expected: Ending, actual: Ending) {
        let (line, _) = position(&self.expected[..offset]);
        self.line_ending = Some(LineEndingDifference {
            line,
            expected,
            actual,
        });
    }
}

impl Write for Comparison<'_> {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        self.observe(chunk);
        Ok(chunk.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_difference_is_independent_of_write_and_flush_positions() {
        for (expected, actual, offset, hint) in [
            ("x\n", "x\r\n", 1, Some("line 1, expected LF, got CRLF")),
            (
                "x\r\ny\n",
                "x\r\ny\r\n",
                4,
                Some("line 2, expected LF, got CRLF"),
            ),
            ("x\r\n", "x\n", 1, Some("line 1, expected CRLF, got LF")),
            ("x\n", "x\r", 1, None),
            ("x\n", "x\rz\n", 1, None),
            ("x\r\n", "x\r\r\n", 2, None),
            ("x\r\n", "x\r", 2, None),
            ("x", "x\r\n", 1, None),
            ("x\n", "y\r\n", 0, None),
        ] {
            let actual = actual.as_bytes();
            for split in 0..=actual.len() {
                let mut cmp = Comparison::new(expected.as_bytes());
                cmp.write_all(&actual[..split]).unwrap();
                cmp.flush().unwrap();
                cmp.observe(&[]);
                cmp.write_all(&actual[split..]).unwrap();
                let report = cmp.finish();
                assert_eq!(report.stdout_bytes, Some(actual.len() as u64));
                assert_eq!(report.first_difference, Some(offset));
                assert_eq!(
                    report.stdout_line_ending.map(|d| d.to_string()).as_deref(),
                    hint
                );
            }
        }
    }

    #[test]
    fn positions_count_shared_bytes_and_report_which_output_ended() {
        for (expected, actual, offset, detail) in [
            ("", "x", 0, "line 1, byte 1, expected output ended"),
            ("x", "", 0, "line 1, byte 1, actual output ended"),
            ("x\n", "x\nmore", 2, "line 2, byte 1, expected output ended"),
            ("x\r\n", "x\r", 2, "line 1, byte 3, actual output ended"),
            ("a\r\n\nx", "a\r\n\ny", 4, "line 3, byte 1"),
            ("x\ry", "x\rz", 2, "line 1, byte 3"),
            ("x\n", "x\r", 1, "line 1, byte 2"),
            ("桜\n\0あ", "桜\n\0い", 7, "line 2, byte 4"),
            ("x\ny", "x\nz\nmore", 2, "line 2, byte 1"),
        ] {
            let bytes = actual.as_bytes();
            for split in 0..=bytes.len() {
                let mut cmp = Comparison::new(expected.as_bytes());
                cmp.write_all(&bytes[..split]).unwrap();
                cmp.flush().unwrap();
                cmp.write_all(&bytes[split..]).unwrap();
                let report = cmp.finish();
                assert!(!report.matched());
                assert_eq!(
                    report.message(expected).unwrap(),
                    format!("stdout differs at byte {offset} ({detail})")
                );
                assert_eq!(
                    serde_json::to_value(report).unwrap(),
                    serde_json::json!({"first_difference":offset,"stdout_bytes":bytes.len()}),
                );
            }
        }
    }
}
