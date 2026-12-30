//! Format one explicit project file, even when its spelling currently fails project check.
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use cerune_lang::project;
use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    path::Path,
};

pub(super) fn run(args: &[String]) -> Result<(), String> {
    const USAGE: &str = "usage: cerune project fmt <relative-source> --manifest <path> --allow-read <project-directory> [--check | --write]";
    let [input, flag, manifest, allow, grant, options @ ..] = args else {
        return Err(USAGE.into());
    };
    let action = match options {
        [] => "",
        [option] if matches!(option.as_str(), "--check" | "--write") => option.as_str(),
        _ => return Err(USAGE.into()),
    };
    if flag != "--manifest" || allow != "--allow-read" || manifest.is_empty() || grant.is_empty() {
        return Err(USAGE.into());
    }
    let (manifest, grant, path) = (Path::new(manifest), Path::new(grant), Path::new(input));
    let list = project::read_targets(manifest)?;
    if !project::portable_relative(input) || !list.is_project_source(path) {
        return Err("expected a relative .ceru file under this project's source roots".into());
    }
    list.check_read_grant(manifest, grant)?;
    let error = |e: io::Error| format!("project fmt {input}: {e}");
    // Pin the parent for the entire edit. A replaced ancestor must not redirect the save.
    let mut dir = Dir::open_ambient_dir(grant, cap_std::ambient_authority()).map_err(error)?;
    for component in path.parent().unwrap() {
        dir = dir.open_dir_nofollow(component).map_err(error)?;
    }
    let name = path.file_name().unwrap();
    let file = open_source(&dir, name).map_err(error)?;
    let metadata = file.metadata().map_err(error)?;
    let style = list.syntax.unwrap_or_default().format_style();
    let (source, formatted) = crate::format_cli::format_input(path, file.into_std(), style)?;
    match action {
        "" => io::stdout()
            .lock()
            .write_all(formatted.as_bytes())
            .map_err(error),
        _ if source == formatted => Ok(()),
        "--check" => Err(format!("{input} needs formatting")),
        _ => replace(&dir, name, &metadata, &source, &formatted).map_err(error),
    }
}

fn open_source(dir: &Dir, name: &OsStr) -> io::Result<cap_std::fs::File> {
    if !dir.symlink_metadata(name)?.is_file() {
        return Err(io::Error::other("expected a regular source file"));
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = dir.open_with(name, &options)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(io::Error::other(
            "expected a regular source with one hard link",
        ));
    }
    Ok(file)
}

fn replace(
    dir: &Dir,
    name: &OsStr,
    old: &cap_std::fs::Metadata,
    source: &str,
    formatted: &str,
) -> io::Result<()> {
    if old.permissions().readonly() {
        return Err(io::Error::other("source is read-only"));
    }
    let temp = format!(".cerune-format-{}.tmp", std::process::id());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut next = dir.open_with(&temp, &options)?;
    let result = (|| {
        next.write_all(formatted.as_bytes())?;
        next.set_permissions(old.permissions())?;
        next.sync_all()?;
        drop(next);
        let current = open_source(dir, name)?;
        let meta = current.metadata()?;
        let mut bytes = Vec::new();
        current
            .take(source.len() as u64 + 1)
            .read_to_end(&mut bytes)?;
        if (meta.dev(), meta.ino()) != (old.dev(), old.ino()) || bytes != source.as_bytes() {
            return Err(io::Error::other("source changed while formatting"));
        }
        dir.rename(&temp, dir, name)
    })();
    if result.is_err() {
        let _ = dir.remove_file(&temp);
    }
    result
}
