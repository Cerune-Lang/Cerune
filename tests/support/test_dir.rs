use std::{fs, path::Path};

pub fn directory(name: &str) -> tempfile::TempDir {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&target).unwrap();
    tempfile::Builder::new()
        .prefix(&format!("cerune-{name}-"))
        .tempdir_in(target)
        .unwrap()
}
