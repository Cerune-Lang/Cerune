use super::{Approval, Record, SCHEMA, hash};
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, DirBuilder, OpenOptions};
use std::{
    env,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const STORE: &str = ".cerune-grants-v1";
const LIMIT: u64 = 512 * 1024;

pub(super) struct Store {
    dir: Dir,
    path: PathBuf,
    _lock: std::fs::File,
}

pub(super) fn key(name: &str) -> Result<String, String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return Err(
            "grant name requires 1 to 64 lowercase ASCII letters, digits, hyphens or underscores"
                .into(),
        );
    }
    Ok(format!("grant-{name}"))
}

fn private_directory(parent: &Dir, name: &str) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use cap_std::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    parent.create_dir_with(name, &builder)
}

fn protect(dir: &Dir) -> io::Result<()> {
    #[cfg(unix)]
    {
        use cap_std::fs::MetadataExt as UnixMetadata;
        let metadata = dir.dir_metadata()?;
        // The effective user is the principal whose configuration we are reading.
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0 {
            return Err(io::Error::other(
                "grant directory must belong to the user and exclude other writers",
            ));
        }
    }
    #[cfg(windows)]
    let _ = dir; // The user's LocalAppData directory supplies the inherited ACL.
    Ok(())
}

fn separate(path: &Path, approval: &Approval) -> Result<(), String> {
    for dir in [
        approval
            .manifest
            .parent()
            .ok_or("missing manifest directory")?,
        &approval.file_root,
    ] {
        if dir.starts_with(path) || path.starts_with(dir) {
            return Err(
                "grant store must be outside the project and its runtime file directory".into(),
            );
        }
    }
    Ok(())
}

pub(super) enum Access<'a> {
    Read,
    Revoke,
    Create(&'a Approval),
}

#[cfg(windows)]
fn local_app_data() -> Result<PathBuf, String> {
    use std::{
        ffi::{OsString, c_void},
        os::windows::ffi::OsStringExt,
        ptr,
    };
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFolderPathW(
            window: *mut c_void,
            folder: i32,
            token: *mut c_void,
            flags: u32,
            path: *mut u16,
        ) -> i32;
    }
    // CSIDL_LOCAL_APPDATA for the current user. The API writes at most MAX_PATH units.
    let mut buffer = [0u16; 260];
    if unsafe {
        SHGetFolderPathW(
            ptr::null_mut(),
            0x1c,
            ptr::null_mut(),
            0,
            buffer.as_mut_ptr(),
        )
    } != 0
    {
        return Err("Windows local application data directory unavailable".into());
    }
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .ok_or("invalid local application data path")?;
    PathBuf::from(OsString::from_wide(&buffer[..end]))
        .canonicalize()
        .map_err(|e| e.to_string())
}

pub(super) fn open(access: Access<'_>) -> Result<Store, String> {
    #[cfg(windows)]
    let account = local_app_data()?;
    #[cfg(windows)]
    let base = Some(
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| account.clone()),
    );
    #[cfg(unix)]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(env::home_dir);
    let base = base
        .filter(|path| path.is_absolute())
        .ok_or("missing absolute user configuration directory")?
        .canonicalize()
        .map_err(|e| format!("user configuration directory: {e}"))?;
    #[cfg(windows)]
    if !base.starts_with(&account) {
        return Err(
            "grant store must be inside the Windows account's local application data directory"
                .into(),
        );
    }
    let path = base.join(STORE);
    if let Access::Create(grant) = access {
        separate(&path, grant)?;
    }
    let base =
        Dir::open_ambient_dir(base, cap_std::ambient_authority()).map_err(|e| e.to_string())?;
    protect(&base).map_err(|e| e.to_string())?;
    if matches!(access, Access::Create(_))
        && let Err(e) = private_directory(&base, STORE)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(format!("create grant store: {e}"));
    }
    let dir = base
        .open_dir_nofollow(STORE)
        .map_err(|e| format!("open grant store: {e}"))?;
    protect(&dir).map_err(|e| e.to_string())?;
    let mut options = OpenOptions::new();
    let writing = !matches!(access, Access::Read);
    options
        .read(true)
        .write(writing)
        .create(matches!(access, Access::Create(_)))
        .follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options
            .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
            .mode(0o600);
    }
    let file = dir
        .open_with("store.lock", &options)
        .map_err(|e| format!("open grant store lock: {e}"))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err("invalid grant store lock".into());
    }
    let lock = file.into_std();
    if writing {
        lock.lock()
    } else {
        lock.lock_shared()
    }
    .map_err(|e| format!("lock grant store: {e}"))?;
    Ok(Store {
        path,
        dir,
        _lock: lock,
    })
}

