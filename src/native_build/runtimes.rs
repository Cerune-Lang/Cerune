//! The exact static link inputs used by a Native build and checked again at release.
use super::archive;
use super::process_runtime::{self, Snapshot};
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn db_filename(target: Target) -> &'static str {
    match target {
        Target::X86_64PcWindowsMsvc => "sqlite-runtime.lib",
        Target::X86_64UnknownLinuxGnu => "sqlite-runtime.a",
    }
}
fn database_record(target: Target, source: &str, name: &str, bytes: &[u8]) -> Value {
    json!({
        "schema": "cerune-native-db-runtime-v1", "target": target.triple(), "linkage": "static",
        "required_abi": {"name": "cerune-db-v1", "version": 1},
        "archive": {"source_path": source, "path": name, "bytes": bytes.len(),
            "sha256": archive::hash(bytes), "validation": "archive-members-target-and-external-link"},
        "configuration": {"schema": "cerune-sqlite-config-v1", "binding": "execution-time-json",
            "embedded": false, "startup": {"marker": "--cerune-runtime-v1", "option": "--db-config", "delimiter": "--"}},
        "system_link_args": db_libraries(target), "executed_for_validation": false
    })
}
pub(super) fn db_libraries(target: Target) -> Vec<&'static str> {
    let mut args = archive::rust_libraries(target);
    if target == Target::X86_64PcWindowsMsvc {
        args.extend([
            "-Wl,/nodefaultlib:libcmt",
            "-lmsvcrt",
            "-llegacy_stdio_definitions",
        ]);
    }
    args
}

type ArchiveInputs = Vec<(&'static str, Vec<u8>)>;

#[derive(Clone)]
pub(crate) struct Runtimes {
    pub process: Option<Value>,
    pub database: Option<Value>,
}
impl Runtimes {
    pub(super) fn snapshot(
        process: Option<Snapshot>,
        db_path: Option<&Path>,
        target: Target,
    ) -> Result<(Self, ArchiveInputs), String> {
        let mut records = Self {
            process: process.as_ref().map(|p| p.record.clone()),
            database: None,
        };
        let mut archives = Vec::new();
        if let Some(path) = db_path {
            let (source, bytes) = archive::read(path, target)?;
            let name = if let Some(p) = &process
                && p.record["archive"]["source_path"] == source
            {
                if bytes != p.bytes {
                    return Err("runtime archive changed between selections".into());
                }
                p.name
            } else {
                db_filename(target)
            };
            records.database = Some(database_record(target, &source, name, &bytes));
            if name == db_filename(target) {
                archives.push((name, bytes));
            }
        }
        if let Some(p) = process {
            archives.insert(0, (p.name, p.bytes));
        }
        Ok((records, archives))
    }
    pub(crate) fn read(manifest: &Value) -> Result<Self, String> {
        let result = Self {
            process: manifest.get("process_runtime").cloned(),
            database: manifest.get("db_runtime").cloned(),
        };
        if manifest["schema"] != result.schema("cerune-native-build") {
            return Err("unsupported build schema or inconsistent runtime records".into());
        }
        Ok(result)
    }
    pub(crate) fn schema(&self, prefix: &str) -> String {
        let version = if self.database.is_some() {
            3
        } else if self.process.is_some() {
            2
        } else {
            1
        };
        format!("{prefix}-v{version}")
    }
    pub(crate) fn policy(&self) -> &'static str {
        match (self.process.is_some(), self.database.is_some()) {
            (false, false) => "target-system-runtime",
            (true, false) => process_runtime::POLICY,
            (false, true) => "target-system-runtime+db-runtime-v1",
            (true, true) => "target-system-runtime+process-runtime-v1+db-runtime-v1",
        }
    }
    pub(crate) fn linked(&self) -> bool {
        self.process.is_some() || self.database.is_some()
    }
    pub(super) fn description(&self) -> &'static str {
        if self.database.is_some() {
            "in-object-and-static-runtime-archives"
        } else {
            "in-object-and-static-process-archive"
        }
    }
    fn shared(&self) -> bool {
        matches!((&self.process, &self.database), (Some(p), Some(d)) if p["archive"]["source_path"] == d["archive"]["source_path"])
    }
    pub(crate) fn archives(&self, target: Target) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.process.is_some() {
            names.push(process_runtime::filename(target));
        }
        if self.database.is_some() && !self.shared() {
            names.push(db_filename(target));
        }
        names
    }
    pub(crate) fn write(&self, record: &mut Value, prefix: &str, policy_key: &str) {
        record["schema"] = self.schema(prefix).into();
        record[policy_key] = self.policy().into();
        if let Some(p) = &self.process {
            record["process_runtime"] = p.clone();
        }
        if let Some(d) = &self.database {
            record["db_runtime"] = d.clone();
        }
    }
    pub(crate) fn validate(
        &self,
        files: &BTreeMap<String, Vec<u8>>,
        target: Target,
    ) -> Result<(), String> {
        let parse =
            |name: &str| serde_json::from_slice::<Value>(&files[name]).map_err(|e| e.to_string());
        let runtime = parse("runtime.json")?;
        let plan = parse("link-plan.json")?;
        for (key, expected, prefix) in [
            (
                "process_runtime",
                self.process.as_ref(),
                "cerune_process_v1_",
            ),
            ("db_runtime", self.database.as_ref(), "cerune_db_v1_"),
        ] {
            let uses = runtime["external_symbols"].as_array().is_some_and(|v| {
                v.iter()
                    .any(|s| s.as_str().is_some_and(|s| s.starts_with(prefix)))
            });
            if expected != runtime.get(key)
                || expected != plan.get(key)
                || uses != expected.is_some()
            {
                return Err(format!("inconsistent {key} records or external symbols"));
            }
        }
        if let Some(p) = &self.process {
            process_runtime::validate(p, target, &files[process_runtime::filename(target)])?;
        }
        if let Some(d) = &self.database {
            let name = if self.shared() {
                process_runtime::filename(target)
            } else {
                db_filename(target)
            };
            let bytes = &files[name];
            let source = d["archive"]["source_path"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("missing database runtime input path")?;
            if *d != database_record(target, source, name, bytes) {
                return Err("invalid database runtime record or archive hash".into());
            }
            archive::validate(bytes, target)?;
        }
        if self.linked() {
            let mut inputs = vec!["program.o"];
            inputs.extend(self.archives(target));
            let args = super::link::runtime_arguments(target, self);
            // Older Win64 v2 builds relied on the linker to resolve the UCRT printf functions.
            let legacy_args = target == Target::X86_64PcWindowsMsvc
                && self.database.is_none()
                && args
                    .last()
                    .is_some_and(|s| s == "-llegacy_stdio_definitions")
                && plan["args"] == json!(&args[..args.len() - 1]);
            if plan["inputs"] != json!(inputs)
                || plan["runtime"] != self.policy()
                || plan["adapter"] != "clang-driver-v1"
                || (plan["args"] != json!(args) && !legacy_args)
                || runtime["cerune_runtime"] != self.description()
            {
                return Err("inconsistent runtime link plan".into());
            }
        }
        Ok(())
    }
}
