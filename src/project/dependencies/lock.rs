//! Record dependency libraries as seen by the ordinary project loader.
use super::{ProjectInput, ProjectSources, open_metadata};
use crate::modules::ProjectChecker;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

mod review;
pub use review::{DependencyChange, DependencyLockDiff, dependency_lock_diff};

const LOCK_LIMIT: u64 = 4 * 1024 * 1024;
type Imports = BTreeMap<String, BTreeMap<String, String>>;

pub(in crate::project) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn key(path: &Path) -> io::Result<String> {
    let name = path
        .to_str()
        .ok_or_else(|| io::Error::other("locked dependency path must be UTF-8"))?;
    let name = name.replace(std::path::MAIN_SEPARATOR, "/");
    if !super::super::portable_relative(&name) {
        return Err(io::Error::other("locked dependency path must be portable"));
    }
    Ok(name)
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct PackageRecord {
    name: String,
    version: Option<String>,
    manifest_sha256: String,
    dependencies: BTreeMap<String, String>,
    libraries: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    schema: String,
    dependencies: BTreeMap<String, String>,
    packages: BTreeMap<String, PackageRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    git: BTreeMap<String, crate::project::GitSource>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    catalog_selections: BTreeMap<String, super::catalog::Pin>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    source_packages: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    imports: Imports,
}

impl Record {
    fn bytes(&self) -> Result<Vec<u8>, String> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        if bytes.len() as u64 > LOCK_LIMIT {
            return Err("Cerune.lock exceeds 4 MiB".into());
        }
        Ok(bytes)
    }
}

pub(super) struct Snapshot {
    record: Record,
    // The compiler consumes the exact bytes that passed verification.
    contents: BTreeMap<String, Arc<[u8]>>,
}

impl Snapshot {
    pub(super) fn resolve_import(&self, from: &Path, name: &str) -> io::Result<PathBuf> {
        self.record
            .imports
            .get(&key(from)?)
            .and_then(|edges| edges.get(name))
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("import absent from dependency lock"))
    }

    pub(super) fn reader(&self, path: &Path) -> io::Result<Box<dyn Read>> {
        let bytes = self
            .contents
            .get(&key(path)?)
            .ok_or_else(|| io::Error::other("source absent from dependency lock"))?;
        Ok(Box::new(io::Cursor::new(Arc::clone(bytes))))
    }
}

pub(super) struct Recorder<'a> {
    pub(super) files: &'a ProjectSources,
    pub(super) imports: RefCell<Imports>,
}

impl ProjectInput for Recorder<'_> {
    fn let_policy(&self, path: &Path) -> crate::project::LetPolicy {
        self.files.let_policy(path)
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        let resolved = self.files.resolve(path)?;
        if path != resolved {
            return Err(io::Error::other(
                "library entry changed during dependency resolution",
            ));
        }
        key(&resolved)?;
        Ok(resolved)
    }
    fn resolve_import(&self, from: &Path, name: &str) -> io::Result<PathBuf> {
        let path = self.files.resolve_import(from, name)?;
        let target = key(&path)?;
        let mut imports = self.imports.borrow_mut();
        let edges = imports.entry(key(from)?).or_default();
        if let Some(previous) = edges.get(name) {
            if previous != &target {
                return Err(io::Error::other(
                    "import changed during dependency resolution",
                ));
            }
        } else {
            edges.insert(name.to_owned(), target);
        }
        Ok(path)
    }
    fn open(&self, path: &Path, entry: bool) -> io::Result<File> {
        self.files.open(path, entry)
    }
    fn reader(&self, path: &Path, entry: bool) -> io::Result<Box<dyn Read>> {
        self.files.reader(path, entry)
    }
}

pub(super) fn locations(
    paths: &BTreeMap<String, super::ResolvedDependency>,
) -> io::Result<BTreeMap<String, String>> {
    paths
        .iter()
        .map(|(name, edge)| Ok((name.clone(), key(&edge.location)?)))
        .collect()
}

// JSON objects in v1 contain strings, nulls or other objects. Check each
// decoded key before inserting it: the default Value parser keeps the last
// occurrence and can hide a conflicting pin, even when one spelling is escaped.
struct LockValue(serde_json::Value);

impl<'de> serde::Deserialize<'de> for LockValue {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> serde::de::Visitor<'de> for Reader {
            type Value = LockValue;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a lock object, string or null")
            }
            fn visit_str<E>(self, value: &str) -> Result<LockValue, E> {
                Ok(LockValue(value.into()))
            }
            fn visit_unit<E>(self) -> Result<LockValue, E> {
                Ok(LockValue(serde_json::Value::Null))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<LockValue, A::Error> {
                let mut fields = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if fields.contains_key(&key) {
                        return Err(serde::de::Error::custom("duplicate key"));
                    }
                    fields.insert(key, map.next_value::<LockValue>()?.0);
                }
                Ok(LockValue(serde_json::Value::Object(fields)))
            }
        }
        decoder.deserialize_any(Reader)
    }
}