impl Store {
    pub(super) fn check_paths(&self, approval: &Approval) -> Result<(), String> {
        separate(&self.path, approval)
    }

    pub(super) fn create(&self, key: &str, record: &Record) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("grant record exceeds size limit".into());
        }
        let digest = hash(&bytes);
        // The file API can create files. Only the user's grant command creates these directories.
        private_directory(&self.dir, key).map_err(|e| format!("create new saved grant: {e}"))?;
        let result = (|| -> io::Result<()> {
            let grant = self.dir.open_dir_nofollow(key)?;
            private_directory(&grant, &digest)?;
            let approved = grant.open_dir_nofollow(&digest)?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            approved
                .open_with("record.json", &options)?
                .write_all(&bytes)
        })();
        result.map_err(|e| format!("save grant: {e}; revoke this name before retrying"))
    }

    fn named(&self, key: &str) -> Result<Dir, String> {
        let grant = self
            .dir
            .open_dir_nofollow(key)
            .map_err(|e| format!("open saved grant: {e}"))?;
        protect(&grant).map_err(|e| e.to_string())?;
        Ok(grant)
    }

    fn digest_dir(grant: &Dir) -> Result<Option<String>, String> {
        let mut entries = grant.entries().map_err(|e| e.to_string())?;
        let Some(entry) = entries.next() else {
            return Ok(None);
        };
        let name = entry
            .map_err(|e| e.to_string())?
            .file_name()
            .into_string()
            .map_err(|_| "invalid saved grant directory")?;
        if entries.next().is_some()
            || name.len() != 64
            || !name.bytes().all(|b| matches!(b,b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err("invalid saved grant directory".into());
        }
        Ok(Some(name))
    }

    pub(super) fn read(&self, key: &str) -> Result<Record, String> {
        let grant = self.named(key)?;
        let digest = Self::digest_dir(&grant)?.ok_or("incomplete saved grant")?;
        let dir = grant
            .open_dir_nofollow(&digest)
            .map_err(|e| e.to_string())?;
        protect(&dir).map_err(|e| e.to_string())?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        let file = dir
            .open_with("record.json", &options)
            .map_err(|e| format!("open grant record: {e}"))?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() > LIMIT {
            return Err("invalid saved grant file".into());
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT || hash(&bytes) != digest {
            return Err("saved grant bytes differ from approval".into());
        }
        let record: Record =
            serde_json::from_slice(&bytes).map_err(|_| "invalid saved grant record")?;
        if record.schema != SCHEMA {
            return Err("unknown saved grant schema".into());
        }
        Ok(record)
    }

    pub(super) fn revoke(&self, key: &str) -> Result<(), String> {
        let grant = self.named(key)?;
        if let Some(digest) = Self::digest_dir(&grant)? {
            let dir = grant
                .open_dir_nofollow(&digest)
                .map_err(|e| e.to_string())?;
            if let Err(e) = dir.remove_file("record.json")
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e.to_string());
            }
            drop(dir);
            grant.remove_dir(&digest).map_err(|e| e.to_string())?;
        }
        drop(grant);
        self.dir.remove_dir(key).map_err(|e| e.to_string())
    }
}
