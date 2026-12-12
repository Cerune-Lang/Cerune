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
pub fn connect(
    path: PathBuf,
    requested: Option<cerune_lang::runtime::db::Permissions>,
) -> Result<cerune_lang::runtime::db::sqlite::Database, String> {
    cerune_lang::runtime::db::sqlite::open_requested_config_file(&path, requested)
}
