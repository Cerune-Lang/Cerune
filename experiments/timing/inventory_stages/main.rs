//! Compare the inventory programs with two syntax profiles and one expected output.
mod check;
mod summary;
mod timing;

#[cfg(test)]
mod tests;

use cerune_lang::{
    format::format_with_style,
    mir::{self, ssa},
    project::{read_manifest, read_targets},
};
use std::{collections::BTreeMap, env, fs, path::Path, process::ExitCode};

const MEASURE_ROUNDS: usize = 40;
// Rotate all five programs and three measurements through both orders three times.
const VALIDATION_ROUNDS: usize = 90;
const METHODS: [&str; 5] = ["loop", "receiver", "fold", "columns", "filter"];
const EXPECTED: &[u8] = include_bytes!("../../../examples/inventory/expected/inventory.stdout");
const PROFILES: [(&str, &str); 2] = [
    (
        "braces",
        "let = 'required'\ninfer = 'required'\nblocks = 'braces'\nconditions = 'parenthesized'\nfunction_bodies = 'block'",
    ),
    (
        "indent",
        "let = 'forbidden'\ninfer = 'forbidden'\nblocks = 'indent'\nconditions = 'bare'\nfunction_bodies = 'expression'",
    ),
];

struct Inventory {
    root: tempfile::TempDir,
    limits: BTreeMap<&'static str, u64>,
}

impl Inventory {
    fn prepare() -> Self {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/inventory");
        let tests: toml::Table = read_manifest(&src.join("Cerune.test.toml"), "test").unwrap();
        let limits = METHODS.map(|method| {
            let case = &tests["tests"][method];
            assert_eq!(case["target"].as_str(), Some(method));
            let bytes = case["array_heap_limit"].as_integer().unwrap();
            (method, u64::try_from(bytes).unwrap())
        });
        let root = tempfile::tempdir().unwrap();
        let manifest = fs::read_to_string(src.join("Cerune.toml"))
            .unwrap()
            .replace("\r\n", "\n");
        for (profile, rules) in PROFILES {
            let dir = root.path().join(profile);
            fs::create_dir(&dir).unwrap();
            let path = dir.join("Cerune.toml");
            fs::write(&path, format!("{manifest}\n[syntax]\n{rules}\n")).unwrap();
            let targets = read_targets(&path).unwrap();
            let style = targets.syntax.unwrap().format_style();
            for file in METHODS
                .map(|m| targets.targets[m].entry.as_str())
                .into_iter()
                .chain(["stock.ceru"])
            {
                let source = fs::read_to_string(src.join(file))
                    .unwrap()
                    .replace("\r\n", "\n");
                let formatted = format_with_style(&source, style).unwrap();
                assert_eq!(
                    format_with_style(&formatted, style).unwrap(),
                    formatted,
                    "{profile} {file}"
                );
                fs::write(dir.join(file), formatted).unwrap();
            }
        }
        Self {
            root,
            limits: limits.into(),
        }
    }

    fn ssa(&self, profile: &str, method: &str) -> ssa::Program {
        let dir = self.root.path().join(profile);
        let path = dir.join("Cerune.toml");
        let app = read_targets(&path)
            .unwrap()
            .load_application(&path, &dir, method)
            .unwrap();
        let mut hir = app.to_ir().unwrap();
        hir.array_heap_limit = self.limits[method];
        ssa::construct(&mir::lower(&hir).unwrap()).unwrap()
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let csv = match args.as_slice() {
        [mode] if mode == "measure" => timing::measure(&Inventory::prepare(), 8, MEASURE_ROUNDS),
        [mode] if mode == "check" => check::report(&Inventory::prepare()),
        [mode] if mode == "validation" => {
            timing::validation(&Inventory::prepare(), 15, VALIDATION_ROUNDS)
        }
        [mode] if mode == "summary" => match summary::from_stdin() {
            Ok(csv) => csv,
            Err(error) => {
                eprintln!("inventory_stages summary: {error}");
                return ExitCode::FAILURE;
            }
        },
        _ => {
            eprintln!("usage: inventory_stages <measure|check|validation|summary>");
            return ExitCode::FAILURE;
        }
    };
    print!("{csv}");
    ExitCode::SUCCESS
}
