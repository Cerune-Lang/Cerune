//! Source records are display data. Loading never opens a recorded path.
use super::{
    MAX_BUNDLED_SOURCE_BYTES, MAX_PROJECT_FILE_BYTES, MAX_PROJECT_SOURCE_BYTES, MAX_SOURCE_BYTES,
    SourceFile, SourceMap, image_source,
};
use crate::{project::portable_relative, source::SourceKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_FILES: usize = 64;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportedFile {
    id: usize,
    name: String,
    text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_version"
    )]
    standard_version: Option<u32>,
}

// A missing field denotes a user file. If present, the value must be a number.
fn read_version<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(d).map(Some)
}

// The module text and version are checked against the compiler in restore().
// Check the complete call span before accepting a bundled operation.
pub(super) fn intrinsic(text: &str, range: std::ops::Range<usize>) -> Option<&str> {
    let (name, args) = text.get(range)?.split_once('(')?;
    // The parser includes the semicolon in a write statement's span.
    let end = match name {
        "__cerune_file_write_new" | "__cerune_file_write_bytes_new" => ");",
        _ => ")",
    };
    let args = args.strip_suffix(end)?;
    (!args.contains(['(', ')'])).then_some(name)
}

pub(super) fn standard_origin<'a>(
    sources: &'a SourceMap,
    span: super::Span,
    module: &str,
) -> Option<&'a str> {
    let file = sources.get(span.source_id())?;
    if matches!(
        file.kind(),
        SourceKind::Standard { identifier, .. } if identifier == module
    ) {
        intrinsic(file.text(), span.start()..span.end())
    } else {
        None
    }
}

pub(super) const BYTE_LOOKUP_MODULES: [&str; 3] = ["std:string", "std:num", "std:num::float"];

pub(super) fn bundled_lookup(map: &SourceMap, span: super::Span) -> bool {
    BYTE_LOOKUP_MODULES
        .iter()
        .any(|module| standard_origin(map, span, module) == Some("__cerune_string_byte_at"))
}

impl ImportedFile {
    pub(super) fn source_text(&self, id: usize) -> Option<&str> {
        (self.id == id).then_some(&self.text)
    }

    pub(super) fn standard_source(&self, id: usize, module: &str) -> Option<&str> {
        (self.id == id && self.is_standard() && self.name == module).then_some(&self.text)
    }

    pub(super) fn is_module(&self, name: &str) -> bool {
        self.is_standard() && self.name == name
    }

    pub(super) fn is_standard(&self) -> bool {
        self.standard_version.is_some()
    }
}

// Count each file once against the allowance for its kind.
#[derive(Default)]
struct SourceBytes {
    user: usize,
    standard: usize,
}

impl SourceBytes {
    fn add(&mut self, bytes: usize, standard: bool) -> Result<(), &'static str> {
        let (total, limit, per_file) = if standard {
            (
                &mut self.standard,
                MAX_BUNDLED_SOURCE_BYTES,
                MAX_SOURCE_BYTES,
            )
        } else {
            (
                &mut self.user,
                MAX_PROJECT_SOURCE_BYTES,
                MAX_PROJECT_FILE_BYTES,
            )
        };
        if bytes > per_file || bytes > limit - *total {
            return Err("source too large");
        }
        *total += bytes;
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Inputs<'a> {
    pub entry: &'a SourceFile,
    pub imports: Vec<ImportedFile>,
}

