//! Source records are display data. Loading never opens a recorded path.
use super::{MAX_SOURCE_BYTES, SourceFile, SourceMap, image_source};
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

pub(super) fn bundled_lookup(map: &SourceMap, span: super::Span) -> bool {
    ["std:string", "std:num"]
        .iter()
        .any(|module| standard_origin(map, span, module) == Some("__cerune_string_byte_at"))
}

impl ImportedFile {
    pub(super) fn standard_source(&self, id: usize, module: &str) -> Option<&str> {
        (self.id == id && self.is_standard() && self.name == module).then_some(&self.text)
    }

    pub(super) fn is_number_module(&self) -> bool {
        self.is_standard() && self.name == "std:num"
    }

    pub(super) fn is_standard(&self) -> bool {
        self.standard_version.is_some()
    }
}

#[derive(Clone)]
pub(super) struct Inputs<'a> {
    pub entry: &'a SourceFile,
    pub imports: Vec<ImportedFile>,
}

impl<'a> Inputs<'a> {
    pub(super) fn one(entry: &'a SourceFile) -> Result<Self, &'static str> {
        if entry.kind() != SourceKind::User {
            return Err("expected a user entry source");
        }
        if entry.text().len() > MAX_SOURCE_BYTES || entry.name().len() > super::WIDE_BYTES {
            return Err("source too large");
        }
        Ok(Self {
            entry,
            imports: Vec::new(),
        })
    }

    pub(super) fn from_map(map: &'a SourceMap) -> Result<Self, &'static str> {
        let mut files = map.files();
        let mut inputs = Self::one(files.next().ok_or("missing entry source")?)?;
        let mut size = inputs.entry.text().len();
        for file in files {
            size = add_size(size, file.text())?;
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

fn add_size(total: usize, text: &str) -> Result<usize, &'static str> {
    if text.len() > MAX_SOURCE_BYTES - total {
        return Err("source too large");
    }
    Ok(total + text.len())
}

pub(super) fn needs_more_space(entry: &str, imports: &[ImportedFile]) -> bool {
    entry.len() + imports.iter().map(|f| f.text.len()).sum::<usize>() > super::LEGACY_BYTES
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
    let mut map = SourceMap::new();
    let mut names = HashSet::new();
    let mut size = 0;
    let entry = ImportedFile {
        id,
        name,
        text,
        standard_version: None,
    };
    for file in std::iter::once(entry).chain(imports) {
        size = add_size(size, &file.text)?;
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
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_the_entry_once_and_budget_utf8_bytes_across_files() {
        let imports = |count: usize| {
            (2..=count)
                .map(|id| ImportedFile {
                    id,
                    name: format!("lib/{id}.ceru"),
                    standard_version: None,
                    text: if id == 2 { "月".into() } else { String::new() },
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
        assert!(read(MAX_SOURCE_BYTES - 3, MAX_FILES).is_ok());
        assert!(read(MAX_SOURCE_BYTES - 2, MAX_FILES).is_err());
        assert!(read(0, MAX_FILES + 1).is_err());
    }
}
