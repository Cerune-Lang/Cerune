//! Describe validated image bytes without connecting program resources.
use super::{Code, open_image};
use cerune_lang::project::{CheckedSources, FileKind};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
    num::NonZeroU32,
};

const USAGE: &str = "usage: cerune inspect-image (ir|vm) (<file>|--image-stdin) [--json]";

// Hash exactly the bytes consumed by the bounded loader, even for pipes.
struct ImageReader<'a, R> {
    input: R,
    hash: &'a mut Sha256,
    bytes: &'a mut usize,
}

impl<R: Read> Read for ImageReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(buf)?;
        self.hash.update(&buf[..n]);
        *self.bytes += n;
        Ok(n)
    }
}

#[derive(Serialize)]
struct Limits {
    call_depth_limit: NonZeroU32,
    string_heap_limit: u64,
    array_heap_limit: u64,
}

#[derive(Serialize)]
struct ConstantEvaluation {
    id: usize,
    evaluation_steps: usize,
}

#[derive(Serialize)]
pub(super) struct Report<'a> {
    schema: &'static str,
    route: &'a str,
    format_version: u16,
    semantics_version: u16,
    image_bytes: usize,
    pub(super) image_sha256: String,
    pub(super) sources: CheckedSources,
    limits: Limits,
    operations: BTreeSet<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    constant_evaluations: Vec<ConstantEvaluation>,
}

impl Report<'_> {
    pub(super) fn write_text(&self, mut out: impl Write) -> io::Result<()> {
        writeln!(out, "route\t{}", self.route)?;
        writeln!(out, "format_version\t{}", self.format_version)?;
        writeln!(out, "semantics_version\t{}", self.semantics_version)?;
        writeln!(out, "image_bytes\t{}", self.image_bytes)?;
        writeln!(out, "image_sha256\t{}", self.image_sha256)?;
        writeln!(out, "source_sha256\t{}", self.sources.source_sha256)?;
        writeln!(out, "call_depth_limit\t{}", self.limits.call_depth_limit)?;
        writeln!(out, "string_heap_limit\t{}", self.limits.string_heap_limit)?;
        writeln!(out, "array_heap_limit\t{}", self.limits.array_heap_limit)?;
        for file in &self.sources.files {
            let kind = match &file.kind {
                FileKind::User => "user".to_owned(),
                FileKind::Standard { module, version } => format!("{module}@{version}"),
            };
            writeln!(
                out,
                "source\t{}\t{kind}\t{}\t{}\t{:?}",
                file.id, file.utf8_bytes, file.sha256, file.name
            )?;
        }
        for operation in &self.operations {
            writeln!(out, "operation\t{operation}")?;
        }
        for entry in &self.constant_evaluations {
            writeln!(
                out,
                "constant_evaluation\t{}\t{}",
                entry.id, entry.evaluation_steps
            )?;
        }
        Ok(())
    }
}

pub(crate) fn inspect(args: Vec<String>) -> Result<(), String> {
    let (args, json) = crate::parse_flag(args, "--json")?;
    let [route, file] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if file.starts_with("--") && file != "--image-stdin" {
        return Err(USAGE.into());
    }
    let report = describe(route, USAGE, || open_image(file))?;
    let mut out = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut out, &report).map_err(|e| e.to_string())?;
        writeln!(out)
    } else {
        report.write_text(&mut out)
    }
    .and_then(|_| out.flush())
    .map_err(|e| e.to_string())
}

pub(super) fn describe<'a, R: Read>(
    route: &'a str,
    usage: &str,
    open: impl FnOnce() -> Result<R, String>,
) -> Result<Report<'a>, String> {
    let mut hash = Sha256::new();
    let mut image_bytes = 0;
    let code = Code::load(route, usage, || {
        Ok(ImageReader {
            input: open()?,
            hash: &mut hash,
            bytes: &mut image_bytes,
        })
    })?;
    let (format_version, semantics_version, sources, limits, operations, constants) = match &code {
        Code::Ir(i) => (
            i.format_version(),
            i.semantics_version(),
            i.sources(),
            Limits {
                call_depth_limit: i.call_depth_limit(),
                string_heap_limit: i.program().string_heap_limit,
                array_heap_limit: i.program().array_heap_limit,
            },
            i.operations(),
            i.program().constant_definitions.as_slice(),
        ),
        Code::Vm(i) => (
            i.format_version(),
            i.semantics_version(),
            i.sources(),
            Limits {
                call_depth_limit: i.call_depth_limit(),
                string_heap_limit: i.program().string_heap_limit,
                array_heap_limit: i.program().array_heap_limit,
            },
            i.operations(),
            i.constants(),
        ),
    };
    // Match emit-ir by declaration ID while keeping constant names and values out of the report.
    let constant_evaluations = constants
        .iter()
        .filter_map(|constant| {
            Some(ConstantEvaluation {
                id: constant.id,
                evaluation_steps: constant.evaluation_steps?,
            })
        })
        .collect();
    Ok(Report {
        schema: "cerune-image-inspection-v1",
        route,
        format_version,
        semantics_version,
        image_bytes,
        image_sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        sources: CheckedSources::from(sources),
        limits,
        operations,
        constant_evaluations,
    })
}
