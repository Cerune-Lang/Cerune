use cerune_lang::{
    codegen::x86_64::{
        Target,
        ir::Origin,
        library::{Abi, Options, emit_library},
    },
    diagnostic::Diagnostic,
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
