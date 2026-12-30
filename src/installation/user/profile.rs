//! Edit only the exact block recorded at install time. The initial newline
//! belongs to the block so a file without a final newline round-trips too.
use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

const LOGIN: [&str; 3] = [".bash_profile", ".bash_login", ".profile"];
const BEGIN: &str = "# >>> Cerune PATH >>>";
const END: &str = "# <<< Cerune PATH <<<";
const BLOCK: &str = r#"
# >>> Cerune PATH >>>
case ":${PATH-}:" in
    *":$HOME/.local/share/cerune/bin:"*) ;;
    *) export PATH="$HOME/.local/share/cerune/bin${PATH:+:$PATH}" ;;
esac
# <<< Cerune PATH <<<
"#;

pub(super) fn allowed(name: &str) -> bool {
    matches!(name, ".bashrc" | ".zshrc") || LOGIN.contains(&name)
}

fn startup(home: &Path) -> io::Result<Vec<&'static str>> {
    let shell = std::env::var_os("SHELL")
        .map(PathBuf::from)
        .unwrap_or_default();
    match shell.file_name().and_then(|s| s.to_str()) {
        Some("bash") => {
            // A login bash reads only the first matching file in this order.
            for name in LOGIN {
                match home.join(name).symlink_metadata() {
                    Ok(_) => return Ok(vec![".bashrc", name]),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(vec![".bashrc", LOGIN[0]])
        }
        Some("zsh") if std::env::var_os("ZDOTDIR").is_none_or(|p| Path::new(&p) == home) => {
            Ok(vec![".zshrc"])
        }
        _ => Err(io::Error::other(
            "--path needs SHELL set to bash or zsh with startup files in HOME",
        )),
    }
}

pub(super) struct Edit {
    file: PathBuf,
    before: Option<String>,
    after: Option<String>,
    mode: u32,
}

fn read(file: &Path) -> io::Result<(Option<String>, u32)> {
    let meta = match file.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, 0o600)),
        Err(e) => return Err(e),
    };
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.permissions().readonly()
        || meta.uid() != file.parent().unwrap().metadata()?.uid()
    {
        return Err(super::modified(file));
    }
    Ok((Some(fs::read_to_string(file)?), meta.mode() & 0o777))
}

