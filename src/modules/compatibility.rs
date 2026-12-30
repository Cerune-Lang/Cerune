//! Check published standard module signatures against the current compiler.
use super::{STANDARD_SOURCES, from_source};
use crate::lexer::{TokenKind, lex};
use std::collections::{HashMap, HashSet};

fn tokens(source: &str) -> Vec<TokenKind> {
    let mut kinds: Vec<_> = lex(source).unwrap().into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(TokenKind::Eof));
    kinds
}

fn contains_declaration(module: &[TokenKind], declaration: &str) -> bool {
    let mut signature = tokens(declaration);
    if declaration.starts_with("pub fn ") {
        // Require the exact return type, then allow any implementation.
        signature.push(TokenKind::LeftBrace);
    }
    !signature.is_empty() && module.windows(signature.len()).any(|w| w == signature)
}

#[test]
fn standard_declarations_from_v011_and_v012_remain_available() {
    // v0.12.0 retained every v0.11.0 declaration. Store only the additions,
    // including the UTF-8 slice validator assembled in STANDARD_SOURCES.
    let mut modules = HashMap::new();
    let mut declarations = HashSet::new();
    let mut aliases = HashSet::new();
    for (version, baseline, expected) in [
        (
            "v0.11.0 (c990908c)",
            include_str!("../../tests/fixtures/standard-v0.11.0.txt"),
            (26, 207, 10),
        ),
        (
            "v0.12.0 (1cd4dd3a)",
            include_str!("../../tests/fixtures/standard-v0.12.0-additions.txt"),
            (33, 240, 15),
        ),
    ] {
        let mut name = "";
        for line in baseline.lines().filter(|s| !s.is_empty()) {
            if let Some(id) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                name = id;
                modules.entry(id).or_insert_with(|| {
                    let (_, source) = STANDARD_SOURCES
                        .iter()
                        .find(|(n, _)| *n == id)
                        .unwrap_or_else(|| panic!("missing standard module {id}"));
                    // Resolve names and check types even if no function is called.
                    from_source(&format!("import \"{id}\" as api;"))
                        .unwrap_or_else(|e| panic!("{id}: {}", e.render()))
                        .to_ir()
                        .unwrap_or_else(|e| panic!("{id}: {e:?}"));
                    tokens(source)
                });
                continue;
            }
            assert!(
                contains_declaration(&modules[name], line),
                "review {name} against {version}: {line}"
            );
            let seen = if line.starts_with("pub ") {
                &mut declarations
            } else {
                assert!(line.starts_with("import "));
                &mut aliases
            };
            assert!(seen.insert((name, line)), "duplicate in {name}: {line}");
        }
        assert_eq!((modules.len(), declarations.len(), aliases.len()), expected);
    }
}

#[test]
fn changes_to_bodies_and_spacing_pass_but_signature_changes_need_review() {
    let module =
        tokens("pub fn f(borrow x:[u8])->u64 {return 7u64;} // pub const HIDDEN: i64 = 1;");
    assert!(contains_declaration(
        &module,
        "pub fn f(borrow x: [u8]) -> u64"
    ));
    for old in [
        "pub fn f(x: [u8]) -> u64",
        "pub fn f(borrow x: [u8]) -> u8",
        "pub const HIDDEN: i64 = 1;",
    ] {
        assert!(!contains_declaration(&module, old));
    }
}

#[test]
fn generic_bounds_and_fixed_result_lengths_are_part_of_the_signature() {
    let module = tokens(
        "pub fn f<T: Integer>(
            borrow x: [T], index: i64
        ) -> [u8; 2] { return [0u8, 1u8]; }",
    );
    assert!(contains_declaration(
        &module,
        "pub fn f<T: Integer>(borrow x: [T], index: i64) -> [u8; 2]"
    ));
    for old in [
        "pub fn f<T: Number>(borrow x: [T], index: i64) -> [u8; 2]",
        "pub fn f<T: Integer>(borrow x: [T], index: i64) -> [u8; 4]",
    ] {
        assert!(!contains_declaration(&module, old));
    }
}

// Importing a module preserves its functions, even when the entry point does
// not call them. Exercise that rule without contacting any external service.
#[test]
fn bundled_imports_run_without_grants_and_report_required_executors() {
    use crate::codegen::{c, llvm, qbe, wat, x86_64};
    use crate::{bytecode, ir_executor, mir, mir_executor, ssa_executor, vm};

    for &(id, _) in STANDARD_SOURCES {
        let source = format!("import \"{id}\" as api;\nprint(true);");
        let ir = crate::compile_to_ir(&source).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        let mir = mir::lower(&ir).unwrap();
        let ssa = mir::ssa::construct(&mir).unwrap();
        let bytecode = bytecode::lower(&ir).unwrap();
        for output in [
            ir_executor::run(&ir).unwrap(),
            mir_executor::run(&mir).unwrap(),
            ssa_executor::run(&ssa).unwrap(),
            vm::run(&bytecode).unwrap(),
        ] {
            assert_eq!(output, "true\n", "{id}");
        }

        let reason = match id {
            "std:ffi" => Some("registered C functions"),
            "std:process::session" | "std:process::task" | "std:net::tcp::task" => {
                Some("asynchronous tasks")
            }
            _ => None,
        };
        let check =
            |route: &str, result: Result<(), crate::diagnostic::Diagnostic>| match (reason, result)
            {
                (None, Ok(())) => (),
                (Some(why), Err(e)) if e.message().contains(why) => (),
                (why, result) => panic!("{id} via {route}: expected {why:?}, got {result:?}"),
            };
        check("WAT", wat::emit_wat(&ir).map(drop));
        for target in [
            x86_64::Target::X86_64UnknownLinuxGnu,
            x86_64::Target::X86_64PcWindowsMsvc,
        ] {
            let llvm_target = llvm::Target::parse(target.triple()).unwrap();
            check("C", c::emit_c_with_target(&ir, target, None).map(drop));
            check(
                "LLVM",
                llvm::emit_llvm_with_target(&ir, Some(llvm_target)).map(drop),
            );
            if qbe::ENABLED {
                let qbe_target = qbe::Target::parse(target.triple()).unwrap();
                check(
                    "QBE",
                    qbe::emit_qbe_with_target(&ir, Some(qbe_target)).map(drop),
                );
            }
            check("Native", x86_64::emit_object(&ir, target, false).map(drop));
        }
    }
}
