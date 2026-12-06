use std::path::PathBuf;

pub fn parse(args: Vec<String>) -> Result<(Vec<String>, Option<PathBuf>), String> {
    let mut rest = Vec::new();
    let mut config = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg != "--db-config" {
            rest.push(arg);
            continue;
        }
        if config.is_some() {
            return Err("duplicate --db-config".into());
        }
        let path = args
            .next()
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
            .ok_or("--db-config requires a JSON file")?;
        config = Some(PathBuf::from(path));
    }
    Ok((rest, config))
}

#[cfg(feature = "sqlite")]
pub fn connect(path: PathBuf) -> Result<cerune_lang::runtime::db::sqlite::Database, String> {
    use cerune_lang::runtime::db::{Limits, Permissions, sqlite::Database};
    use std::io::Read;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Config {
        schema: String,
        path: PathBuf,
        permissions: Permissions,
        limits: Limits,
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(65_537).read_to_end(&mut bytes))
        .map_err(|_| "db-config-v1: cannot read configuration")?;
    if bytes.len() > 65_536 {
        return Err("db-config-v1: configuration exceeds 64 KiB".into());
    }
    let c: Config =
        serde_json::from_slice(&bytes).map_err(|_| "db-config-v1: invalid configuration")?;
    if c.schema != "cerune-sqlite-config-v1" {
        return Err("db-config-v1: unsupported schema".into());
    }
    Database::open_existing(&c.path, c.permissions, c.limits).map_err(|_| {
        "db-config-v1: expected an accessible existing database at an absolute path".into()
    })
}
