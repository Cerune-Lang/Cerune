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
#[serde(tag = "abi", deny_unknown_fields)]
enum Function {
    C {
        name: String,
        library: PathBuf,
        symbol: String,
        parameters: Vec<String>,
        result: String,
    },
    #[serde(rename = "cerune-buffer-v1")]
    Buffer {
        name: String,
        library: PathBuf,
        symbol: String,
        #[serde(default)]
        context: String,
    },
    #[serde(rename = "cerune-owned-v1")]
    Owned {
        name: String,
        library: PathBuf,
        symbol: String,
        #[serde(default)]
        context: String,
        release: String,
    },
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
    /// Byte adapters must match abi/cerune_ffi_bytes_v1.h, respect all lengths,
    /// never retain borrowed pointers and initialize the reported output.
    /// Non-null C outputs must be unique, readable until release, and accepted
    /// by the registered release function even after partial failure.
    pub unsafe fn from_config(bytes: &[u8], permit: impl Fn(&str) -> bool) -> Result<Self, Error> {
        let config: Config = serde_json::from_slice(bytes).map_err(|_| Error::InvalidConfig)?;
        if config.schema != "cerune-ffi-v1" {
            return Err(Error::InvalidConfig);
        }
        let mut registry = Self::default();
        for f in config.functions {
            let (name, library, symbol, context, release) = match f {
                Function::C {
                    name,
                    library,
                    symbol,
                    parameters,
                    result,
                } => {
                    let signature = Signature {
                        parameters: parameters
                            .iter()
                            .map(|p| numeric(p))
                            .collect::<Result<_, _>>()?,
                        result: match result.as_str() {
                            "void" => None,
                            name => Some(numeric(name)?),
                        },
                    };
                    let allowed = permit(&name);
                    let binding = Binding {
                        name,
                        library,
                        symbol,
                        signature,
                    };
                    // SAFETY: the host supplies all prototypes and grants.
                    unsafe {
                        registry.register(binding, allowed)?;
                    }
                    continue;
                }
                Function::Buffer {
                    name,
                    library,
                    symbol,
                    context,
                } => (name, library, symbol, context, None),
                Function::Owned {
                    name,
                    library,
                    symbol,
                    context,
                    release,
                } => {
                    if !super::valid(&release) || symbol == release {
                        return Err(Error::InvalidRegistration);
                    }
                    (name, library, symbol, context, Some(release))
                }
            };
            let allowed = permit(&name);
            let context =
                std::ffi::CString::new(context).map_err(|_| Error::InvalidRegistration)?;
            registry.insert(
                name,
                library,
                symbol,
                allowed,
                super::Target::Bytes { context, release },
            )?;
        }
        Ok(registry)
    }
}
