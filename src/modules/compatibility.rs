//! Source compatibility with the standard modules shipped in v0.11.0.
use super::{STANDARD_SOURCES, from_source};
use crate::lexer::{TokenKind, lex};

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
fn standard_declarations_from_v011_remain_available() {
    // c990908c. Keep this fixture independent of the checkout and of Git.
    let baseline = include_str!("../../tests/fixtures/standard-v0.11.0.txt");
    let mut name = "";
    let mut current = Vec::new();
    let mut modules = 0;
    let mut declarations = 0;
    let mut aliases = 0;
    for line in baseline.lines().filter(|s| !s.is_empty()) {
        if let Some(id) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            name = id;
            let (_, source) = STANDARD_SOURCES
                .iter()
                .find(|(n, _)| *n == id)
                .unwrap_or_else(|| panic!("missing standard module {id}"));
            current = tokens(source);
            // Check name resolution and type checking even if no function is called.
            from_source(&format!("import \"{id}\" as api;"))
                .unwrap_or_else(|e| panic!("{id}: {}", e.render()))
                .to_ir()
                .unwrap_or_else(|e| panic!("{id}: {e:?}"));
            modules += 1;
        } else {
            assert!(
                contains_declaration(&current, line),
                "review {name} against v0.11.0: {line}"
            );
            if line.starts_with("pub ") {
                declarations += 1;
            } else {
                assert!(line.starts_with("import "));
                aliases += 1;
            }
        }
    }
    assert_eq!((modules, declarations, aliases), (26, 207, 10));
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
