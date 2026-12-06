use cerune_lang::runtime::net::Network;
use std::{collections::BTreeSet, path::PathBuf};

pub fn connect(
    path: Option<PathBuf>,
    names: Option<&BTreeSet<String>>,
) -> Result<Option<Network>, String> {
    let Some(path) = path else { return Ok(None) };
    let net = Network::load_config(&path)?;
    Ok(Some(match names {
        Some(names) => net.restrict_names(names),
        None => net,
    }))
}