impl<'a> Inputs<'a> {
    pub(super) fn one(entry: &'a SourceFile) -> Result<Self, &'static str> {
        Self::start(entry, MAX_SOURCE_BYTES)
    }

    fn start(entry: &'a SourceFile, file_limit: usize) -> Result<Self, &'static str> {
        if entry.kind() != SourceKind::User {
            return Err("expected a user entry source");
        }
        if entry.text().len() > file_limit || entry.name().len() > super::WIDE_BYTES {
            return Err("source too large");
        }
        Ok(Self {
            entry,
            imports: Vec::new(),
        })
    }

    pub(super) fn from_map(map: &'a SourceMap) -> Result<Self, &'static str> {
        let mut files = map.files();
        let mut inputs = Self::start(
            files.next().ok_or("missing entry source")?,
            super::user_file_byte_limit(map),
        )?;
        let mut size = SourceBytes::default();
        size.add(inputs.entry.text().len(), false)?;
        for file in files {
            size.add(
                file.text().len(),
                matches!(file.kind(), SourceKind::Standard { .. }),
            )?;
            if file.id().index() > MAX_FILES || file.name().len() > super::LEGACY_BYTES {
                return Err("image source table too large");
            }
            inputs.imports.push(ImportedFile {
                id: file.id().index(),
                name: file.name().to_owned(),
                text: file.text().to_owned(),
                standard_version: match file.kind() {
                    SourceKind::User => None,
                    SourceKind::Standard { version, .. } => Some(version),
                },
            });
        }
        Ok(inputs)
    }
}

pub(super) fn has_wide_user_file(entry: &str, imports: &[ImportedFile]) -> bool {
    entry.len() > MAX_SOURCE_BYTES
        || imports
            .iter()
            .any(|f| !f.is_standard() && f.text.len() > MAX_SOURCE_BYTES)
}

pub(super) fn user_bytes(entry: &str, imports: &[ImportedFile]) -> usize {
    entry.len()
        + imports
            .iter()
            .filter(|f| !f.is_standard())
            .map(|f| f.text.len())
            .sum::<usize>()
}

pub(super) fn total_bytes(entry: &str, imports: &[ImportedFile]) -> usize {
    entry.len() + imports.iter().map(|f| f.text.len()).sum::<usize>()
}

pub(super) fn restore(
    id: usize,
    name: String,
    text: String,
    imports: Vec<ImportedFile>,
    modular: bool,
) -> Result<SourceMap, &'static str> {
    if !modular {
        if !imports.is_empty() {
            return Err("imported sources require a newer image format");
        }
        return image_source(id, name, text);
    }
    if id != 1 || imports.is_empty() || imports.len() >= MAX_FILES {
        return Err("invalid image source table");
    }
    if name.len() > super::WIDE_BYTES {
        return Err("source too large");
    }
    if imports
        .iter()
        .any(|file| file.name.len() > super::LEGACY_BYTES)
    {
        return Err("image source table too large");
    }
    let mut map = SourceMap::new();
    let mut names = HashSet::new();
    let mut size = SourceBytes::default();
    let entry = ImportedFile {
        id,
        name,
        text,
        standard_version: None,
    };
    for file in std::iter::once(entry).chain(imports) {
        size.add(file.text.len(), file.is_standard())?;
        if !names.insert(file.name.clone()) {
            return Err("duplicate image source name");
        }
        let restored = if let Some(version) = file.standard_version {
            let (identifier, bundled_version, text) = crate::modules::standard_source(&file.name)
                .ok_or("unknown standard module in image")?;
            if version != bundled_version || file.text != text {
                return Err("standard module version or text differs from this compiler");
            }
            map.add_standard(identifier, version, text)
        } else {
            if !portable_relative(&file.name) {
                return Err("invalid image source name");
            }
            map.add(file.name, file.text)
        };
        if restored.index() != file.id {
            return Err("invalid image source id");
        }
    }
    if size.user > MAX_SOURCE_BYTES && super::user_file_byte_limit(&map) == MAX_SOURCE_BYTES {
        return Err("source too large");
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_each_kind_of_source_for_its_own_utf8_bytes() {
        let mut counts = SourceBytes::default();
        assert_eq!(
            counts.add(MAX_PROJECT_FILE_BYTES + 1, false),
            Err("source too large")
        );
        counts.add(MAX_PROJECT_FILE_BYTES, false).unwrap();
        counts.add(MAX_PROJECT_FILE_BYTES, false).unwrap();
        assert_eq!(
            counts.add(MAX_SOURCE_BYTES + 1, true),
            Err("source too large")
        );
        counts.add(MAX_SOURCE_BYTES, true).unwrap();
        for (standard, remaining) in [
            (true, MAX_BUNDLED_SOURCE_BYTES - MAX_SOURCE_BYTES),
            (false, MAX_PROJECT_FILE_BYTES),
        ] {
            counts.add(remaining - 3, standard).unwrap();
            counts.add("月".len(), standard).unwrap();
            assert_eq!(counts.add(1, standard), Err("source too large"));
        }
    }

    #[test]
    fn count_the_entry_once_and_budget_utf8_bytes_across_files() {
        let imports = |count: usize| {
            (2..=count)
                .map(|id| ImportedFile {
                    id,
                    name: format!("lib/{id}.ceru"),
                    standard_version: None,
                    text: match id {
                        2 => "月".into(),
                        3 | 4 => " ".repeat(MAX_PROJECT_FILE_BYTES),
                        _ => String::new(),
                    },
                })
                .collect()
        };
        let read = |size, count| {
            restore(
                1,
                "main.ceru".into(),
                "x".repeat(size),
                imports(count),
                true,
            )
        };
        assert!(read(MAX_PROJECT_FILE_BYTES - 3, MAX_FILES).is_ok());
        assert!(read(MAX_PROJECT_FILE_BYTES - 2, MAX_FILES).is_err());
        assert!(read(0, MAX_FILES + 1).is_err());
    }
}
