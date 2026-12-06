use cap_fs_ext::DirExt;
use cap_std::fs::{Dir, OpenOptions};
use std::{io::Write, path::Path};

macro_rules! template_file {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../examples/project/", $name)).as_slice(),
        )
    };
}

// Publish the manifest after the sources and test definitions are ready.
const FILES: &[(&str, &[u8])] = &[
    template_file!("src/counter.ceru"),
    template_file!("src/main.ceru"),
    template_file!("tests/count.ceru"),
    template_file!("tests/overflow.ceru"),
    template_file!("Cerune.test.toml"),
    template_file!("Cerune.release.toml"),
    template_file!("Cerune.toml"),
];

pub fn create_project(path: &Path) -> Result<(), String> {
    let name = path.file_name().ok_or("expected a new project directory")?;
    let parent = Dir::open_ambient_dir(
        super::manifest_directory(path),
        cap_std::ambient_authority(),
    )
    .map_err(|e| format!("cannot open parent of {}: {e}", path.display()))?;
    parent.create_dir(name).map_err(|e| {
        format!(
            "cannot create new project directory {}: {e}",
            path.display()
        )
    })?;
    let root = parent
        .open_dir_nofollow(name)
        .map_err(|e| format!("cannot open new project directory {}: {e}", path.display()))?;
    let mut directories = Vec::new();
    let mut files = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for directory in ["src", "tests"] {
            root.create_dir(directory)?;
            directories.push(directory);
        }
        for &(file, contents) in FILES {
            let mut out = root.open_with(file, OpenOptions::new().write(true).create_new(true))?;
            files.push(file);
            out.write_all(contents)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        let mut incomplete = false;
        for file in files.into_iter().rev() {
            incomplete |= root.remove_file(file).is_err();
        }
        for directory in directories.into_iter().rev() {
            incomplete |= root.remove_dir(directory).is_err();
        }
        incomplete |= root.remove_open_dir().is_err();
        let suffix = if incomplete {
            "; incomplete project directory remains"
        } else {
            ""
        };
        return Err(format!("cannot initialize {}: {e}{suffix}", path.display()));
    }
    Ok(())
}
