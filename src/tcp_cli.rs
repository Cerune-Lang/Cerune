use cerune_lang::project::permissions::Requests;
use cerune_lang::runtime::net::Network;
use std::path::PathBuf;

pub fn connect(
    path: Option<PathBuf>,
    requests: Option<&Requests>,
) -> Result<Option<Network>, String> {
    let Some(path) = path else { return Ok(None) };
    let net = Network::load_config(&path)?;
    Ok(Some(match requests {
        Some(r) => net.restrict_roles(&r.tcp_targets, &r.tcp_listeners),
        None => net,
    }))
}
