//! Emit both instruction selections from one immutable LIR for external measurement.
use cerune_lang::{codegen::x86_64 as native, mir, modules};
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let [_, triple, source, directory] = args.as_slice() else {
        panic!("expected <target> <source.ceru> <new-output-directory>");
    };
    let target = native::Target::parse(triple).expect("unknown target");
    let hir = modules::load(Path::new(source)).unwrap().to_ir().unwrap();
    let mir = mir::lower(&hir).unwrap();
    let module = native::lower_mir(&mir, target).unwrap();
    let path = Path::new(directory);
    fs::create_dir(path).unwrap();
    fs::write(path.join("source.lir"), native::lir::emit(&module).unwrap()).unwrap();
    for (name, program) in [
        (
            "original",
            native::build_program_for_execution(&module, false, false).unwrap(),
        ),
        (
            "reuse",
            native::build_program_with_register_reuse(&module, false, false).unwrap(),
        ),
    ] {
        let binary = program.assemble().unwrap();
        let asm = program.render_asm().unwrap();
        fs::write(path.join(format!("{name}.s")), &asm).unwrap();
        fs::write(path.join(format!("{name}.o")), &binary.object).unwrap();
        println!("{name}: {} object bytes", binary.object.len());
        if let Some(loads) = program.reused_loads() {
            let mut log = String::new();
            for load in loads {
                let from = &program.origins()[load.store_origin];
                let to = &program.origins()[load.load_origin];
                writeln!(
                    log,
                    "{:?} offset={} store={from:?} load={to:?}",
                    load.register, load.offset
                )
                .unwrap();
            }
            println!("{} redundant loads", loads.len());
            fs::write(path.join("reused.txt"), log).unwrap();
        }
    }
}
