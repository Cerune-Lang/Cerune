//! CLIと外部runtimeで共有する明示接続設定です。
#[cfg(target_os = "linux")]
use super::linux::{Linux as OsBackend, Target};
#[cfg(windows)]
use super::windows::{Target, Windows as OsBackend};
use super::{Limits, Processes};
use serde::Deserialize;
use std::{path::PathBuf, time::Duration};
#[cfg(not(any(windows, target_os = "linux")))]
#[path = "configuration/unsupported.rs"]
mod unsupported;
#[cfg(not(any(windows, target_os = "linux")))]
pub use unsupported::OsBackend;
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    #[serde(skip)]
    disabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    schema: String,
    platform: String,
    linux_supervisor: Option<PathBuf>,
    limits: ConfigLimits,
    transfer_bytes: usize,
    targets: Vec<Registration>,
}
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct ConfigLimits {
    arguments: usize,
    argument_bytes: usize,
    stdin_bytes: usize,
    output_bytes: usize,
    timeout_ms: u64,
    cleanup_timeout_ms: u64,
    #[serde(default, deserialize_with = "memory_limit")]
    memory_bytes: Option<std::num::NonZeroUsize>,
}
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
struct Registration {
    name: String,
    executable: PathBuf,
    directory: PathBuf,
    environment: Vec<(String, String)>,
}
// Missing means the host imposes no additional limit. Reject null and zero.
fn memory_limit<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<std::num::NonZeroUsize>, D::Error> {
    let bytes = std::num::NonZeroUsize::deserialize(de)?;
    if bytes.get() == usize::MAX {
        return Err(serde::de::Error::custom("reserved memory limit"));
    }
    Ok(Some(bytes))
}

impl Config {
    fn limits(&self) -> Result<Limits, String> {
        if self.schema != "cerune-process-v1" {
            return Err("process-config-v1: unsupported schema".into());
        }
        if self.platform != std::env::consts::OS {
            return Err("process-config-v1: platform does not match this host".into());
        }
        if self.limits.arguments > 4096 || self.limits.argument_bytes > 16384 {
            return Err("process-config-v1: argument limits exceed OS connection capacity".into());
        }
        if self.limits.timeout_ms == 0 || self.limits.cleanup_timeout_ms == 0 {
            return Err("process-config-v1: time limits must be positive".into());
        }
        Ok(Limits {
            arguments: self.limits.arguments,
            argument_bytes: self.limits.argument_bytes,
            stdin_bytes: self.limits.stdin_bytes,
            output_bytes: self.limits.output_bytes,
            timeout: Duration::from_millis(self.limits.timeout_ms),
            cleanup_timeout: Duration::from_millis(self.limits.cleanup_timeout_ms),
        })
    }
    #[cfg(any(windows, target_os = "linux"))]
    fn backend(self) -> Result<OsBackend, String> {
        let targets = self
            .targets
            .into_iter()
            .map(|r| Target {
                name: r.name,
                executable: r.executable,
                directory: r.directory,
                environment: r.environment,
            })
            .collect();
        #[cfg(windows)]
        {
            if self.linux_supervisor.is_some() {
                return Err(
                    "process-config-v1: linux_supervisor is not accepted on Windows".into(),
                );
            }
            OsBackend::new(targets, 0)
                .map(|mut os| {
                    os.memory_bytes = self.limits.memory_bytes;
                    os
                })
                .map_err(|e| format!("process-config-v1: invalid target registration ({e:?})"))
        }
        #[cfg(target_os = "linux")]
        {
            let supervisor = self
                .linux_supervisor
                .ok_or("process-config-v1: linux_supervisor is required on Linux")?;
            OsBackend::new(supervisor, targets, 0)
                .map(|mut os| {
                    os.memory_bytes = self.limits.memory_bytes;
                    os
                })
                .map_err(|e| {
                    format!("process-config-v1: invalid supervisor or target registration ({e:?})")
                })
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    fn backend(self) -> Result<OsBackend, String> {
        // 他OSでも構文は同じです。実行可能な接続は作りません。
        let _ = (
            self.linux_supervisor,
            self.limits.memory_bytes,
            self.targets,
        );
        Err("process-config-v1: unsupported host platform".into())
    }
}
pub fn decode(bytes: &[u8]) -> Result<(Processes<OsBackend>, usize), String> {
    decode_requested(bytes, None)
}

pub fn decode_requested(
    bytes: &[u8],
    names: Option<&std::collections::BTreeSet<String>>,
) -> Result<(Processes<OsBackend>, usize), String> {
    if bytes.len() > 1024 * 1024 {
        return Err("process-config-v1: configuration exceeds 1 MiB".into());
    }
    let mut config: Config = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "process-config-v1: invalid configuration at line {} column {}",
            e.line(),
            e.column()
        )
    })?;
    let limits = config.limits()?;
    if let Some(names) = names {
        config.targets.retain(|target| names.contains(&target.name));
    }
    let transfer_bytes = config.transfer_bytes;
    let mut processes = Processes::new(config.clone().backend()?, limits);
    processes.registration = Some(std::sync::Arc::new(config));
    Ok((processes, transfer_bytes))
}

impl Config {
    pub(crate) fn disabled(&self) -> bool {
        self.disabled.load(std::sync::atomic::Ordering::Acquire)
    }
    // Build OS objects on the worker thread. Only the filtered registrations
    // and copied request cross threads, never pending OS handles or VM values.
    pub(crate) fn run_task(
        &self,
        control: crate::runtime::task::Control,
        session: Option<super::session::Worker>,
        request: super::language_values::PreparedRequest,
        available: usize,
        origin: super::Origin,
        reservation: Result<(), super::ReservationError>,
    ) -> Option<super::Outcome> {
        let mut worker = Processes::new(self.clone().backend().ok()?, self.limits().ok()?);
        worker.task = Some(control);
        worker.session = session;
        let outcome = request
            .with_request(|req| {
                worker
                    .run_with_reservation(req, available, origin, || reservation)
                    .0
            })
            .ok();
        // A cancelled pipe can have an unknown final byte count even after
        // the OS has reclaimed every handle. The worker is never reused.
        let retired = worker.task.as_ref().is_some_and(|t| t.cancelled())
            && outcome.as_ref().is_some_and(cancelled_and_reaped);
        if worker.is_disabled() && !retired {
            self.disabled
                .store(true, std::sync::atomic::Ordering::Release);
        }
        outcome
    }
}

fn cancelled_and_reaped(outcome: &super::Outcome) -> bool {
    use super::{
        Cleanup, Code,
        transfers::{CancelReply, Completion, State},
    };
    let Some(snapshot) = outcome.transfers else {
        return false;
    };
    if !matches!(outcome.report.cleanup, Some(Cleanup::Complete { .. }))
        || outcome
            .report
            .failure
            .is_none_or(|failure| failure.code != Code::ProgressUnknown)
        || snapshot.protocol_failed
    {
        return false;
    }
    snapshot
        .operations
        .iter()
        .zip(snapshot.progress)
        .all(|(operation, progress)| {
            let Some(op) = operation else {
                return progress.known;
            };
            op.state == State::Terminal
                && (progress.known
                    || (op.cancel_requested
                        && matches!(
                            op.cancel_reply,
                            Some(CancelReply::Requested | CancelReply::TooLate)
                        )
                        && op.completion == Some(Completion::ProgressUnknown)))
        })
}
