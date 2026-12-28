use cerune_lang::{
    codegen::x86_64::{
        Target,
        ir::Origin,
        library::{Abi, Options, emit_library, emit_library_with_pass},
    },
    diagnostic::Diagnostic,
    mir::{
        self,
        ssa::{self, Pass},
    },
    modules,
};
use sashimi_assembler::program::{EntryKind, Linkage, Section};

const LINUX: Target = Target::X86_64UnknownLinuxGnu;
const SOURCE: &str = "
    fn hidden() -> f64 { return 732.125; }
    pub fn add(x: f64, y: f64) -> f64 { return x + y; }
    pub fn bias(x: f64) -> f64 { return x + 0.375; }
";

#[test]
fn only_selected_definitions_and_constants_reach_the_object() {
    let compilation = modules::from_source(SOURCE).unwrap();
    let hir = compilation.to_ir().unwrap();
    let names = ["bias", "add"];
    for (abi, prefix) in [
        (Abi::Direct, "cerune_export_"),
        (Abi::Checked, "cerune_checked_"),
    ] {
        let library = emit_library(&compilation, &names, Options::new(LINUX, abi)).unwrap();
        assert_eq!(library.program(), &hir);
        let native = library.native_program();
        let before = native.assemble().unwrap();
        let header = library.c_header();
        let manifest = library.export_manifest();
        let record: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(record["schema"], "cerune-native-library-v1");
        assert_eq!(record["target"], LINUX.triple());
        assert_eq!(
            record["abi"],
            if abi == Abi::Direct {
                "direct"
            } else {
                "checked"
            }
        );
        assert_eq!(record["exports"].as_array().unwrap().len(), names.len());
        let symbols = &native.program().symbols;
        assert!(symbols.iter().all(|s| s.linkage != Linkage::External));
        let globals: Vec<_> = symbols
            .iter()
            .filter(|s| s.linkage == Linkage::Global)
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(globals.len(), names.len());
        assert_eq!(library.exports().len(), names.len());
        for (i, (export, name)) in library.exports().iter().zip(names).enumerate() {
            assert_eq!(export.name(), name);
            let span = export.span();
            assert_eq!(&SOURCE[span.start()..span.end()], name);
            let declaration = compilation
                .function_declarations()
                .iter()
                .find(|d| d.is_entry() && d.name() == name)
                .unwrap();
            assert_eq!(
                hir.function_definitions[export.function_id().0].name,
                declaration.resolved_name()
            );
            let row = &record["exports"][i];
            assert_eq!(row["name"], name);
            assert_eq!(row["symbol"], export.symbol());
            assert_eq!(row["function"], export.function_id().0);
            assert_eq!(
                row["parameters"],
                serde_json::json!(vec!["f64"; export.parameters().len()])
            );
            assert_eq!(row["result"], "f64");
            assert_eq!(row["origin"]["file"], span.source_id().index());
            assert_eq!(row["origin"]["start"], span.start());
            assert_eq!(row["origin"]["end"], span.end());
            assert_eq!(export.symbol(), format!("{prefix}{name}"));
            assert!(globals.contains(&export.symbol()));
            assert!(header.contains(export.symbol()));
        }
        assert!(!header.contains("hidden") && !manifest.contains("hidden"));
        let contains = |kind| native.program().entries.iter().any(|e| e.kind == kind);
        assert!(!contains(EntryKind::Section(Section::Data)));
        assert!(contains(EntryKind::Data64(0.375f64.to_bits())));
        assert!(!contains(EntryKind::Data64(732.125f64.to_bits())));
        assert_eq!(before, native.assemble().unwrap());
    }
}

#[test]
fn function_origins_survive_annotation_ssa_and_register_reuse() {
    let compilation = modules::from_source(SOURCE).unwrap();
    for ssa in [false, true] {
        let build = |observe| {
            let mut options = Options::new(LINUX, Abi::Direct);
            options.ssa = ssa;
            options.annotate_origins = observe;
            options.reuse_loads = observe;
            emit_library(&compilation, &["add"], options).unwrap()
        };
        let plain = build(false);
        let original = plain.native_program();
        assert!(original.reused_loads().is_none());
        assert!(!original.render_asm().unwrap().contains("cerune-origin:"));
        let id = plain.exports()[0].function_id().0;
        assert!(original.origins().iter().all(|o| o.function == Some(id)));
        assert!(original.origins().iter().any(|o| {
            matches!(o.source, Origin::Source { span, .. } if &SOURCE[span.start()..span.end()] == "x + y")
                && o.mir.is_some()
        }));
        let annotated = build(true);
        let native = annotated.native_program();
        assert_eq!(native.origins(), original.origins());
        assert!(native.render_asm().unwrap().contains("cerune-origin:"));
        let artifact = native.assemble().unwrap();
        let reused = native.reused_loads().unwrap();
        assert!(!reused.is_empty());
        for load in reused {
            assert!(artifact.entries.iter().any(|e| {
                e.provenance
                    .origins
                    .iter()
                    .any(|o| o.0 == load.load_origin as u64)
                    && e.range
                        .is_some_and(|r| r.section == Section::Text && r.start == r.end)
            }));
        }
    }
}

