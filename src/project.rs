//! Read the explicitly selected CPS manifest. Listing declarations never opens an entry file.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 65536;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    project: Project,
    syntax: Option<Syntax>,
    sources: Sources,
    #[serde(default)]
    dependencies: BTreeMap<String, LocalDependency>,
    targets: BTreeMap<String, Target>,
    #[serde(default)]
    profiles: BTreeMap<String, NativeProfile>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Project {
    pub name: String,
    pub version: Option<String>,
    pub default_target: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock_dependencies: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub run_permissions: bool,
}

/// Spellings accepted in a project or a REPL submission.
#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(try_from = "BTreeMap<String, String>")]
pub struct Syntax {
    #[serde(rename = "let")]
    pub let_prefix: LetPolicy,
    pub infer: LetPolicy,
    pub blocks: BlockPolicy,
    pub conditions: ConditionPolicy,
    pub function_bodies: FunctionBodyPolicy,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FunctionBodyPolicy {
    #[default]
    Either,
    Block,
    Expression,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ConditionPolicy {
    #[default]
    Either,
    Parenthesized,
    Bare,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BlockPolicy {
    #[default]
    Either,
    Braces,
    Indent,
}

// Derived struct and enum visitors also accept positional arrays and tagged
// tables. The manifest spells each syntax option as a named string.
impl TryFrom<BTreeMap<String, String>> for Syntax {
    type Error = &'static str;

    fn try_from(fields: BTreeMap<String, String>) -> Result<Self, Self::Error> {
        Self::default().with_overrides(fields)
    }
}

impl Syntax {
    /// Apply the supplied `[syntax]` options and keep the current values of omitted fields.
    pub fn with_overrides(
        self,
        mut fields: BTreeMap<String, String>,
    ) -> Result<Self, &'static str> {
        let mut policy = |name: &str, current| match fields.remove(name).as_deref() {
            None => Some(current),
            Some("optional") => Some(LetPolicy::Optional),
            Some("required") => Some(LetPolicy::Required),
            Some("forbidden") => Some(LetPolicy::Forbidden),
            _ => None,
        };
        let let_prefix = policy("let", self.let_prefix)
            .ok_or("syntax.let must be optional, required or forbidden")?;
        let infer = policy("infer", self.infer)
            .ok_or("syntax.infer must be optional, required or forbidden")?;
        let blocks = match fields.remove("blocks").as_deref() {
            None => self.blocks,
            Some("either") => BlockPolicy::Either,
            Some("braces") => BlockPolicy::Braces,
            Some("indent") => BlockPolicy::Indent,
            _ => return Err("syntax.blocks must be either, braces or indent"),
        };
        let conditions = match fields.remove("conditions").as_deref() {
            None => self.conditions,
            Some("either") => ConditionPolicy::Either,
            Some("parenthesized") => ConditionPolicy::Parenthesized,
            Some("bare") => ConditionPolicy::Bare,
            _ => return Err("syntax.conditions must be either, parenthesized or bare"),
        };
        let function_bodies = match fields.remove("function_bodies").as_deref() {
            None => self.function_bodies,
            Some("either") => FunctionBodyPolicy::Either,
            Some("block") => FunctionBodyPolicy::Block,
            Some("expression") => FunctionBodyPolicy::Expression,
            _ => return Err("syntax.function_bodies must be either, block or expression"),
        };
        if !fields.is_empty() {
            return Err(
                "unknown syntax option, expected let, infer, blocks, conditions or function_bodies",
            );
        }
        Ok(Self {
            let_prefix,
            infer,
            blocks,
            conditions,
            function_bodies,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LetPolicy {
    #[default]
    Optional,
    Required,
    Forbidden,
}

impl LetPolicy {
    /// Choose edits for an explicit formatting request in this project.
    pub fn format_style(self) -> crate::format::LetStyle {
        use crate::format::LetStyle;
        match self {
            Self::Optional => LetStyle::Preserve,
            Self::Required => LetStyle::Show,
            Self::Forbidden => LetStyle::Hide,
        }
    }
}

impl Syntax {
    /// Convert manifest rules to formatter settings for a project source.
    pub fn format_style(self) -> crate::format::Style {
        use crate::format::{BlockStyle, ConditionStyle, FunctionBodyStyle};
        crate::format::Style {
            let_prefix: self.let_prefix.format_style(),
            infer: self.infer.format_style(),
            blocks: match self.blocks {
                BlockPolicy::Either => BlockStyle::Preserve,
                BlockPolicy::Braces => BlockStyle::Braces,
                BlockPolicy::Indent => BlockStyle::Indent,
            },
            function_bodies: match self.function_bodies {
                FunctionBodyPolicy::Either => FunctionBodyStyle::Preserve,
                FunctionBodyPolicy::Block => FunctionBodyStyle::Block,
                FunctionBodyPolicy::Expression => FunctionBodyStyle::Expression,
            },
            conditions: match self.conditions {
                ConditionPolicy::Either => ConditionStyle::Preserve,
                ConditionPolicy::Parenthesized => ConditionStyle::Parenthesized,
                ConditionPolicy::Bare => ConditionStyle::Bare,
            },
        }
    }

    pub(crate) fn check(
        self,
        id: crate::source::SourceId,
        syntax: &crate::parser::SourceSyntax,
    ) -> Result<(), crate::diagnostic::Diagnostic> {
        if let Some((span, reason, option)) = self.first_mismatch(syntax) {
            return Err(crate::diagnostic::Diagnostic::new(
                format!("project {reason}. Use cerune fmt <file> {option}"),
                span.with_source(id),
            ));
        }
        Ok(())
    }

    pub(crate) fn check_repl(
        self,
        syntax: &crate::parser::SourceSyntax,
    ) -> Result<(), crate::diagnostic::Diagnostic> {
        if let Some((span, reason, _)) = self.first_mismatch(syntax) {
            return Err(crate::diagnostic::Diagnostic::new(
                format!("REPL {reason}"),
                span,
            ));
        }
        Ok(())
    }

    fn first_mismatch(
        self,
        syntax: &crate::parser::SourceSyntax,
    ) -> Option<(crate::source::Span, &'static str, &'static str)> {
        let bodies = syntax.function_bodies.iter().filter_map(|body| {
            match (self.function_bodies, body.expression) {
                (FunctionBodyPolicy::Block, true) => Some((
                    body.open,
                    "requires a return block for this function",
                    "--function-bodies block",
                )),
                (FunctionBodyPolicy::Expression, false) => Some((
                    body.open,
                    "requires an expression body for this function",
                    "--function-bodies expression",
                )),
                _ => None,
            }
        });
        let block = syntax
            .blocks
            .iter()
            .filter_map(|b| match (self.blocks, b.indented) {
                (BlockPolicy::Braces, true) => {
                    Some((b.open, "requires braces for this block", "--blocks braces"))
                }
                (BlockPolicy::Indent, false) => Some((
                    b.open,
                    "requires indentation for this block",
                    "--blocks indent",
                )),
                _ => None,
            });
        let conditions = syntax
            .conditions
            .iter()
            .filter_map(|c| match self.conditions {
                ConditionPolicy::Parenthesized if !c.parenthesized() => Some((
                    c.span,
                    "requires parentheses around this condition",
                    "--conditions parenthesized",
                )),
                ConditionPolicy::Bare if !c.optional.is_empty() => {
                    Some((c.span, "requires a bare condition", "--conditions bare"))
                }
                _ => None,
            });
        // An inner block is closed before its parent. Diagnose the earliest
        // offending spelling, including a binding in a for header.
        bodies
            .chain(block)
            .chain(conditions)
            .chain(self.binding_mismatch(&syntax.bindings))
            .min_by_key(|(span, _, _)| span.start())
    }

    fn binding_mismatch(
        self,
        bindings: &[crate::parser::BindingSyntax],
    ) -> Option<(crate::source::Span, &'static str, &'static str)> {
        use LetPolicy::{Forbidden, Optional, Required};
        if self.let_prefix == Optional && self.infer == Optional {
            return None;
        }
        for binding in bindings {
            let mismatch = match (self.let_prefix, binding.let_span) {
                (Required, None) => (
                    binding.start,
                    "requires 'let' before this binding",
                    "--let show",
                ),
                (Forbidden, Some(span)) => {
                    (span, "forbids 'let' before this binding", "--let hide")
                }
                _ => {
                    let Some(site) = binding.inference else {
                        continue;
                    };
                    match (self.infer, site.keyword) {
                        (Required, None) => (
                            site.colon,
                            "requires 'infer' after ':' for an inferred type",
                            "--infer show",
                        ),
                        (Forbidden, Some(span)) => {
                            (span, "forbids 'infer' for an inferred type", "--infer hide")
                        }
                        _ => continue,
                    }
                }
            };
            return Some(mismatch);
        }
        None
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sources {
    roots: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub kind: String,
    pub entry: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocalDependency {
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        deserialize_with = "dependency_path"
    )]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

fn dependency_path<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    let path = String::deserialize(input)?;
    if path.is_empty() {
        return Err(serde::de::Error::custom("empty dependency path"));
    }
    Ok(path)
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GitSource {
    pub url: String,
    pub rev: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subdir: Option<String>,
}

impl GitSource {
    pub fn valid_request(url: &str, revision: &str, subdir: Option<&str>) -> bool {
        valid_repository_url(url)
            && valid_revision(revision)
            && subdir.is_none_or(valid_archive_path)
    }

    fn validate(&self) -> bool {
        Self::valid_request(&self.url, &self.rev, self.subdir.as_deref())
            && self.sha256.len() == 64
            && lowercase_hex(&self.sha256)
    }
}

#[cfg(any(unix, windows))]
pub use dependencies::catalog::{CatalogRelease, Pin as CatalogSelection};
#[cfg(any(unix, windows))]
pub const PACKAGE_CATALOG_LIMIT: u64 = MAX_BYTES;
#[cfg(any(unix, windows))]
pub const SOURCE_PACKAGE_LIMIT: u64 = dependencies::git_archive::LIMIT;

#[cfg(any(unix, windows))]
pub const GIT_ARCHIVE_LIMIT: u64 = dependencies::git_archive::LIMIT;

/// Inspect the exact bytes to be saved by project fetch. Check the project manifest as well.
#[cfg(any(unix, windows))]
pub fn inspect_git_archive(
    url: &str,
    revision: &str,
    subdir: Option<&str>,
    bytes: &[u8],
) -> Result<GitSource, String> {
    if !GitSource::valid_request(url, revision, subdir) || bytes.len() as u64 > GIT_ARCHIVE_LIMIT {
        return Err("invalid Git archive request".into());
    }
    let temp = dependencies::git_archive::unpack(bytes, revision).map_err(|e| e.to_string())?;
    read_targets(&temp.path().join(subdir.unwrap_or("")).join("Cerune.toml"))?;
    Ok(GitSource {
        url: url.into(),
        rev: revision.into(),
        subdir: subdir.map(str::to_owned),
        sha256: dependencies::digest(bytes),
    })
}

fn lowercase_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_archive_path(name: &str) -> bool {
    name.len() <= 4096
        && name.split('/').all(|part| {
            crate::runtime::files::validate_name(part).is_ok() && !part.eq_ignore_ascii_case(".git")
        })
}

fn valid_revision(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && lowercase_hex(value)
}

fn valid_repository_url(value: &str) -> bool {
    let Some((authority, path)) = value
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    !authority.is_empty()
        && !path.is_empty()
        && !authority.contains('@')
        && !value.contains(['?', '#', '\\'])
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeProfile {
    backend: String,
    transformations: Vec<String>,
}
impl NativeProfile {
    pub fn uses_ssa(&self) -> bool {
        self.transformations.iter().any(|pass| pass == "ssa")
    }
    pub fn record(&self, name: &str) -> serde_json::Value {
        serde_json::json!({"name":name, "backend":self.backend, "transformations":self.transformations})
    }
}

#[derive(Serialize)]
pub struct TargetList {
    pub schema: &'static str,
    pub project: Project,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syntax: Option<Syntax>,
    pub roots: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, LocalDependency>,
    pub targets: BTreeMap<String, Target>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, NativeProfile>,
}

pub mod permissions;

pub fn portable_relative(value: &str) -> bool {
    !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && value.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

#[cfg(any(unix, windows))]
mod dependencies;
#[cfg(any(unix, windows))]
pub use dependencies::graph::{PackageInfo, ProjectGraph, project_graph};
#[cfg(any(unix, windows))]
pub use dependencies::lock::{DependencyChange, DependencyLockDiff, dependency_lock_diff};
#[cfg(any(unix, windows))]
mod files;

mod checked;
pub use checked::{CheckedFile, CheckedSources, FileKind, source_sha256};

#[cfg(any(unix, windows))]
pub fn check_targets(manifest: &Path, grant: &Path) -> Result<TargetList, String> {
    check_all(manifest, grant, |_, _| {})
}

#[cfg(not(any(unix, windows)))]
pub fn check_target_sources(
    _: &Path,
    _: &Path,
) -> Result<(TargetList, BTreeMap<String, CheckedSources>), String> {
    Err("project source checks require a supported host filesystem".into())
}

#[cfg(any(unix, windows))]
pub fn check_target_sources(
    manifest: &Path,
    grant: &Path,
) -> Result<(TargetList, BTreeMap<String, CheckedSources>), String> {
    let mut sources = BTreeMap::new();
    let list = check_all(manifest, grant, |name, compilation| {
        sources.insert(name.to_owned(), CheckedSources::from(compilation));
    })?;
    Ok((list, sources))
}

#[cfg(not(any(unix, windows)))]
pub fn check_targets(_: &Path, _: &Path) -> Result<TargetList, String> {
    Err("project source checks require a supported host filesystem".into())
}

#[cfg(any(unix, windows))]
fn check_all(
    manifest: &Path,
    grant: &Path,
    mut record: impl FnMut(&str, &crate::modules::Compilation),
) -> Result<TargetList, String> {
    let list = read_targets(manifest)?;
    let files = authorized_files(manifest, grant, &list)?;
    let mut checker = crate::modules::ProjectChecker::new(&files);
    for (name, target) in &list.targets {
        let source = check_one(&mut checker, name, target, &files, None)?;
        record(name, &source);
    }
    Ok(list)
}

#[cfg(any(unix, windows))]
fn check_one(
    checker: &mut crate::modules::ProjectChecker<'_>,
    name: &str,
    target: &Target,
    files: &dependencies::ProjectSources,
    imports: Option<&mut Vec<crate::modules::ResolvedImport>>,
) -> Result<crate::modules::Compilation, String> {
    use crate::modules::ProjectRoot;
    let root = if target.kind == "library" {
        ProjectRoot::Library
    } else {
        ProjectRoot::Executable
    };
    let mut source = checker
        .load_root(Path::new(&target.entry), root, imports)
        .map_err(|e| format!("target {name} ({}): {e}", target.entry))?;
    source.dependency_lock_sha256 = files.lock_sha256.clone();
    Ok(source)
}

#[cfg(any(unix, windows))]
fn authorized_files(
    manifest: &Path,
    grant: &Path,
    list: &TargetList,
) -> Result<dependencies::ProjectSources, String> {
    project_sources(manifest, grant, list, list.project.lock_dependencies)
}

#[cfg(any(unix, windows))]
pub fn write_dependency_lock(manifest: &Path, grant: &Path, output: &Path) -> Result<(), String> {
    let list = read_targets(manifest)?;
    let sources = project_sources(manifest, grant, &list, false)?;
    write_new_project_file(output, &sources.generate_lock()?, "dependency lock")
}

#[cfg(any(unix, windows))]
pub fn pack_libraries(manifest: &Path, grant: &Path, output: &Path) -> Result<String, String> {
    let list = read_targets(manifest)?;
    let sources = authorized_files(manifest, grant, &list)?;
    let bytes = sources.pack().map_err(|e| e.to_string())?;
    write_new_project_file(output, &bytes, "source package")?;
    Ok(dependencies::digest(&bytes))
}

#[cfg(any(unix, windows))]
pub fn write_package_catalog(
    directory: &Path,
    files: &[String],
    output: &Path,
) -> Result<(), String> {
    let bytes = dependencies::catalog::publish(directory, files).map_err(|e| e.to_string())?;
    write_new_project_file(output, &bytes, "package catalog")
}

#[cfg(any(unix, windows))]
fn write_new_project_file(output: &Path, bytes: &[u8], kind: &str) -> Result<(), String> {
    use std::io::Write;
    let mut file =
        tempfile::NamedTempFile::new_in(manifest_directory(output)).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|()| file.flush())
        .map_err(|e| e.to_string())?;
    file.persist_noclobber(output)
        .map_err(|e| format!("could not save new {kind}: {e}"))?;
    Ok(())
}

#[cfg(any(unix, windows))]
fn project_sources(
    manifest: &Path,
    grant: &Path,
    list: &TargetList,
    use_lock: bool,
) -> Result<dependencies::ProjectSources, String> {
    let parent = manifest_directory(manifest);
    let directory = grant
        .canonicalize()
        .map_err(|e| format!("source read permission: {e}"))?;
    if parent.canonicalize().map_err(|e| e.to_string())? != directory {
        return Err("--allow-read must identify the directory containing the manifest".into());
    }
    dependencies::ProjectSources::new(&directory, list, use_lock)
        .map_err(|e| format!("project sources: {e}"))
}

pub fn manifest_directory(manifest: &Path) -> &Path {
    manifest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

impl TargetList {
    pub fn native_profile(&self, name: &str) -> Result<&NativeProfile, String> {
        self.profiles
            .get(name)
            .ok_or_else(|| format!("unknown project build profile {name}"))
    }
    #[cfg(any(unix, windows))]
    pub fn check_read_grant(&self, manifest: &Path, grant: &Path) -> Result<(), String> {
        self.checked_dependency_lock(manifest, grant).map(|_| ())
    }

    /// Verify the read grant and return the digest of the exact lock bytes accepted by the loader.
    #[cfg(any(unix, windows))]
    pub fn checked_dependency_lock(
        &self,
        manifest: &Path,
        grant: &Path,
    ) -> Result<Option<String>, String> {
        Ok(authorized_files(manifest, grant, self)?.lock_sha256)
    }

    pub fn record_dependencies(&self, plan: &mut serde_json::Value) {
        if self.project.lock_dependencies {
            plan["dependency_lock"] = serde_json::json!("Cerune.lock");
        }
        if !self.dependencies.is_empty() {
            plan["dependencies"] = serde_json::json!(self.dependencies);
        }
    }

    pub fn application(&self, name: &str) -> Result<&Target, String> {
        let target = self
            .targets
            .get(name)
            .ok_or_else(|| format!("unknown project target: {name}"))?;
        if target.kind != "application" {
            return Err(format!(
                "target {name} has kind {}, expected application",
                target.kind
            ));
        }
        Ok(target)
    }

    #[cfg(any(unix, windows))]
    pub fn load_application(
        &self,
        manifest: &Path,
        grant: &Path,
        name: &str,
    ) -> Result<crate::modules::Compilation, String> {
        self.application(name)?;
        self.load_target(manifest, grant, name)
    }

    /// Compile a registered target, checking its root as an executable or a library.
    #[cfg(any(unix, windows))]
    pub fn load_target(
        &self,
        manifest: &Path,
        grant: &Path,
        name: &str,
    ) -> Result<crate::modules::Compilation, String> {
        let target = self
            .targets
            .get(name)
            .ok_or_else(|| format!("unknown project target: {name}"))?;
        let files = authorized_files(manifest, grant, self)?;
        let mut checker = crate::modules::ProjectChecker::new(&files);
        check_one(&mut checker, name, target, &files, None)
    }

    #[cfg(not(any(unix, windows)))]
    pub fn load_target(
        &self,
        _: &Path,
        _: &Path,
        _: &str,
    ) -> Result<crate::modules::Compilation, String> {
        Err("project compilation requires a supported host filesystem".into())
    }

    #[cfg(not(any(unix, windows)))]
    pub fn load_application(
        &self,
        _: &Path,
        _: &Path,
        _: &str,
    ) -> Result<crate::modules::Compilation, String> {
        Err("project execution requires a supported host filesystem".into())
    }
}

pub fn read_manifest<T: serde::de::DeserializeOwned>(path: &Path, kind: &str) -> Result<T, String> {
    let metadata = path.metadata().map_err(|e| format!("manifest: {e}"))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("manifest must be a regular file of at most 65536 bytes".into());
    }
    parse_manifest(
        File::open(path).map_err(|e| format!("manifest: {e}"))?,
        kind,
    )
}

fn parse_manifest<T: serde::de::DeserializeOwned>(file: File, kind: &str) -> Result<T, String> {
    parse_manifest_bytes(&read_manifest_bytes(file)?, kind)
}

fn read_manifest_bytes(file: File) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("manifest: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("manifest exceeds 65536 bytes".into());
    }
    Ok(bytes)
}

fn parse_manifest_bytes<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    kind: &str,
) -> Result<T, String> {
    let source = std::str::from_utf8(bytes).map_err(|_| "manifest must be UTF-8")?;
    toml::from_str(source).map_err(|e: toml::de::Error| {
        let at = e.span().map(|s| s.start).unwrap_or(0);
        // Report the location without echoing the configuration text.
        format!("invalid {kind} manifest at byte {at} (expected schema 1 fields and types)")
    })
}

pub fn read_targets(path: &Path) -> Result<TargetList, String> {
    validate_manifest(read_manifest(path, "project")?)
}

fn validate_manifest(manifest: Manifest) -> Result<TargetList, String> {
    if manifest.schema != 1 {
        return Err("unsupported project schema (expected 1)".into());
    }
    if !identifier(&manifest.project.name) || manifest.targets.is_empty() {
        return Err("expected a project name and at least one target".into());
    }
    if manifest
        .project
        .default_target
        .as_ref()
        .is_some_and(|name| !manifest.targets.contains_key(name))
    {
        return Err("default-target must name a declared target".into());
    }
    for (name, dependency) in &manifest.dependencies {
        if dependency
            .package
            .as_deref()
            .is_some_and(|p| !identifier(p))
        {
            return Err(format!(
                "dependency {name} requires a valid project name in package"
            ));
        }
        if dependency.version.as_deref().is_some_and(|v| {
            v.trim().is_empty() || v != v.trim() || v.chars().any(char::is_control)
        }) {
            return Err(format!(
                "dependency {name} requires a nonempty, single-line version label without surrounding whitespace"
            ));
        }
        if dependency.catalog.is_some() || dependency.require.is_some() {
            if !identifier(name)
                || !dependency.path.is_empty()
                || dependency.git.is_some()
                || dependency.sha256.is_some()
                || dependency.version.is_some()
                || dependency.package.is_none()
                || !dependency
                    .catalog
                    .as_deref()
                    .is_some_and(valid_archive_path)
                || !dependency
                    .require
                    .as_deref()
                    .is_some_and(|r| semver::VersionReq::parse(r).is_ok())
            {
                return Err(format!(
                    "dependency {name} requires catalog, package and a valid version requirement together"
                ));
            }
            continue;
        }
        if let Some(hash) = &dependency.sha256
            && (dependency.git.is_some() || hash.len() != 64 || !lowercase_hex(hash))
        {
            return Err(format!(
                "dependency {name} requires one source package SHA-256 (64 lowercase hex digits) or a Git pin"
            ));
        }
        if dependency.git.as_ref().is_some_and(|git| !git.validate()) {
            return Err(format!(
                "dependency {name} requires an HTTPS URL, full lowercase Git commit ID and archive SHA-256"
            ));
        }
        if !identifier(name) || !portable_relative(&dependency.path) {
            return Err(
                "expected a dependency name and a portable relative project directory".into(),
            );
        }
    }
    for (name, profile) in &manifest.profiles {
        if !identifier(name) || profile.backend != "native" {
            return Err(format!(
                "profile {name} requires a valid name and the native backend"
            ));
        }
        if !profile.transformations.is_empty() && profile.transformations != ["ssa"] {
            return Err(format!(
                "profile {name} transformations must be [] or [\"ssa\"]"
            ));
        }
    }
    let roots = manifest.sources.roots;
    let mut seen = BTreeSet::new();
    if roots.is_empty()
        || roots
            .iter()
            .any(|r| (r != "." && !portable_relative(r)) || !seen.insert(r))
    {
        return Err("expected distinct relative source roots".into());
    }
    let mut entries = BTreeSet::new();
    for (name, target) in &manifest.targets {
        if !identifier(name) {
            return Err("invalid target name".into());
        }
        if !matches!(
            target.kind.as_str(),
            "application" | "example" | "test" | "experiment" | "library"
        ) {
            return Err(format!("unsupported kind for target {name}"));
        }
        if !portable_relative(&target.entry)
            || !target.entry.ends_with(".ceru")
            || !roots.iter().any(|root| {
                root == "." || (&target.entry != root && Path::new(&target.entry).starts_with(root))
            })
        {
            return Err(format!(
                "target {name} needs a relative .ceru entry under a declared root"
            ));
        }
        if !entries.insert(&target.entry) {
            return Err(format!("duplicate entry for target {name}"));
        }
    }
    Ok(TargetList {
        schema: "cerune-project-list-v1",
        project: manifest.project,
        syntax: manifest.syntax,
        roots,
        dependencies: manifest.dependencies,
        targets: manifest.targets,
        profiles: manifest.profiles,
    })
}
