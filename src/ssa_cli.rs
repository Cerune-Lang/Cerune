use cerune_lang::mir::ssa::{
    self,
    fold::{self, Folded},
};
use cerune_lang::modules::Compilation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SsaMode {
    #[default]
    Off,
    Plain,
    Fold,
}
impl SsaMode {
    pub fn new(ssa: bool, pass: Option<&str>) -> Result<Self, String> {
        match (ssa, pass) {
            (true, None) => Ok(Self::Plain),
            (false, None) => Ok(Self::Off),
            (true, Some(fold::PASS)) => Ok(Self::Fold),
            (false, Some(_)) => Err("--pass requires --ssa".into()),
            (_, Some(name)) => Err(format!("unknown SSA pass {name}; expected {}", fold::PASS)),
        }
    }
    pub fn enabled(self) -> bool {
        self != Self::Off
    }
    pub fn passes(self) -> Vec<&'static str> {
        if self == Self::Fold {
            vec![fold::PASS]
        } else {
            Vec::new()
        }
    }
    pub fn select(
        self,
        program: ssa::Program,
        source: &Compilation,
    ) -> Result<ssa::Program, String> {
        if self == Self::Fold {
            Ok(fold::fold(&program)
                .map_err(|e| source.render(&e.diagnostic()))?
                .program)
        } else {
            Ok(program)
        }
    }
}

pub fn parse_ssa_option(args: Vec<String>) -> Result<(Vec<String>, SsaMode), String> {
    let mut rest = Vec::new();
    let mut ssa = false;
    let mut pass = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--ssa" if !ssa => ssa = true,
            "--pass" if pass.is_none() => pass = Some(args.next().ok_or("missing SSA pass name")?),
            "--ssa" | "--pass" => return Err(format!("duplicate {arg}")),
            _ => {
                let takes_value = matches!(
                    arg.as_str(),
                    "-o" | "--output"
                        | "--target"
                        | "--diagnostic-format"
                        | "--file-root"
                        | "--db-config"
                        | "--tcp-config"
                        | "--ffi-config"
                        | "--process-config"
                );
                rest.push(arg);
                if takes_value && let Some(v) = args.next() {
                    rest.push(v);
                }
            }
        }
    }
    Ok((rest, SsaMode::new(ssa, pass.as_deref())?))
}

pub const FOLD_FILES: [&str; 3] = [
    "program.folded.ssa.txt",
    "program.folded.ssa-map.txt",
    "program.fold.json",
];

pub fn artifacts(
    folded: &Folded,
    source: &Compilation,
) -> Result<[(&'static str, String); 3], String> {
    let render = |e: cerune_lang::mir::Error| source.render(&e.diagnostic());
    Ok([
        (
            FOLD_FILES[0],
            ssa::text::emit_folded(&folded.program).map_err(render)?,
        ),
        (
            FOLD_FILES[1],
            ssa::mapping::emit(&folded.program).map_err(render)?,
        ),
        (
            FOLD_FILES[2],
            serde_json::to_string_pretty(&folded.record()).map_err(|e| e.to_string())? + "\n",
        ),
    ])
}
