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
        "system_link_args": c_runtime_libraries(target), "executed_for_validation": false
    })
}
pub(super) fn c_runtime_libraries(target: Target) -> Vec<&'static str> {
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
pub(super) fn tcp_libraries(target: Target) -> Vec<&'static str> {
    let mut args = c_runtime_libraries(target);
    if target == Target::X86_64PcWindowsMsvc {
        // The TLS provider exports C symbols. Only the executable belongs in the build.
        args.push("-Wl,/noimplib,/noexp");
    }
    args
}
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
        "system_link_args": tcp_libraries(target), "executed_for_validation": false
    })
}

// Reconstruct the required configuration from the object imports at build
// and package validation time. Older builds have only the plain entry point.
pub(super) fn select_tcp_config(tcp: &mut Value, runtime: &Value) {
    let Some(symbols) = runtime["external_symbols"].as_array() else {
        return;
    };
    for name in symbols.iter().filter_map(Value::as_str) {
        match name {
            "cerune_tcp_v1_create_tls" | "cerune_tcp_v1_create_tls_lease" => {
                tcp["configuration"]["schema"] = json!("cerune-tcp-config-v3");
            }
            "cerune_tcp_v1_create_lease" => (),
            _ => continue,
        }
        tcp["required_abi"]["constructor"] = json!(name);
        return;
    }
}