fn reject(src: &str, names: &[&str], abi: Abi) -> Diagnostic {
    let compilation = modules::from_source(src).unwrap();
    match emit_library(&compilation, names, Options::new(LINUX, abi)) {
        Ok(_) => panic!("accepted {src} with {names:?}"),
        Err(error) => error,
    }
}

#[test]
fn rejects_unsupported_target_and_invalid_export_selection() {
    let windows = Options::new(Target::X86_64PcWindowsMsvc, Abi::Direct);
    assert!(emit_library(&modules::from_source(SOURCE).unwrap(), &["add"], windows).is_err());
    reject(SOURCE, &[], Abi::Direct);
    reject(SOURCE, &["missing"], Abi::Direct);
    for names in [&["hidden"][..], &["add", "add"]] {
        let span = reject(SOURCE, names, Abi::Direct).primary_span().unwrap();
        assert_eq!(&SOURCE[span.start()..span.end()], names[0]);
    }
}

#[test]
fn rejects_initialization_effects_calls_and_unsupported_value_types() {
    let sum = "pub fn f(x: i64, y: i64) -> i64 { return x + y; }";
    assert!(reject(sum, &["f"], Abi::Direct).primary_span().is_some());
    emit_library(
        &modules::from_source(sum).unwrap(),
        &["f"],
        Options::new(LINUX, Abi::Checked),
    )
    .unwrap();
    for src in [
        "pub fn f() -> f64 { return 1.0; } print(1);",
        "pub fn f() -> f64 { return 1.0; } fn main() -> void {}",
        "pub fn f(x: f64) -> f64 { if false { print(x); } return x; }",
        "pub fn f(x: [f64; 2]) -> f64 { return x[0]; }",
        "fn g(x: f64) -> f64 { return x; } pub fn f(x: f64) -> f64 { return g(x); }",
    ] {
        for abi in [Abi::Direct, Abi::Checked] {
            assert!(reject(src, &["f"], abi).primary_span().is_some(), "{src}");
        }
    }
}

#[test]
fn optimized_exports_keep_the_interface_and_record_the_selected_pass() {
    let src = modules::from_source("pub fn f(x: i64) -> i64 { return x + (2 + 3); }").unwrap();
    let mut options = Options::new(LINUX, Abi::Checked);
    assert!(emit_library_with_pass(&src, &["f"], options, Pass::ConstFold).is_err());
    options.ssa = true;
    let before = ssa::construct(&mir::lower(&src.to_ir().unwrap()).unwrap()).unwrap();
    for reuse in [false, true] {
        options.reuse_loads = reuse;
        let plain = emit_library(&src, &["f"], options).unwrap();
        let manifest = plain.export_manifest();
        let record: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(record.as_object().unwrap().len(), 7);
        assert_eq!(record["schema"], "cerune-native-library-v1");
        assert_eq!(record["ssa"], true);
        assert_eq!(record["reuse_loads"], reuse);
        for pass in Pass::ALL {
            let result = emit_library_with_pass(&src, &["f"], options, pass).unwrap();
            let expected = pass.apply(&before).unwrap();
            assert_eq!(result.before, before);
            assert_eq!(result.after.pass(), pass);
            assert_eq!(result.after.program(), expected.program());
            assert_eq!(result.after.record(), expected.record());
            assert_eq!(result.library.export_manifest(), manifest);
            assert_eq!(result.library.c_header(), plain.c_header());
            let native = result.library.native_program();
            assert_eq!(native.reused_loads().is_some(), reuse);
            let object = native.assemble().unwrap().object;
            if let ssa::Optimized::Folded(folded) = &result.after {
                assert_eq!(folded.count(), 1);
                assert!(
                    folded
                        .facts
                        .iter()
                        .flat_map(|b| &b.definitions)
                        .any(|d| d.literal == ssa::fold::Constant::Integer(5))
                );
                assert!(object != plain.native_program().assemble().unwrap().object);
            }
        }
    }
}

#[test]
fn removing_a_dead_branch_cannot_make_a_rejected_export_eligible() {
    for (abi, body) in [(Abi::Direct, "return x + 1;"), (Abi::Checked, "print(x);")] {
        let source = format!("pub fn f(x: i64) -> i64 {{ if false {{ {body} }} return x; }}");
        let src = modules::from_source(&source).unwrap();
        let mut options = Options::new(LINUX, abi);
        options.ssa = true;
        let before = ssa::construct(&mir::lower(&src.to_ir().unwrap()).unwrap()).unwrap();
        let after = Pass::Sccp.apply(&before).unwrap();
        assert!(after.program().functions[0].blocks.len() < before.functions[0].blocks.len());
        let diagnostic = emit_library(&src, &["f"], options).unwrap_err();
        assert!(diagnostic.primary_span().is_some());
        let rejected = emit_library_with_pass(&src, &["f"], options, Pass::Sccp);
        assert_eq!(rejected.err(), Some(diagnostic));
    }
}
