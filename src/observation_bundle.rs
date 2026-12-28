//! 同一のコンパイル結果を保存します。実行や外部ツール起動は担当しません。
pub(super) mod emissions;
use cerune_lang::{codegen::x86_64, ir, mir, modules::Compilation};
use emissions::Output;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};

pub(super) struct Options {
    pub mode: super::SsaMode,
    pub emissions: std::collections::BTreeSet<emissions::Output>,
    pub lir: bool,
    pub object: bool,
    pub reuse: bool,
    pub call_depth_limit: std::num::NonZeroU32,
}

pub(super) fn save(
    source: &Compilation,
    hir: &ir::Program,
    target: x86_64::Target,
    output: &Path,
    options: Options,
) -> Result<(), String> {
    let Options {
        mode,
        emissions,
        lir,
        object,
        reuse,
        call_depth_limit,
    } = options;
    x86_64::check_executor_calls(hir).map_err(|d| source.render(&d))?;
    let use_lir = lir || reuse || object;
    let mut selected = None;
    let mut plain_assembly = None;
    let mut object_bytes = None;
    let plain_asm = emissions.contains(&Output::Asm);
    let plain_obj = emissions.contains(&Output::Obj);
    let annotated_obj = emissions.contains(&Output::ObjOrigins);
    // Only the final LIR produces an object. Keep the program that rendered
    // its assembly, including the separate register-reuse listing if selected.
    let mut render = |module: &x86_64::ir::Module, final_stage: bool| -> Result<String, String> {
        // Both plain outputs share one selection. Release it before building
        // the annotated instructions used by the observation bundle.
        if final_stage && (plain_asm || plain_obj) {
            let plain = crate::native_registers::select(module, false, false, reuse)
                .map_err(|e| source.render(&e))?;
            if plain_asm {
                plain_assembly = Some(plain.render_asm().map_err(|e| source.render(&e))?);
            }
            if plain_obj {
                object_bytes = Some(plain.assemble().map_err(|e| source.render(&e))?.object);
            }
        }
        let program =
            x86_64::build_program_from_lir(module, true).map_err(|e| source.render(&e))?;
        let assembly = program.render_asm().map_err(|e| source.render(&e))?;
        if final_stage {
            let program = if reuse {
                // The original assembly is complete. Free its typed instructions
                // before selecting a second set for the same LIR.
                drop(program);
                x86_64::build_program_with_register_reuse(module, true, false)
                    .map_err(|e| source.render(&e))?
            } else {
                program
            };
            if annotated_obj {
                object_bytes = Some(program.assemble().map_err(|e| source.render(&e))?.object);
            }
            if reuse || object {
                selected = Some(program);
            }
        }
        Ok(assembly)
    };
    let mir = mir::lower(hir).map_err(|e| source.render(&e.diagnostic()))?;
    let lir = x86_64::lower_mir_with_call_limit(&mir, target, call_depth_limit)
        .map_err(|e| source.render(&e))?;
    let use_ssa = mode.enabled();
    let assembly = render(&lir, !use_ssa)?;
    let ssa = use_ssa
        .then(|| mir::ssa::construct(&mir))
        .transpose()
        .map_err(|e| source.render(&e.diagnostic()))?;
    let mut files = vec![
        ("sources.json", source.source_manifest()),
        ("program.ceir", ir::text::emit(hir)),
        ("program.mir.txt", mir::text::emit(&mir)),
        ("program.origins.s", assembly),
    ];
    if use_lir {
        files.push((
            "program.lir.txt",
            x86_64::lir::emit(&lir).map_err(|e| source.render(&e))?,
        ));
    }
    if let Some(ssa) = &ssa {
        files.push((
            "program.ssa.txt",
            mir::ssa::text::emit(ssa).map_err(|e| source.render(&e.diagnostic()))?,
        ));
        files.push((
            "program.ssa-map.txt",
            mir::ssa::mapping::emit(ssa).map_err(|e| source.render(&e.diagnostic()))?,
        ));
        let lowered = mir::ssa::lower(ssa).map_err(|e| source.render(&e.diagnostic()))?;
        let lir = x86_64::lower_mir_with_call_limit(&lowered.program, target, call_depth_limit)
            .map_err(|e| source.render(&e))?;
        let assembly = render(&lir, mode.pass().is_none())?;
        if use_lir {
            files.push((
                "program.ssa.lir.txt",
                x86_64::lir::emit(&lir).map_err(|e| source.render(&e))?,
            ));
        }
        files.push((
            "program.ssa-lowered.mir.txt",
            mir::text::emit(&lowered.program),
        ));
        files.push(("program.ssa-lowered-map.txt", lowered.mapping));
        files.push(("program.ssa.origins.s", assembly));
    }
    // 指定なしのv1は変更せず、SSA→MIRとNativeを含む索引はv3とします。
    let (schema, transformations, artifacts) = if use_ssa {
        (
            "cerune-observation-v3",
            concat!(
                "  \"transformations\": [\n",
                "    {\"order\": 0, \"kind\": \"representation\", \"pass\": \"scalar-ssa-v1\", \"options\": {}, \"input\": \"mir\", \"output\": \"ssa\", \"mapping\": \"ssa_mapping\"},\n",
                "    {\"order\": 1, \"kind\": \"representation\", \"pass\": \"ssa-lower-v1\", \"options\": {}, \"input\": \"ssa\", \"output\": \"ssa_lowered_mir\", \"mapping\": \"ssa_lowering_mapping\"}\n",
                "  ],\n",
                "  \"artifact_inputs\": {\"hir\": \"sources\", \"mir\": \"hir\", \"ssa\": \"mir\", \"assembly\": \"mir\", \"ssa_lowered_mir\": \"ssa\", \"ssa_assembly\": \"ssa_lowered_mir\"},\n"
            ),
            "    \"ssa\": \"program.ssa.txt\",\n    \"ssa_mapping\": \"program.ssa-map.txt\",\n    \"ssa_lowered_mir\": \"program.ssa-lowered.mir.txt\",\n    \"ssa_lowering_mapping\": \"program.ssa-lowered-map.txt\",\n    \"ssa_assembly\": \"program.ssa.origins.s\",\n",
        )
    } else {
        ("cerune-observation-v1", "", "")
    };
    // v1/v3は維持し、LIRを明示した場合だけv4へ拡張します。
    let mut transformations = transformations.to_string();
    let mut artifacts = artifacts.to_string();
    let schema = if use_lir {
        if use_ssa {
            transformations = transformations.replace("\n  ],", concat!(
                ",\n    {\"order\": 2, \"kind\": \"representation\", \"pass\": \"mir-lir-v1\", \"options\": {}, \"input\": \"mir\", \"output\": \"lir\"},",
                "\n    {\"order\": 3, \"kind\": \"representation\", \"pass\": \"mir-lir-v1\", \"options\": {}, \"input\": \"ssa_lowered_mir\", \"output\": \"ssa_lir\"}\n  ],"
            ));
            transformations = transformations
                .replace(r#""assembly": "mir""#, r#""lir": "mir", "assembly": "lir""#)
                .replace(
                    r#""ssa_assembly": "ssa_lowered_mir""#,
                    r#""ssa_lir": "ssa_lowered_mir", "ssa_assembly": "ssa_lir""#,
                );
            artifacts.push_str("    \"ssa_lir\": \"program.ssa.lir.txt\",\n");
        } else {
            transformations = concat!(
                "  \"transformations\": [{\"order\": 0, \"kind\": \"representation\", \"pass\": \"mir-lir-v1\", \"options\": {}, \"input\": \"mir\", \"output\": \"lir\"}],\n",
                "  \"artifact_inputs\": {\"hir\": \"sources\", \"mir\": \"hir\", \"lir\": \"mir\", \"assembly\": \"lir\"},\n"
            ).into();
        }
        artifacts.push_str("    \"lir\": \"program.lir.txt\",\n");
        "cerune-observation-v4"
    } else {
        schema
    };
    let manifest = format!(
        concat!(
            "{{\n",
            "  \"schema\": \"{}\",\n",
            "  \"cerune_version\": \"{}\",\n",
            "  \"target\": \"{}\",\n",
            "  \"string_heap_limit\": {},\n",
            "  \"array_heap_limit\": {},\n",
            "  \"call_depth_limit\": {},\n",
            "  \"optimization_passes\": [],\n",
            "{}  \"executed\": false,\n",
            "  \"artifacts\": {{\n",
            "    \"sources\": \"sources.json\",\n",
            "    \"hir\": \"program.ceir\",\n",
            "    \"mir\": \"program.mir.txt\",\n",
            "{}    \"assembly\": \"program.origins.s\"\n",
            "  }}\n",
            "}}\n"
        ),
        schema,
        env!("CARGO_PKG_VERSION"),
        target.triple(),
        hir.string_heap_limit,
        hir.array_heap_limit,
        call_depth_limit,
        transformations,
        artifacts,
    );
    let (mut manifest, mut assembly_key) = if let Some(pass) = mode.pass() {
        let input = ssa.as_ref().expect("optimization requires SSA");
        let optimized = pass
            .apply(input)
            .map_err(|e| source.render(&e.diagnostic()))?;
        files.extend(super::ssa_cli::artifacts(&optimized, source)?);
        let lower =
            mir::ssa::lower(optimized.program()).map_err(|e| source.render(&e.diagnostic()))?;
        let lir = x86_64::lower_mir_with_call_limit(&lower.program, target, call_depth_limit)
            .map_err(|e| source.render(&e))?;
        let [mir_file, map_file, asm_file, lir_file] = match pass {
            mir::ssa::Pass::ConstFold => [
                "program.folded.mir.txt",
                "program.folded-map.txt",
                "program.folded.origins.s",
                "program.folded.lir.txt",
            ],
            mir::ssa::Pass::Sccp => [
                "program.simplified.mir.txt",
                "program.simplified-map.txt",
                "program.simplified.origins.s",
                "program.simplified.lir.txt",
            ],
            mir::ssa::Pass::Licm => [
                "program.hoisted.mir.txt",
                "program.hoisted-map.txt",
                "program.hoisted.origins.s",
                "program.hoisted.lir.txt",
            ],
            mir::ssa::Pass::CopyElim => [
                "program.coalesced.mir.txt",
                "program.coalesced-map.txt",
                "program.coalesced.origins.s",
                "program.coalesced.lir.txt",
            ],
        };
        files.push((mir_file, mir::text::emit_optimized(&lower.program, pass)));
        files.push((map_file, lower.mapping));
        files.push((asm_file, render(&lir, true)?));
        if use_lir {
            files.push((
                lir_file,
                x86_64::lir::emit(&lir).map_err(|e| source.render(&e))?,
            ));
        }
        with_optimization(
            &manifest,
            pass,
            [mir_file, map_file, asm_file],
            use_lir.then_some(lir_file),
        )?
    } else {
        let key = if use_ssa { "ssa_assembly" } else { "assembly" };
        (manifest, key.to_owned())
    };
    if reuse {
        let program = selected.as_ref().ok_or("missing register selection")?;
        manifest = crate::native_registers::observe(&manifest, program, &mut files)?;
        assembly_key = "reused_assembly".into();
    }
    let compiled = if object {
        let program = selected
            .as_ref()
            .ok_or("missing object instruction selection")?;
        let artifact = program.assemble().map_err(|e| source.render(&e))?;
        manifest = with_object(&manifest, &assembly_key)?;
        Some((program, artifact))
    } else {
        None
    };
    write_bundle(output, &files, compiled, |create| {
        if !emissions.is_empty() {
            let extra = emissions::Selection {
                hir,
                target,
                call_depth_limit,
                source,
                plain_assembly,
                object_bytes,
            };
            manifest = extra.save(&emissions, &manifest, &assembly_key, create)?;
        }
        create("manifest.json")
            .and_then(|mut f| f.write_all(manifest.as_bytes()))
            .map_err(|e| format!("failed to write manifest.json: {e}"))
    })
}

fn with_object(base: &str, assembly: &str) -> Result<String, String> {
    use serde_json::json;
    let mut manifest: serde_json::Value = serde_json::from_str(base).map_err(|e| e.to_string())?;
    let lir = manifest["artifact_inputs"][assembly]
        .as_str()
        .ok_or("missing assembly input")?
        .to_owned();
    manifest["schema"] = json!("cerune-observation-v10");
    manifest["object_assembly"] = json!(assembly);
    for (key, name, input) in [
        ("machine", "program.machine.txt", lir.as_str()),
        ("origins", "program.origins.json", "machine"),
        ("object_map", "program.object-map.txt", "machine"),
        ("object", "program.o", "machine"),
    ] {
        manifest["artifacts"][key] = json!(name);
        manifest["artifact_inputs"][key] = json!(input);
    }
    serde_json::to_string_pretty(&manifest)
        .map(|s| s + "\n")
        .map_err(|e| e.to_string())
}

fn with_optimization(
    base: &str,
    pass: mir::ssa::Pass,
    [mir_file, map_file, asm_file]: [&str; 3],
    lir_file: Option<&str>,
) -> Result<(String, String), String> {
    use serde_json::json;
    let mut m: serde_json::Value = serde_json::from_str(base).map_err(|e| e.to_string())?;
    let (schema, prefix, record_key) = match pass {
        mir::ssa::Pass::ConstFold => ("cerune-observation-v5", "folded", "fold_record"),
        mir::ssa::Pass::Sccp => ("cerune-observation-v7", "simplified", "sccp_record"),
        mir::ssa::Pass::Licm => ("cerune-observation-v8", "hoisted", "licm_record"),
        mir::ssa::Pass::CopyElim => ("cerune-observation-v6", "coalesced", "copy_record"),
    };
    m["schema"] = json!(schema);
    m["optimization_passes"] = json!([pass.name()]);
    let [program, mapping, record] = super::ssa_cli::files(pass);
    let ssa = format!("{prefix}_ssa");
    let mir = format!("{prefix}_mir");
    let lir = format!("{prefix}_lir");
    let ssa_map = format!("{prefix}_mapping");
    let lower_map = format!("{prefix}_lowering_mapping");
    let mut add = |key: &str, file: &str, input: &str| {
        m["artifacts"][key] = json!(file);
        m["artifact_inputs"][key] = json!(input);
    };
    add(&ssa, program, "ssa");
    add(&ssa_map, mapping, &ssa);
    add(record_key, record, "ssa");
    add(&mir, mir_file, &ssa);
    add(&lower_map, map_file, &ssa);
    if let Some(file) = lir_file {
        add(&lir, file, &mir);
    }
    let assembly_key = format!("{prefix}_assembly");
    add(
        &assembly_key,
        asm_file,
        if lir_file.is_some() { &lir } else { &mir },
    );
    let steps = m["transformations"]
        .as_array_mut()
        .ok_or("missing transformations")?;
    steps.push(
        json!({"order":steps.len(),"kind":"optimization","pass":pass.name(),
        "options":{},"input":"ssa","output":ssa,"mapping":ssa_map,"record":record_key}),
    );
    steps.push(
        json!({"order":steps.len(),"kind":"representation","pass":"ssa-lower-v1",
        "options":{},"input":ssa,"output":mir,"mapping":lower_map}),
    );
    if lir_file.is_some() {
        steps.push(
            json!({"order":steps.len(),"kind":"representation","pass":"mir-lir-v1",
            "options":{},"input":mir,"output":lir}),
        );
    }
    serde_json::to_string_pretty(&m)
        .map(|s| (s + "\n", assembly_key))
        .map_err(|e| e.to_string())
}

pub(crate) fn write_new_directory(output: &Path, files: &[(&str, String)]) -> Result<(), String> {
    write_bundle(output, files, None, |_| Ok(()))
}

fn write_bundle(
    output: &Path,
    files: &[(&str, String)],
    compiled: Option<(&x86_64::NativeProgram, sashimi_assembler::program::Artifact)>,
    finish: impl FnOnce(&mut emissions::Create<'_>) -> Result<(), String>,
) -> Result<(), String> {
    fs::create_dir(output).map_err(|e| {
        format!(
            "failed to create new observation directory {}: {e}",
            output.display()
        )
    })?;
    let mut created = Vec::new();
    let mut path = output.to_path_buf();
    let mut create = |name: &str| -> std::io::Result<File> {
        path = output.join(name);
        let file = File::create_new(&path)?;
        created.push(path.clone());
        Ok(file)
    };
    let result = (|| -> std::io::Result<()> {
        if let Some((program, artifact)) = compiled {
            crate::native_build::write_listings(program, &artifact, &mut create)?;
            create("program.o")?.write_all(&artifact.object)?;
        }
        for (name, content) in files {
            create(name)?.write_all(content.as_bytes())?;
        }
        Ok(())
    })();
    let result = match result {
        Ok(()) => finish(&mut create),
        Err(e) => Err(format!("failed to write {}: {e}", path.display())),
    };
    if let Err(error) = result {
        // Remove only files that this operation created.
        let mut cleanup_failed = false;
        for path in created.iter().rev() {
            cleanup_failed |= fs::remove_file(path).is_err();
        }
        cleanup_failed |= fs::remove_dir(output).is_err();
        let suffix = if cleanup_failed {
            "; incomplete observation directory remains"
        } else {
            ""
        };
        return Err(format!("{error}{suffix}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_write_removes_only_its_new_directory() {
        let root = std::env::temp_dir().join(format!(
            "cerune-bundle-write-failure-{}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let marker = root.join("keep.txt");
        fs::write(&marker, b"keep").unwrap();
        let output = root.join("bundle");
        let error = write_new_directory(
            &output,
            &[
                ("first.txt", "written".into()),
                ("missing/next.txt", "fail".into()),
            ],
        )
        .unwrap_err();
        assert!(error.contains("failed to write"));
        assert!(!output.exists());

        // Force a collision after the native listings and binary are on disk.
        let hir = cerune_lang::compile_to_ir("print(7);").unwrap();
        let mir = mir::lower(&hir).unwrap();
        let lir = x86_64::lower_mir(&mir, x86_64::Target::X86_64UnknownLinuxGnu).unwrap();
        let program = x86_64::build_program_from_lir(&lir, true).unwrap();
        let artifact = program.assemble().unwrap();
        let error = write_bundle(
            &output,
            &[("program.o", "collision".into())],
            Some((&program, artifact)),
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(error.contains("program.o"));
        assert!(!output.exists());
        // An extra backend can fail after earlier outputs were saved.
        let error = write_bundle(&output, &[("program.s", "ok".into())], None, |create| {
            create("program.cebc").unwrap();
            Err("--emit wat: test diagnostic".into())
        })
        .unwrap_err();
        assert_eq!(error, "--emit wat: test diagnostic");
        assert!(!output.exists());
        assert_eq!(fs::read(&marker).unwrap(), b"keep");
        fs::remove_file(marker).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
