//! Verify the Git archive chosen by the project before reading any of its modules.
use super::super::GitSource;
use cap_std::fs::{Dir, OpenOptions};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    path::Path,
};

pub(in crate::project) const LIMIT: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;

pub(super) fn read_verified(file: File, pin: &GitSource, budget: &mut u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(*budget + 1).read_to_end(&mut bytes)?;
    *budget = budget
        .checked_sub(bytes.len() as u64)
        .ok_or_else(|| io::Error::other("Git archives exceed 64 MiB per project"))?;
    if super::lock::digest(&bytes) != pin.sha256 {
        return Err(io::Error::other("Git archive SHA-256 mismatch"));
    }
    Ok(bytes)
}

pub(in crate::project) fn unpack(bytes: &[u8], revision: &str) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let temporary = builder.prefix("cerune-git-").tempdir()?;
    let directory = Dir::open_ambient_dir(temporary.path(), cap_std::ambient_authority())?;
    let mut archive = tar::Archive::new(bytes);
    let mut paths = BTreeSet::new();
    let mut directories = BTreeSet::new();
    let mut commit = false;
    let mut remaining = bytes.len() as u64;
    for (index, entry) in archive.entries()?.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(io::Error::other("Git archive exceeds 4096 entries"));
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            if index != 0 {
                return Err(io::Error::other("unexpected Git archive global header"));
            }
            for header in entry.pax_extensions()?.into_iter().flatten() {
                let header = header?;
                if header.key_bytes() == b"comment" {
                    if commit || header.value_bytes() != revision.as_bytes() {
                        return Err(io::Error::other("Git archive commit mismatch"));
                    }
                    commit = true;
                }
            }
            continue;
        }
        if !commit {
            return Err(io::Error::other("missing Git archive commit"));
        }
        let raw = entry.path_bytes();
        let name = std::str::from_utf8(&raw)
            .map_err(|_| io::Error::other("Git archive paths must be UTF-8"))?;
        let name = if kind.is_dir() {
            name.strip_suffix('/').unwrap_or(name)
        } else {
            name
        };
        if !super::super::valid_git_path(name) || !paths.insert(name.to_lowercase()) {
            return Err(io::Error::other("invalid or duplicate Git archive path"));
        }
        // Git emits parent directories before their contents. Create each entry exactly once.
        if let Some((parent, _)) = name.rsplit_once('/')
            && !directories.contains(parent)
        {
            return Err(io::Error::other(
                "missing or differently spelled Git archive parent directory",
            ));
        }
        let path = Path::new(name);
        if kind.is_dir() {
            directories.insert(name.to_owned());
            directory.create_dir(path)?;
        } else if kind.is_file() {
            let mut out =
                directory.open_with(path, OpenOptions::new().write(true).create_new(true))?;
            let size = entry.size();
            remaining = remaining
                .checked_sub(size)
                .ok_or_else(|| io::Error::other("expanded Git archive exceeds its input size"))?;
            if io::copy(&mut entry, &mut out)? != size {
                return Err(io::Error::other("invalid Git archive file size"));
            }
        } else {
            return Err(io::Error::other(
                "Git archives must contain only regular files and directories",
            ));
        }
    }
    if !commit {
        return Err(io::Error::other("missing Git archive commit"));
    }
    Ok(temporary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tar::{Builder, EntryType, Header};

    fn entry(tar: &mut Builder<Vec<u8>>, path: &str, kind: EntryType, data: &[u8]) {
        let mut header = Header::new_ustar();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(kind);
        tar.append_data(&mut header, path, data).unwrap();
    }
    #[test]
    fn archive_requires_one_commit_and_regular_unambiguous_entries() {
        let rev = "1".repeat(40);
        let comment = format!("52 comment={rev}\n");
        for (file, kind, duplicate, global, expected) in [
            (
                "src.ceru",
                EntryType::Regular,
                false,
                false,
                "missing Git archive commit",
            ),
            (
                "src.ceru",
                EntryType::Symlink,
                false,
                true,
                "only regular files",
            ),
            (
                "src.ceru",
                EntryType::Link,
                false,
                true,
                "only regular files",
            ),
            (
                "nul.ceru",
                EntryType::Regular,
                false,
                true,
                "invalid or duplicate",
            ),
            (
                "src.ceru",
                EntryType::Regular,
                true,
                true,
                "invalid or duplicate",
            ),
        ] {
            let mut archive = Builder::new(Vec::new());
            if global {
                entry(
                    &mut archive,
                    "pax_global_header",
                    EntryType::XGlobalHeader,
                    comment.as_bytes(),
                );
            }
            entry(&mut archive, file, kind, b"");
            if duplicate {
                entry(&mut archive, &file.to_uppercase(), EntryType::Regular, b"");
            }
            let bytes = archive.into_inner().unwrap();
            let error = unpack(&bytes, &rev).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }
}
