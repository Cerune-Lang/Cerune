use super::{Binding, Error, I, N, Registry, Signature};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    functions: Vec<Function>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    name: String,
    library: PathBuf,
    symbol: String,
    abi: String,
    parameters: Vec<String>,
    result: String,
}

fn numeric(name: &str) -> Result<N, Error> {
    match name {
        "f32" => Ok(N::F32),
        "f64" => Ok(N::F64),
        _ => I::from_name(name)
            .map(N::Integer)
            .ok_or(Error::InvalidRegistration),
    }
}

impl Registry {
    /// Prepare a trusted configuration. The host may further narrow its grants.
    /// Parsing never loads a library. Reject the entire list on the first error.
    ///
    /// # Safety
    /// All entries must meet [Registry::register]'s requirements. The execution
    /// host must obtain this configuration independently from the Cerune source.
    pub unsafe fn from_config(bytes: &[u8], permit: impl Fn(&str) -> bool) -> Result<Self, Error> {
        let config: Config = serde_json::from_slice(bytes).map_err(|_| Error::InvalidConfig)?;
        if config.schema != "cerune-ffi-v1" {
            return Err(Error::InvalidConfig);
        }
        let mut registry = Self::default();
        for f in config.functions {
            if f.abi != "C" {
                return Err(Error::InvalidRegistration);
            }
            let signature = Signature {
                parameters: f
                    .parameters
                    .iter()
                    .map(|p| numeric(p))
                    .collect::<Result<_, _>>()?,
                result: match f.result.as_str() {
                    "void" => None,
                    name => Some(numeric(name)?),
                },
            };
            let allowed = permit(&f.name);
            let binding = Binding {
                name: f.name,
                library: f.library,
                symbol: f.symbol,
                signature,
            };
            // SAFETY: the host supplies all prototypes and grants.
            unsafe {
                registry.register(binding, allowed)?;
            }
        }
        Ok(registry)
    }
}
