//! Only the REPL reads these preferences. Project manifests and in-memory
//! compilation keep using the syntax profile supplied by their caller.
use cerune_lang::project::Syntax;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::{env, fs};

pub(crate) const USAGE: &str = "cerune repl syntax show | reset | set [--let optional|required|forbidden] [--infer optional|required|forbidden] [--blocks either|braces|indent] [--conditions either|parenthesized|bare] [--function-bodies either|block|expression]";

const FILE: &str = "repl-syntax.toml";
const MAX_BYTES: u64 = 4096;

// Keep the displayed and saved text suitable for use in Cerune.toml.
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    syntax: Syntax,
}

impl Settings {
    fn text(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| format!("cannot format REPL settings: {e}"))
    }
}

fn directory() -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".config")));
    match base {
        Some(path) if path.is_absolute() => Ok(Some(path.join("cerune"))),
        Some(_) => Err("REPL settings require an absolute user configuration directory".into()),
        None => Ok(None),
    }
}

fn file_error(e: io::Error) -> String {
    format!("cannot access REPL syntax settings: {e}")
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(file_error(e)),
    }
}

// Inspect both the Cerune directory and the file before opening them. A
// directory, link or device at the file location is never a settings file.
fn regular_file(path: &Path) -> Result<bool, String> {
    match metadata(path)? {
        Some(meta) if meta.is_file() => Ok(true),
        Some(_) => Err("REPL settings require a regular file".into()),
        None => Ok(false),
    }
}

fn read(dir: &Path) -> Result<Settings, String> {
    if metadata(dir)?.is_some_and(|m| !m.is_dir()) {
        return Err("invalid REPL configuration directory".into());
    }
    let path = dir.join(FILE);
    if !regular_file(&path)? {
        return Ok(Settings::default());
    }
    let mut text = String::new();
    let invalid =
        "invalid REPL syntax settings. Use cerune repl syntax reset to restore the defaults";
    let file = match fs::File::open(path) {
        Ok(file) => file,
        // A concurrent reset can remove the file after the metadata check.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(file_error(e)),
    };
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData {
                invalid.to_owned()
            } else {
                file_error(e)
            }
        })?;
    if text.len() as u64 > MAX_BYTES {
        return Err(invalid.into());
    }
    toml::from_str(&text).map_err(|_| invalid.into())
}

pub(super) fn load() -> Result<Syntax, String> {
    match directory()? {
        Some(dir) => Ok(read(&dir)?.syntax),
        None => Ok(Syntax::default()),
    }
}

#[cfg(any(unix, windows))]
fn update(fields: Option<BTreeMap<String, String>>) -> Result<(), String> {
    let dir = directory()?.ok_or("missing user configuration directory for REPL settings")?;
    if fields.is_none() && metadata(&dir)?.is_none() {
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(file_error)?;
    if !dir.symlink_metadata().map_err(file_error)?.is_dir() {
        return Err("invalid REPL configuration directory".into());
    }

    // The lock has a stable name across atomic replacements of the settings.
    // Hold it from reading the previous profile through saving the update.
    let lock_path = dir.join("repl-syntax.lock");
    regular_file(&lock_path)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(lock_path)
        .map_err(file_error)?;
    lock.lock().map_err(file_error)?;
    let path = dir.join(FILE);
    let Some(fields) = fields else {
        // Reset also recovers a malformed file, without parsing its contents.
        if regular_file(&path)? {
            fs::remove_file(path).map_err(file_error)?;
        }
        return Ok(());
    };
    let syntax = read(&dir)?.syntax.with_overrides(fields)?;
    let text = Settings { syntax }.text()?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(file_error)?;
    temp.write_all(text.as_bytes()).map_err(file_error)?;
    temp.as_file().sync_all().map_err(file_error)?;
    temp.persist(path).map_err(|e| file_error(e.error))?;
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn update(_: Option<BTreeMap<String, String>>) -> Result<(), String> {
    Err("saving REPL syntax settings requires Windows or Unix".into())
}

pub(super) fn command(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let usage = || format!("usage: {USAGE}");
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("show") if args.next().is_none() => {
            let settings = Settings { syntax: load()? };
            io::stdout()
                .write_all(settings.text()?.as_bytes())
                .map_err(|e| e.to_string())
        }
        Some("reset") if args.next().is_none() => update(None),
        Some("set") => {
            let mut fields = BTreeMap::new();
            while let Some(key) = args.next() {
                let key = match key.to_str() {
                    Some("--let") => "let",
                    Some("--infer") => "infer",
                    Some("--blocks") => "blocks",
                    Some("--conditions") => "conditions",
                    Some("--function-bodies") => "function_bodies",
                    _ => return Err(usage()),
                };
                let value = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .ok_or_else(usage)?;
                if fields.insert(key.to_owned(), value).is_some() {
                    return Err(format!("duplicate REPL syntax option: {key}"));
                }
            }
            if fields.is_empty() {
                return Err(usage());
            }
            // Check the values before creating the directory or lock. Apply
            // them to the latest settings only after acquiring the lock.
            Syntax::try_from(fields.clone())?;
            update(Some(fields))
        }
        _ => Err(usage()),
    }
}
