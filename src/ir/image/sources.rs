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
}

#[derive(Clone)]
pub(super) struct Inputs<'a> {
    pub entry: &'a SourceFile,
    pub imports: Vec<ImportedFile>,
}

impl<'a> Inputs<'a> {
    pub(super) fn one(entry: &'a SourceFile) -> Result<Self, &'static str> {
        check_user(entry)?;
        if entry.text().len() > MAX_SOURCE_BYTES || entry.name().len() > super::MAX_BYTES {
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
            check_user(file)?;
            size = add_size(size, file.text())?;
            if file.id().index() > MAX_FILES || file.name().len() > super::LEGACY_BYTES {
                return Err("image source table too large");
            }
            inputs.imports.push(ImportedFile {
                id: file.id().index(),
                name: file.name().to_owned(),
                text: file.text().to_owned(),
            });
        }
        Ok(inputs)
    }
}

fn check_user(file: &SourceFile) -> Result<(), &'static str> {
    if file.kind() != SourceKind::User {
        return Err("standard module sources are not supported in images");
    }
    Ok(())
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
    for file in std::iter::once(ImportedFile { id, name, text }).chain(imports) {
        size = add_size(size, &file.text)?;
        if !portable_relative(&file.name) || !names.insert(file.name.clone()) {
            return Err("invalid or duplicate image source name");
        }
        if map.add(file.name, file.text).index() != file.id {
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
