//! One monotonic time source per execution. Only a program read advances replay.
use std::time::Instant;

use super::trace::{Event, Site, Trace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Exhausted,
    OutOfRange,
    Reversed,
}

impl Error {
    /// Version 1 of the clock import reserves zero for success.
    pub const fn status(self) -> i32 {
        match self {
            Self::Exhausted => 1,
            Self::Reversed => 2,
            Self::OutOfRange => 3,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Exhausted => "clock-samples-exhausted",
            Self::OutOfRange => "clock-out-of-range",
            Self::Reversed => "clock-reversed",
        }
    }
}

#[derive(Debug)]
pub struct Clock {
    source: Source,
    previous: u64,
}

#[derive(Debug)]
enum Source {
    Live(Option<Instant>),
    Replay(std::vec::IntoIter<u64>),
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            source: Source::Live(None),
            previous: 0,
        }
    }
}

impl Clock {
    /// Replay elapsed nanoseconds from the first read, including that initial zero.
    pub fn replay(samples: Vec<u64>) -> Result<Self, &'static str> {
        if samples.first() != Some(&0) {
            return Err("clock samples must start at zero");
        }
        if samples.windows(2).any(|pair| pair[1] < pair[0]) {
            return Err("clock samples must be nondecreasing");
        }
        Ok(Self {
            source: Source::Replay(samples.into_iter()),
            previous: 0,
        })
    }

    /// Decimal samples accepted by the CLI and standalone hosts.
    pub fn parse_replay(values: &str) -> Result<Self, &'static str> {
        let mut samples = Vec::new();
        for value in values.split(',') {
            if samples.len() >= 10000 {
                return Err("--clock-samples-ns accepts at most 10000 readings");
            }
            if !value.bytes().all(|b| b.is_ascii_digit()) || value.is_empty() {
                return Err("--clock-samples-ns expects unsigned decimal integers");
            }
            samples.push(
                value
                    .parse::<u64>()
                    .map_err(|_| "--clock-samples-ns value exceeds u64")?,
            );
        }
        Self::replay(samples)
    }

    /// Consume exactly one reading. The caller supplies its source site to the trace.
    pub fn sample(&mut self) -> Result<u64, Error> {
        let ns = match &mut self.source {
            Source::Live(start) => {
                let now = Instant::now();
                let elapsed = now
                    .checked_duration_since(*start.get_or_insert(now))
                    .ok_or(Error::Reversed)?;
                u64::try_from(elapsed.as_nanos()).map_err(|_| Error::OutOfRange)?
            }
            Source::Replay(samples) => samples.next().ok_or(Error::Exhausted)?,
        };
        if ns < self.previous {
            return Err(Error::Reversed);
        }
        self.previous = ns;
        Ok(ns)
    }

    pub(crate) fn read(&mut self, site: Site, trace: Option<&mut Trace>) -> Result<u64, Error> {
        let ns = self.sample()?;
        if let Some(t) = trace {
            t.record(Event::Clock { ns, site });
        }
        Ok(ns)
    }
}
