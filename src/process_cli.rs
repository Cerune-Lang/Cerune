//! 明示された設定だけで子プロセスを接続します。
use cerune_lang::runtime::process::Processes;
use std::{io::Read, path::PathBuf};

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) use cerune_lang::runtime::process::configuration::OsBackend;
#[cfg(target_os = "linux")]
pub(crate) use cerune_lang::runtime::process::linux::Linux as OsBackend;
#[cfg(windows)]
pub(crate) use cerune_lang::runtime::process::windows::Windows as OsBackend;
pub(super) type Connection = Option<(Processes<OsBackend>, usize)>;

pub fn connect(
    path: Option<PathBuf>,
    names: Option<&std::collections::BTreeSet<String>>,
) -> Result<Connection, String> {
    let Some(path) = path else { return Ok(None) };
    let file =
        std::fs::File::open(path).map_err(|_| "process-config-v1: cannot open configuration")?;
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "process-config-v1: cannot read configuration")?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err("process-config-v1: configuration exceeds 1 MiB".into());
    }
    cerune_lang::runtime::process::configuration::decode_requested(&bytes, names).map(Some)
}