impl Edit {
    fn apply(&self, reverse: bool) -> io::Result<()> {
        let (from, to) = if reverse {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        let (current, mode) = read(&self.file)?;
        if current != *from || (current.is_some() && mode != self.mode) {
            return Err(super::modified(&self.file));
        }
        let Some(text) = to else {
            return fs::remove_file(&self.file);
        };
        let mut out = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
        if let Some(previous) = from {
            // Carry over the metadata supported by the OS. The original file,
            // including any lines after our block, stays intact until rename.
            fs::copy(&self.file, out.path())?;
            let source = self.file.symlink_metadata()?;
            let copy = out.as_file().metadata()?;
            if !source.is_file()
                || source.uid() != copy.uid()
                || source.gid() != copy.gid()
                || fs::read_to_string(out.path())? != *previous
            {
                return Err(super::modified(&self.file));
            }
            out.as_file().set_len(0)?;
        }
        out.write_all(text.as_bytes())?;
        out.as_file()
            .set_permissions(Permissions::from_mode(self.mode))?;
        out.as_file().sync_all()?;
        if from.is_some() {
            out.persist(&self.file)?;
        } else {
            out.persist_noclobber(&self.file)?;
        }
        Ok(())
    }
}

fn block(text: &str, owned: bool, file: &Path) -> io::Result<bool> {
    if !text.contains(BEGIN) && !text.contains(END) {
        return Ok(false);
    }
    if owned
        && text.contains(BLOCK)
        && text.matches(BEGIN).count() == 1
        && text.matches(END).count() == 1
    {
        return Ok(true);
    }
    Err(super::modified(file))
}

pub(super) fn add(home: &Path, profiles: &mut BTreeMap<String, bool>) -> io::Result<Vec<Edit>> {
    let mut edits = Vec::new();
    for name in startup(home)? {
        let file = home.join(name);
        let (before, mode) = read(&file)?;
        let text = before.as_deref().unwrap_or_default();
        if block(text, profiles.contains_key(name), &file)? {
            continue;
        }
        profiles.insert(name.to_owned(), before.is_none());
        let after = Some(format!("{text}{BLOCK}"));
        edits.push(Edit {
            file,
            before,
            after,
            mode,
        });
    }
    Ok(edits)
}

pub(super) fn remove(home: &Path, profiles: &BTreeMap<String, bool>) -> io::Result<Vec<Edit>> {
    let mut edits = Vec::new();
    for (name, created) in profiles {
        let file = home.join(name);
        let (before, mode) = read(&file)?;
        let text = before.as_deref().unwrap_or_default();
        if block(text, true, &file)? {
            let (head, tail) = text.split_once(BLOCK).unwrap();
            // Keep a line added after installation on its own line.
            let newline = !head.is_empty()
                && !head.ends_with('\n')
                && !tail.is_empty()
                && !tail.starts_with('\n');
            let rest = format!("{head}{}{tail}", if newline { "\n" } else { "" });
            let after = (!created || !rest.is_empty()).then_some(rest);
            edits.push(Edit {
                file,
                before,
                after,
                mode,
            });
        }
    }
    Ok(edits)
}

pub(super) fn commit(edits: &[Edit], publish: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let mut written = 0;
    let result = edits
        .iter()
        .try_for_each(|edit| {
            edit.apply(false)?;
            written += 1;
            Ok(())
        })
        .and_then(|()| publish());
    if let Err(e) = result {
        let mut failures = Vec::new();
        for edit in edits[..written].iter().rev() {
            if let Err(restore) = edit.apply(true) {
                failures.push(format!("{}: {restore}", edit.file.display()));
            }
        }
        if !failures.is_empty() {
            return Err(io::Error::other(format!(
                "{e}; could not restore {}",
                failures.join(", ")
            )));
        }
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_publish_restores_existing_and_new_startup_files() {
        let home = tempfile::tempdir().unwrap();
        let old = home.path().join(".bashrc");
        let new = home.path().join(".bash_profile");
        fs::write(&old, "local").unwrap();
        let edits = [
            Edit {
                file: old.clone(),
                before: Some("local".into()),
                after: Some(format!("local{BLOCK}")),
                mode: read(&old).unwrap().1,
            },
            Edit {
                file: new.clone(),
                before: None,
                after: Some(BLOCK.into()),
                mode: 0o600,
            },
        ];
        let error = commit(&edits, || Err(io::Error::other("publish failed"))).unwrap_err();
        assert_eq!(error.to_string(), "publish failed");
        assert_eq!(fs::read_to_string(old).unwrap(), "local");
        assert!(!new.exists());
    }

    #[test]
    fn a_changed_login_file_does_not_prevent_restoring_bashrc() {
        let home = tempfile::tempdir().unwrap();
        let edits = [".bashrc", ".profile"].map(|name| {
            let file = home.path().join(name);
            fs::write(&file, "before").unwrap();
            Edit {
                mode: read(&file).unwrap().1,
                file,
                before: Some("before".into()),
                after: Some(format!("before{BLOCK}")),
            }
        });
        let error = commit(&edits, || {
            fs::write(&edits[1].file, "user edit")?;
            Err(io::Error::other("publish failed"))
        })
        .unwrap_err()
        .to_string();
        assert!(error.contains("publish failed") && error.contains(".profile"));
        assert_eq!(fs::read_to_string(&edits[0].file).unwrap(), "before");
        assert_eq!(fs::read_to_string(&edits[1].file).unwrap(), "user edit");
    }
}
