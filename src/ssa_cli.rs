use cerune_lang::mir::ssa::{self, Optimized, Pass};
use cerune_lang::modules::Compilation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SsaMode {
    #[default]
    Off,
    Plain,
    Optimize(Pass),
}
impl SsaMode {
    pub fn new(ssa: bool, pass: Option<&str>) -> Result<Self, String> {
        match (ssa, pass) {
            (true, None) => Ok(Self::Plain),
            (false, None) => Ok(Self::Off),
            (false, Some(_)) => Err("--pass requires --ssa".into()),
            (true, Some(name)) => Pass::ALL
                .into_iter()
                .find(|p| p.name() == name)
                .map(Self::Optimize)
                .ok_or_else(|| {
                    format!(
                        "unknown SSA pass {name}; expected one of {}",
                        Pass::ALL.map(Pass::name).join(", ")
                    )
                }),
        }
    }
    pub fn enabled(self) -> bool {
        self != Self::Off
    }
    pub fn pass(self) -> Option<Pass> {
        match self {
            Self::Optimize(p) => Some(p),
            _ => None,
        }
    }
    pub fn passes(self) -> Vec<&'static str> {
        self.pass().map(Pass::name).into_iter().collect()
    }
    pub fn select(
        self,
        program: ssa::Program,
        source: &Compilation,
    ) -> Result<ssa::Program, String> {
        if let Some(p) = self.pass() {
            Ok(p.apply(&program)
                .map_err(|e| source.render(&e.diagnostic()))?
                .into_program())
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

pub fn files(pass: Pass) -> [&'static str; 3] {
    match pass {
        Pass::ConstFold => [
            "program.folded.ssa.txt",
            "program.folded.ssa-map.txt",
            "program.fold.json",
        ],
        Pass::Sccp => [
            "program.simplified.ssa.txt",
            "program.simplified.ssa-map.txt",
            "program.sccp.json",
        ],
        Pass::Licm => [
            "program.hoisted.ssa.txt",
            "program.hoisted.ssa-map.txt",
            "program.licm.json",
        ],
        Pass::CopyElim => [
            "program.coalesced.ssa.txt",
            "program.coalesced.ssa-map.txt",
            "program.copies.json",
        ],
    }
}

pub fn artifacts(
    optimized: &Optimized,
    source: &Compilation,
) -> Result<[(&'static str, String); 3], String> {
    let render = |e: cerune_lang::mir::Error| source.render(&e.diagnostic());
    let [text, map, record] = files(optimized.pass());
    let program = optimized.program();
    Ok([
        (
            text,
            ssa::text::emit_optimized(program, optimized.pass()).map_err(render)?,
        ),
        (map, ssa::mapping::emit(program).map_err(render)?),
        (
            record,
            serde_json::to_string_pretty(&optimized.record()).map_err(|e| e.to_string())? + "\n",
        ),
    ])
}
