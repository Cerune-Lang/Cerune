//! The compiler, GUI and their resources move together. A receipt and two
//! relative links identify a complete user install, including its shell edits.
use super::{Kit, MANIFEST, VERSION, hash_reader, regular};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, symlink};
use std::path::{Path, PathBuf};

mod profile;

const RECEIPT: &str = "cerune-user.json";
const SCHEMA: &str = "cerune-user-v1";
const LINKS: [(&str, &str); 2] = [
    ("cerune", "../kit/cerune"),
    ("cerune-gui", "../kit/gui/cerune-gui"),
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema: String,
    manifest_sha256: String,
    // True when this installation created the startup file.
    profiles: BTreeMap<String, bool>,
}

fn home() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("set HOME to your home directory"))?;
    if !home.is_absolute()
        || home.parent().is_none()
        || home
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        || home.as_os_str().as_encoded_bytes().contains(&b':')
    {
        return Err(io::Error::other(
            "expected an absolute home directory usable in PATH",
        ));
    }
    regular(&home, true)?;
    Ok(home)
}

fn modified(path: &Path) -> io::Error {
    io::Error::other(format!(
        "unexpected or modified file at {}; check it before retrying",
        path.display()
    ))
}

fn existing(root: &Path) -> io::Result<Option<Receipt>> {
    match regular(root, true) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    }
    let file = root.join(RECEIPT);
    regular(&file, false).map_err(|_| modified(root))?;
    let receipt: Receipt = serde_json::from_reader(File::open(&file)?)?;
    if receipt.schema != SCHEMA || receipt.profiles.keys().any(|p| !profile::allowed(p)) {
        return Err(modified(&file));
    }
    let kit = root.join("kit");
    regular(&kit, true)?;
    regular(&kit.join(MANIFEST), false)?;
    if hash_reader(File::open(kit.join(MANIFEST))?)? != receipt.manifest_sha256 {
        return Err(modified(&kit.join(MANIFEST)));
    }
    let installed = Kit::verify(&kit, None)?;
    regular(&root.join("bin"), true)?;
    for (name, target) in LINKS {
        let link = root.join("bin").join(name);
        if fs::read_link(&link)?.as_os_str() != target {
            return Err(modified(&link));
        }
    }

    // Include intermediate directories so even a new empty folder is preserved.
    let mut entries = BTreeSet::from([file, kit.join(MANIFEST)]);
    for name in installed.files.keys() {
        entries.insert(kit.join(name));
    }
    for (name, _) in LINKS {
        entries.insert(root.join("bin").join(name));
    }
    let mut dirs = BTreeSet::new();
    for path in &entries {
        for parent in path.ancestors().skip(1).take_while(|p| p.starts_with(root)) {
            dirs.insert(parent);
        }
        if path.symlink_metadata()?.nlink() != 1 {
            return Err(modified(path));
        }
    }
    for dir in &dirs {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if !entries.contains(&path) && !dirs.contains(path.as_path()) {
                return Err(modified(&path));
            }
        }
    }
    Ok(Some(receipt))
}

fn stage(
    root: &Path,
    source: &Path,
    kit: &Kit,
    profiles: BTreeMap<String, bool>,
) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(root)?;
    let dir = root.join("kit");
    kit.install(source, &dir)?;
    fs::create_dir(root.join("bin"))?;
    for (name, target) in LINKS {
        symlink(target, root.join("bin").join(name))?;
    }
    let receipt = Receipt {
        schema: SCHEMA.into(),
        manifest_sha256: hash_reader(File::open(dir.join(MANIFEST))?)?,
        profiles,
    };
    serde_json::to_writer_pretty(File::create_new(root.join(RECEIPT))?, &receipt)?;
    Ok(())
}

pub(super) fn install(source: &Path, path: bool) -> io::Result<()> {
    let kit = Kit::load(source)?;
    for name in ["cerune", "gui/cerune-gui"] {
        if !kit.files.contains_key(name) || source.join(name).metadata()?.mode() & 0o100 == 0 {
            return Err(io::Error::other(format!(
                "install --user needs a complete cerune-kit with executable {name}"
            )));
        }
    }
    change(Some((source, &kit)), path)
}

pub(super) fn uninstall() -> io::Result<()> {
    change(None, false)
}

fn change(source: Option<(&Path, &Kit)>, add_path: bool) -> io::Result<()> {
    let home = home()?;
    let mut share = home.clone();
    for part in [".local", "share"] {
        share.push(part);
        match regular(&share, true) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if source.is_none() {
                    return Ok(());
                }
                fs::DirBuilder::new().mode(0o700).create(&share)?;
            }
            other => other?,
        }
    }
    let lock = File::open(&share)?;
    lock.try_lock()
        .map_err(|e| io::Error::other(format!("cannot lock {}: {e}", share.display())))?;
    let root = share.join("cerune");
    let receipt = existing(&root)?;
    let replacing = receipt.is_some();
    if !replacing && source.is_none() {
        return Ok(());
    }
    let mut profiles = receipt.map(|r| r.profiles).unwrap_or_default();
    let edits = if source.is_none() {
        profile::remove(&home, &profiles)?
    } else if add_path {
        profile::add(&home, &mut profiles)?
    } else {
        Vec::new()
    };

    // Prepare the complete replacement on the same filesystem. Move the
    // verified old directory aside only after all profile edits are ready.
    let scratch = tempfile::Builder::new()
        .prefix(".cerune-")
        .tempdir_in(&share)?;
    let next = scratch.path().join("next");
    let old = scratch.path().join("old");
    if let Some((from, kit)) = source {
        stage(&next, from, kit, profiles)?;
    }
    profile::commit(&edits, || {
        if replacing {
            fs::rename(&root, &old)?;
        }
        if source.is_some()
            && let Err(e) = fs::rename(&next, &root)
        {
            if replacing && let Err(restore) = fs::rename(&old, &root) {
                let saved = scratch.keep();
                return Err(io::Error::other(format!(
                    "{e}; restore failed ({restore}), previous kit in {}/old",
                    saved.display()
                )));
            }
            return Err(e);
        }
        if let Err(e) = scratch.close() {
            eprintln!("cerune: could not remove previous files: {e}");
        }
        Ok(())
    })?;
    if source.is_some() {
        println!("Cerune {VERSION} installed in {}", root.display());
        if add_path {
            println!("Open a new shell to use cerune and cerune-gui.");
        } else {
            println!("Commands: {}", root.join("bin").display());
        }
    } else {
        println!("Cerune removed from {}", root.display());
    }
    Ok(())
}
