//! Install only the files recorded in the adjacent, versioned offline kit.
use crate::native_release::hash_reader;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod user;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub const USER_USAGE: &str = "cerune install --user [--path]\ncerune uninstall --user\n";
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub const USER_USAGE: &str = "";

const MANIFEST: &str = "cerune-kit.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const USAGE: &str =
    "usage: cerune install <new-directory> [--without-gui] [--without-process-runtime]";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Kit {
    schema: String,
    version: String,
    target: String,
    files: BTreeMap<String, String>,
}

fn host() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        _ => None,
    }
}

fn regular(path: &Path, dir: bool) -> io::Result<()> {
    let meta = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("unexpected reparse point"));
        }
    }
    if (dir && meta.is_dir()) || (!dir && meta.is_file()) {
        Ok(())
    } else {
        Err(io::Error::other("expected a regular file or directory"))
    }
}

fn check_name(name: &str) -> io::Result<()> {
    if name.eq_ignore_ascii_case(MANIFEST)
        || name.split('/').any(|part| {
            part.is_empty() || part.ends_with(['.', ' ']) || part.contains(['\\', ':', '\0'])
        })
    {
        return Err(io::Error::other("invalid kit path"));
    }
    Ok(())
}

impl Kit {
    fn load(root: &Path) -> io::Result<Self> {
        Self::verify(root, Some(VERSION))
    }

    // A user upgrade checks the installed version against its own receipt.
    fn verify(root: &Path, version: Option<&str>) -> io::Result<Self> {
        let path = root.join(MANIFEST);
        regular(&path, false)?;
        let kit: Self = serde_json::from_reader(File::open(path)?)?;
        if kit.schema != "cerune-kit-v1"
            || version.is_some_and(|v| kit.version != v)
            || Some(kit.target.as_str()) != host()
        {
            return Err(io::Error::other(
                "incompatible kit schema, version or target",
            ));
        }
        let compiler = format!("cerune{}", std::env::consts::EXE_SUFFIX);
        if !kit.files.contains_key(&compiler) {
            return Err(io::Error::other("missing compiler entry"));
        }
        for (name, expected) in &kit.files {
            check_name(name)?;
            let mut path = root.to_owned();
            let mut parts = name.split('/').peekable();
            while let Some(part) = parts.next() {
                path.push(part);
                regular(&path, parts.peek().is_some())
                    .map_err(|e| io::Error::other(format!("{name}: {e}")))?;
            }
            if hash_reader(File::open(path)?)? != *expected {
                return Err(io::Error::other(format!("SHA-256 mismatch: {name}")));
            }
        }
        Ok(kit)
    }

    fn install(&self, root: &Path, dest: &Path) -> io::Result<()> {
        fs::create_dir(dest)?;
        for (name, expected) in &self.files {
            let mut from = File::open(root.join(name))?;
            let target = dest.join(name);
            let mut parent = dest.to_owned();
            for folder in name.split('/').take(name.matches('/').count()) {
                parent.push(folder);
                match fs::create_dir(&parent) {
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => regular(&parent, true)?,
                    other => other?,
                }
            }
            let mut out = File::create_new(&target)?;
            io::copy(&mut from, &mut out)?;
            out.set_permissions(from.metadata()?.permissions())?;
            drop(out);
            if hash_reader(File::open(&target)?)? != *expected {
                return Err(io::Error::other(format!("installed file mismatch: {name}")));
            }
        }
        // A partial installation must never receive a successful receipt.
        let mut receipt = File::create_new(dest.join(MANIFEST))?;
        receipt.write_all(&serde_json::to_vec_pretty(self)?)
    }
}

fn execute(install: bool, mut args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    // macOS may report the link in bin rather than the executable in kit.
    #[cfg(unix)]
    let exe = exe.canonicalize()?;
    let root = exe.parent().unwrap().to_owned();
    if install {
        let dest = args.next();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if dest.as_deref() == Some(std::ffi::OsStr::new("--user")) {
            let path = match args.next() {
                None => false,
                Some(flag) if flag == "--path" && args.next().is_none() => true,
                _ => return Err(io::Error::other("usage: cerune install --user [--path]")),
            };
            return user::install(&root, path);
        }
        let dest = dest
            .filter(|p| !p.is_empty() && !p.to_string_lossy().starts_with('-'))
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other(USAGE))?;
        let (mut gui, mut runtime) = (true, true);
        for flag in args {
            match flag.to_str() {
                Some("--without-gui") if gui => gui = false,
                Some("--without-process-runtime") if runtime => runtime = false,
                _ => return Err(io::Error::other(USAGE)),
            }
        }
        if !root.join(MANIFEST).try_exists()? {
            return Err(io::Error::other(
                "run install with the cerune executable in the extracted cerune-kit archive",
            ));
        }
        let mut kit = Kit::load(&root)?;
        kit.files.retain(|name, _| {
            (gui || !name.starts_with("gui/")) && (runtime || !name.starts_with("process-runtime/"))
        });
        kit.install(&root, &dest)?;
        println!(
            "Cerune {VERSION} installed in {} ({} files)",
            dest.display(),
            kit.files.len()
        );
    } else {
        if args.next().is_some() {
            return Err(io::Error::other("usage: cerune doctor"));
        }
        println!(
            "Cerune {VERSION} ({}/{})",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        println!("sqlite: {}", cfg!(feature = "sqlite"));
        println!("compute-gpu: {}", cfg!(feature = "gpu"));
        if !root.join(MANIFEST).try_exists()? {
            println!("kit: no adjacent {MANIFEST}; standalone compiler, files not verified");
            return Ok(());
        }
        let kit = Kit::load(&root)?;
        println!("kit: {} ({} files verified)", kit.target, kit.files.len());
        for component in ["gui", "process-runtime"] {
            let present = kit
                .files
                .keys()
                .any(|x| x.starts_with(&format!("{component}/")));
            println!(
                "{component}: {}",
                if present {
                    "installed"
                } else {
                    "not installed"
                }
            );
        }
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn uninstall(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    if !args.next().is_some_and(|arg| arg == "--user") || args.next().is_some() {
        return Err("usage: cerune uninstall --user".into());
    }
    user::uninstall().map_err(|e| format!("uninstall: {e}"))
}

pub fn run(install: bool, args: impl Iterator<Item = OsString>) -> Result<(), String> {
    execute(install, args)
        .map_err(|e| format!("{}: {e}", if install { "install" } else { "doctor" }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn kit_names_are_relative_and_cannot_replace_the_receipt() {
        for bad in [
            "",
            ".",
            "../other",
            "/foo",
            "x//y",
            "a/../b",
            "C:/foo",
            "x\\y",
            "x:stream",
            "cerune-kit.json",
        ] {
            assert!(super::check_name(bad).is_err(), "{bad}");
        }
        super::check_name("gui/gallery/koi.ceru").unwrap();
    }
}
