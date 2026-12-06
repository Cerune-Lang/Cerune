//! The exact static link inputs used by a Native build and checked again at release.
use super::archive;
use super::process_runtime::{self, Snapshot};
use cerune_lang::codegen::x86_64::Target;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn tcp_filename(target: Target) -> &'static str {
    match target {
        Target::X86_64PcWindowsMsvc => "tcp-runtime.lib",
        Target::X86_64UnknownLinuxGnu => "tcp-runtime.a",
    }
}
fn tcp_record(target: Target, source: &str, name: &str, bytes: &[u8]) -> Value {
    json!({
        "schema": "cerune-native-tcp-runtime-v1", "target": target.triple(), "linkage": "static",
        "required_abi": {"name": "cerune-tcp-v1", "version": 1},
        "archive": {"source_path": source, "path": name, "bytes": bytes.len(),
            "sha256": archive::hash(bytes), "validation": "archive-members-target-and-external-link"},
        "configuration": {"schema": "cerune-tcp-config-v1", "binding": "execution-time-json",
            "embedded": false, "startup": {"marker": "--cerune-runtime-v1", "option": "--tcp-config", "delimiter": "--"}},
        "system_link_args": super::link::runtime_libraries(target), "executed_for_validation": false
    })
}

type ArchiveInputs = Vec<(&'static str, Vec<u8>)>;

#[derive(Clone)]
pub(crate) struct Runtimes {
    pub process: Option<Value>,
    pub tcp: Option<Value>,
}
impl Runtimes {
    pub(super) fn snapshot(
        process: Option<Snapshot>,
        tcp_path: Option<&Path>,
        target: Target,
    ) -> Result<(Self, ArchiveInputs), String> {
        let mut records = Self {
            process: process.as_ref().map(|p| p.record.clone()),
            tcp: None,
        };
        let mut archives = Vec::new();
        if let Some(path) = tcp_path {
            let (source, bytes) = archive::read(path, target)?;
            let name = if let Some(p) = &process
                && p.record["archive"]["source_path"] == source
            {
                if bytes != p.bytes {
                    return Err("runtime archive changed between selections".into());
                }
                p.name
            } else {
                tcp_filename(target)
            };
            records.tcp = Some(tcp_record(target, &source, name, &bytes));
            if name == tcp_filename(target) {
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
            tcp: manifest.get("tcp_runtime").cloned(),
        };
        if manifest["schema"] != result.schema("cerune-native-build") {
            return Err("unsupported build schema or inconsistent runtime records".into());
        }
        Ok(result)
    }
    pub(crate) fn schema(&self, prefix: &str) -> String {
        let version = if self.tcp.is_some() {
            // v3 identifies builds that link the SQLite runtime.
            4
        } else if self.process.is_some() {
            2
        } else {
            1
        };
        format!("{prefix}-v{version}")
    }
    pub(crate) fn policy(&self) -> &'static str {
        match (self.process.is_some(), self.tcp.is_some()) {
            (false, false) => "target-system-runtime",
            (true, false) => process_runtime::POLICY,
            (false, true) => "target-system-runtime+tcp-runtime-v1",
            (true, true) => "target-system-runtime+process-runtime-v1+tcp-runtime-v1",
        }
    }
    pub(crate) fn linked(&self) -> bool {
        self.process.is_some() || self.tcp.is_some()
    }
    pub(super) fn description(&self) -> &'static str {
        if self.tcp.is_some() {
            "in-object-and-static-runtime-archives"
        } else {
            "in-object-and-static-process-archive"
        }
    }
    fn shared(&self) -> bool {
        matches!((&self.process, &self.tcp), (Some(process), Some(tcp)) if process["archive"]["source_path"] == tcp["archive"]["source_path"])
    }
    pub(crate) fn archives(&self, target: Target) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.process.is_some() {
            names.push(process_runtime::filename(target));
        }
        if self.tcp.is_some() && !self.shared() {
            names.push(tcp_filename(target));
        }
        names
    }
    pub(crate) fn write(&self, record: &mut Value, prefix: &str, policy_key: &str) {
        record["schema"] = self.schema(prefix).into();
        record[policy_key] = self.policy().into();
        if let Some(p) = &self.process {
            record["process_runtime"] = p.clone();
        }
        if let Some(tcp) = &self.tcp {
            record["tcp_runtime"] = tcp.clone();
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
            ("tcp_runtime", self.tcp.as_ref(), "cerune_tcp_v1_"),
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
        if let Some(tcp) = &self.tcp {
            let name = if self.shared() {
                process_runtime::filename(target)
            } else {
                tcp_filename(target)
            };
            let bytes = &files[name];
            let source = tcp["archive"]["source_path"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("missing tcp runtime input path")?;
            if *tcp != tcp_record(target, source, name, bytes) {
                return Err("invalid tcp runtime record or archive hash".into());
            }
            archive::validate(bytes, target)?;
        }
        if self.linked() {
            let mut inputs = vec!["program.o"];
            inputs.extend(self.archives(target));
            let args = super::link::runtime_arguments(target, self);
            // Older Win64 v2 builds relied on the linker to resolve the UCRT printf functions.
            let legacy_args = target == Target::X86_64PcWindowsMsvc
                && self.tcp.is_none()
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
