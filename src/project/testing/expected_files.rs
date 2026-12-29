//! Resolve the expected output once per path when preparing a test plan.
use cerune_lang::runtime::files::validate_name;
use std::{collections::BTreeMap, path::Path};

const FILE_LIMIT: u64 = 65_536;
const PLAN_LIMIT: usize = 1_048_576;

#[derive(Default)]
pub(super) struct Outputs {
    files: BTreeMap<String, String>,
    bytes: usize,
}

impl Outputs {
    pub(super) fn read(&mut self, tests_file: &Path, path: &str) -> Result<String, String> {
        let name = path
            .strip_prefix("expected/")
            .filter(|name| {
                name.strip_suffix(".stdout").is_some_and(super::identifier)
                    && validate_name(name).is_ok()
            })
            .ok_or("expect.stdout_file requires expected/<name>.stdout")?;
        let text = match self.files.entry(name.to_owned()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(read_file(tests_file, name)?)
            }
        };
        // The plan carries the text once for every case, even for a shared file.
        self.bytes += text.len();
        if self.bytes > PLAN_LIMIT {
            return Err(format!(
                "expect.stdout_file total exceeds {PLAN_LIMIT} bytes"
            ));
        }
        Ok(text.clone())
    }
}

#[cfg(any(unix, windows))]
fn read_file(tests_file: &Path, name: &str) -> Result<String, String> {
    use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
    use cap_std::fs::{Dir, OpenOptions};
    use std::io::Read;

    let invalid = || {
        format!(
            "expected/{name} must be a regular file with one hard link, at most {FILE_LIMIT} bytes"
        )
    };
    let root = cerune_lang::project::manifest_directory(tests_file);
    let dir = Dir::open_ambient_dir(root, cap_std::ambient_authority())
        .and_then(|dir| dir.open_dir_nofollow("expected"))
        .map_err(
            |_| "expect.stdout_file requires an expected directory next to the test manifest",
        )?;
    // Check before opening devices or pipes, then check the opened file as well.
    if !dir.symlink_metadata(name).is_ok_and(|m| m.is_file()) {
        return Err(invalid());
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = dir.open_with(name, &options).map_err(|_| invalid())?;
    let meta = file.metadata().map_err(|_| invalid())?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > FILE_LIMIT {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(invalid());
    }
    String::from_utf8(bytes).map_err(|_| format!("expected/{name} must contain UTF-8"))
}

#[cfg(not(any(unix, windows)))]
fn read_file(_: &Path, _: &str) -> Result<String, String> {
    Err("expect.stdout_file requires a supported host filesystem".into())
}