pub(super) fn read(root: &cap_std::fs::Dir) -> io::Result<(serde_json::Value, String)> {
    let mut bytes = Vec::new();
    open_metadata(root, "Cerune.lock", LOCK_LIMIT)
        .map_err(|e| io::Error::other(format!("Cerune.lock: {e}")))?
        .take(LOCK_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LOCK_LIMIT {
        return Err(io::Error::other("Cerune.lock exceeds 4 MiB"));
    }
    let LockValue(record) = serde_json::from_slice(&bytes).map_err(|_| {
        io::Error::other("invalid JSON in Cerune.lock (expected unique keys and v1 values)")
    })?;
    Ok((record, digest(&bytes)))
}

impl ProjectSources {
    fn snapshot(&self) -> io::Result<Snapshot> {
        let mut record = Record {
            schema: "cerune-local-dependencies-v1".into(),
            dependencies: locations(&self.packages[Path::new("")].dependencies)?,
            packages: BTreeMap::new(),
            git: self
                .archives
                .iter()
                .map(|(path, (pin, _))| Ok((key(path)?, pin.clone())))
                .collect::<io::Result<_>>()?,
            catalog_selections: self.catalog_selections.clone(),
            source_packages: self
                .bundles
                .iter()
                .map(|(path, hash)| Ok((key(path)?, hash.clone())))
                .collect::<io::Result<_>>()?,
            sources: BTreeMap::new(),
            imports: BTreeMap::new(),
        };
        let mut contents = BTreeMap::<String, Arc<[u8]>>::new();
        let recorder = Recorder {
            files: self,
            imports: RefCell::default(),
        };
        let mut checker = ProjectChecker::new(&recorder);
        for (base, pkg) in &self.packages {
            if base.as_os_str().is_empty() {
                continue;
            }
            let mut libraries = BTreeMap::new();
            for (name, entry) in &pkg.libraries {
                let path = base.join(entry);
                libraries.insert(name.clone(), key(&path)?);
                let compilation = checker.load_library(&path).map_err(io::Error::other)?;
                for source in compilation.sources.files() {
                    if source.kind() != crate::source::SourceKind::User {
                        continue;
                    }
                    let path = key(Path::new(source.name()))?;
                    let bytes = source.text().as_bytes();
                    if let Some(previous) = contents.get(&path) {
                        if previous.as_ref() != bytes {
                            return Err(io::Error::other(format!(
                                "dependency source changed while reading {path}"
                            )));
                        }
                    } else {
                        record.sources.insert(path.clone(), digest(bytes));
                        contents.insert(path, Arc::from(bytes));
                    }
                }
            }
            record.packages.insert(
                key(base)?,
                PackageRecord {
                    name: pkg.name.clone(),
                    version: pkg.version.clone(),
                    manifest_sha256: pkg.manifest_sha256.clone(),
                    dependencies: locations(&pkg.dependencies)?,
                    libraries,
                },
            );
        }
        record.imports = recorder.imports.into_inner();
        Ok(Snapshot { record, contents })
    }

    pub(in crate::project) fn generate_lock(&self) -> Result<Vec<u8>, String> {
        self.snapshot().map_err(|e| e.to_string())?.record.bytes()
    }

    pub(super) fn verify_lock(
        &mut self,
        expected: serde_json::Value,
        hash: String,
    ) -> Result<(), String> {
        let snapshot = self
            .snapshot()
            .map_err(|e| format!("verifying Cerune.lock: {e}"))?;
        let actual = serde_json::to_value(&snapshot.record).map_err(|e| e.to_string())?;
        if expected != actual {
            for section in [
                "schema",
                "dependencies",
                "packages",
                "catalog_selections",
                "source_packages",
                "git",
                "sources",
                "imports",
            ] {
                if expected[section] != actual[section] {
                    let path = actual[section]
                        .as_object()
                        .and_then(|m| m.keys().find(|k| expected[section][*k] != m[*k]));
                    return Err(format!(
                        "Cerune.lock mismatch in {section}{}",
                        path.map(|k| format!(": {k}")).unwrap_or_default()
                    ));
                }
            }
            return Err("unexpected fields in Cerune.lock".into());
        }
        self.lock_sha256 = Some(hash);
        self.snapshot = Some(snapshot);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{authorized_files, read_targets, write_dependency_lock};
    use std::fs;

    #[test]
    fn compiler_consumes_verified_dependency_text_and_imports() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let manifest = root.join("Cerune.toml");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("lib/src")).unwrap();
        fs::write(&manifest, "schema=1\n[project]\nname='app'\nlock-dependencies=true\n[sources]\nroots=['src']\n[dependencies.math]\npath='lib'\n[targets.app]\nkind='application'\nentry='src/main.ceru'").unwrap();
        fs::write(
            root.join("src/main.ceru"),
            "import \"pkg:math::math\" as m; fn main() -> void { print(m::answer()); }",
        )
        .unwrap();
        fs::write(root.join("lib/Cerune.toml"), "schema=1\n[project]\nname='math'\n[sources]\nroots=['src']\n[targets.math]\nkind='library'\nentry='src/math.ceru'").unwrap();
        fs::write(
            root.join("lib/src/math.ceru"),
            "import \"value.ceru\" as v; pub fn answer() -> i64 { return v::get(); }",
        )
        .unwrap();
        let private = root.join("lib/src/value.ceru");
        fs::write(&private, "pub fn get() -> i64 { return 42; }").unwrap();
        write_dependency_lock(&manifest, root, &root.join("Cerune.lock")).unwrap();
        let list = read_targets(&manifest).unwrap();
        let verified = authorized_files(&manifest, root, &list).unwrap();
        fs::rename(&private, root.join("lib/src/changed.ceru")).unwrap();
        let source = ProjectChecker::new(&verified)
            .load_checked(Path::new("src/main.ceru"))
            .unwrap();
        assert_eq!(
            crate::ir_executor::run(&source.to_ir().unwrap()).unwrap(),
            "42\n"
        );
        assert!(authorized_files(&manifest, root, &list).is_err());
    }
}