type ArchiveInputs = Vec<(&'static str, Vec<u8>)>;

pub(crate) const CLOCK: &str = "clock-runtime.c";

pub(super) fn clock_record(bytes: &[u8]) -> Value {
    json!({
        "schema":"cerune-native-clock-v1", "path":CLOCK, "bytes":bytes.len(), "sha256":archive::hash(bytes),
        "linkage":"compile-c11", "default":"monotonic", "unit":"ns",
        "replay":{"marker":"--cerune-runtime-v1", "option":"--clock-samples-ns", "delimiter":"--"}
    })
}

#[derive(Clone)]
pub(crate) struct Runtimes {
    pub clock: Option<Value>,
    pub process: Option<Value>,
    pub database: Option<Value>,
    pub tcp: Option<Value>,
}
impl Runtimes {
    pub(super) fn snapshot(
        process: Option<Snapshot>,
        db_path: Option<&Path>,
        tcp_path: Option<&Path>,
        target: Target,
    ) -> Result<(Self, ArchiveInputs), String> {
        let mut records = Self {
            process: process.as_ref().map(|p| p.record.clone()),
            clock: None,
            database: None,
            tcp: None,
        };
        let mut archives = Vec::new();
        if let Some(p) = process {
            archives.push((p.name, p.bytes));
        }
        for (path, default_name, is_database) in [
            (db_path, db_filename(target), true),
            (tcp_path, tcp_filename(target), false),
        ] {
            let Some(path) = path else { continue };
            let (source, bytes) = archive::read(path, target)?;
            let name = records.archive_name(target, &source, default_name);
            if let Some((_, saved)) = archives.iter().find(|(n, _)| *n == name)
                && *saved != bytes
            {
                return Err("runtime archive changed between selections".into());
            }
            let record = if is_database {
                database_record(target, &source, name, &bytes)
            } else {
                tcp_record(target, &source, name, &bytes)
            };
            if is_database {
                records.database = Some(record);
            } else {
                records.tcp = Some(record);
            }
            if !archives.iter().any(|(saved, _)| *saved == name) {
                archives.push((name, bytes));
            }
        }
        Ok((records, archives))
    }
    pub(crate) fn read(manifest: &Value) -> Result<Self, String> {
        let result = Self {
            clock: manifest.get("clock_runtime").cloned(),
            process: manifest.get("process_runtime").cloned(),
            database: manifest.get("db_runtime").cloned(),
            tcp: manifest.get("tcp_runtime").cloned(),
        };
        if manifest["schema"] != result.schema("cerune-native-build") {
            return Err("unsupported build schema or inconsistent runtime records".into());
        }
        Ok(result)
    }
    pub(crate) fn schema(&self, prefix: &str) -> String {
        let version = if self.clock.is_some() {
            6
        } else if self.tcp.is_some() && self.database.is_some() {
            5
        } else if self.tcp.is_some() {
            4
        } else if self.database.is_some() {
            3
        } else if self.process.is_some() {
            2
        } else {
            1
        };
        format!("{prefix}-v{version}")
    }
    pub(crate) fn policy(&self) -> String {
        let mut policy = String::from(if self.process.is_some() {
            process_runtime::POLICY
        } else {
            "target-system-runtime"
        });
        if self.database.is_some() {
            policy.push_str("+db-runtime-v1");
        }
        if self.tcp.is_some() {
            policy.push_str("+tcp-runtime-v1");
        }
        if self.clock.is_some() {
            policy.push_str("+clock-runtime-v1");
        }
        policy
    }
    pub(super) fn legacy_tcp_link(&self, target: Target) -> bool {
        target == Target::X86_64PcWindowsMsvc
            && self.tcp.as_ref().is_some_and(|t| {
                t["system_link_args"] == json!(super::link::runtime_libraries(target))
            })
    }
    pub(crate) fn linked(&self) -> bool {
        self.clock.is_some() || self.has_archives()
    }
    pub(crate) fn has_archives(&self) -> bool {
        self.process.is_some() || self.database.is_some() || self.tcp.is_some()
    }
    pub(super) fn description(&self) -> &'static str {
        if self.clock.is_some() {
            if self.has_archives() {
                "in-object-and-clock-source-and-static-runtime-archives"
            } else {
                "in-object-and-clock-source"
            }
        } else if self.database.is_some() || self.tcp.is_some() {
            "in-object-and-static-runtime-archives"
        } else {
            "in-object-and-static-process-archive"
        }
    }
    fn archive_name(
        &self,
        target: Target,
        source: &str,
        default_name: &'static str,
    ) -> &'static str {
        if self
            .process
            .as_ref()
            .is_some_and(|p| p["archive"]["source_path"].as_str() == Some(source))
        {
            process_runtime::filename(target)
        } else if self
            .database
            .as_ref()
            .is_some_and(|d| d["archive"]["source_path"].as_str() == Some(source))
        {
            db_filename(target)
        } else {
            default_name
        }
    }
    pub(crate) fn archives(&self, target: Target) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.process.is_some() {
            names.push(process_runtime::filename(target));
        }
        for (record, default_name) in [
            (&self.database, db_filename(target)),
            (&self.tcp, tcp_filename(target)),
        ] {
            if let Some(r) = record {
                let source = r["archive"]["source_path"].as_str().unwrap_or("");
                let name = self.archive_name(target, source, default_name);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }
    pub(crate) fn write(&self, record: &mut Value, prefix: &str, policy_key: &str) {
        record["schema"] = self.schema(prefix).into();
        record[policy_key] = self.policy().into();
        if let Some(clock) = &self.clock {
            record["clock_runtime"] = clock.clone();
        }
        if let Some(p) = &self.process {
            record["process_runtime"] = p.clone();
        }
        if let Some(d) = &self.database {
            record["db_runtime"] = d.clone();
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
            ("db_runtime", self.database.as_ref(), "cerune_db_v1_"),
            ("tcp_runtime", self.tcp.as_ref(), "cerune_tcp_v1_"),
            ("clock_runtime", self.clock.as_ref(), "cerune_clock_v1_"),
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
        if let Some(clock) = &self.clock {
            let source = files.get(CLOCK).ok_or("missing clock source")?;
            if *clock != clock_record(source) {
                return Err("invalid clock runtime source or SHA-256".into());
            }
        }
        if let Some(p) = &self.process {
            process_runtime::validate(p, target, &files[process_runtime::filename(target)])?;
        }
        for (record, default_name, is_database) in [
            (&self.database, db_filename(target), true),
            (&self.tcp, tcp_filename(target), false),
        ] {
            let Some(record) = record else { continue };
            let source = record["archive"]["source_path"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("missing runtime input path")?;
            let name = self.archive_name(target, source, default_name);
            let bytes = files.get(name).ok_or("missing runtime archive")?;
            let expected = if is_database {
                database_record(target, source, name, bytes)
            } else {
                let mut tcp = tcp_record(target, source, name, bytes);
                select_tcp_config(&mut tcp, &runtime);
                if self.legacy_tcp_link(target) {
                    tcp["system_link_args"] = json!(super::link::runtime_libraries(target));
                }
                tcp
            };
            if *record != expected {
                return Err(format!(
                    "invalid {} runtime record or archive hash",
                    if is_database { "database" } else { "tcp" }
                ));
            }
            archive::validate(bytes, target)?;
        }
        if self.linked() {
            let mut inputs = vec!["program.o"];
            if self.clock.is_some() {
                inputs.push(CLOCK);
            }
            inputs.extend(self.archives(target));
            let args = super::link::runtime_arguments(target, self);
            // Older Win64 v2 builds relied on the linker to resolve the UCRT printf functions.
            let legacy_args = target == Target::X86_64PcWindowsMsvc
                && self.clock.is_none()
                && self.database.is_none()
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
