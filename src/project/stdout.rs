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
pub(super) struct LineEndingDifference {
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

pub(super) struct Comparison<'a> {
    expected: &'a [u8],
    pub(super) bytes: u64,
    difference: Option<usize>,
    pending_cr: bool,
    pub(super) line_ending: Option<LineEndingDifference>,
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

    pub(super) fn first_difference(&self) -> Option<u64> {
        self.difference
            .map(|i| i as u64)
            .or_else(|| (self.bytes < self.expected.len() as u64).then_some(self.bytes))
    }

    pub(super) fn observe(&mut self, chunk: &[u8]) {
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
        let line = 1 + self.expected[..offset]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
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
                assert_eq!(cmp.bytes, actual.len() as u64);
                assert_eq!(cmp.first_difference(), Some(offset));
                assert_eq!(cmp.line_ending.map(|d| d.to_string()).as_deref(), hint);
            }
        }
    }
}
