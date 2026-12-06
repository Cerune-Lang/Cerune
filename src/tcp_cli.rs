use cerune_lang::runtime::net::Network;
use std::{collections::BTreeSet, io::Read, path::PathBuf};

pub fn connect(
    path: Option<PathBuf>,
    names: Option<&BTreeSet<String>>,
) -> Result<Option<Network>, String> {
    let Some(path) = path else { return Ok(None) };
    let file = std::fs::File::open(path).map_err(|_| "tcp-config-v1: cannot open configuration")?;
    let mut bytes = Vec::new();
    file.take(Network::MAX_CONFIG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "tcp-config-v1: cannot read configuration")?;
    let net = Network::from_config(&bytes).map_err(|e| format!("tcp-config-v1: {e}"))?;
    Ok(Some(match names {
        Some(names) => net.restrict_names(names),
        None => net,
    }))
}
