use super::check_output;
use cerune_lang::{ir_executor, modules};

#[path = "../support/route_stop.rs"]
mod route_stop;
pub(super) use route_stop::check_stop;

pub(super) fn check_saved(module: &modules::Compilation, expected: &str, depth: u32) {
    use cerune_lang::{ir::image, vm};

    let program = module.to_ir().unwrap();
    check_output(&program, expected);
    let depth = std::num::NonZeroU32::new(depth).unwrap();
    // Plain compilation uses source 0. Imports assign 1 to the entry.
    let plain;
    let sources = if module.modular {
        &module.sources
    } else {
        let input = module.sources.files().next().unwrap();
        plain = cerune_lang::source::SourceMap::with_anonymous(input.name(), input.text());
        &plain
    };
    let ir = image::save_ir_with_sources(&program, sources, depth).unwrap();
    let saved = image::load_ir(ir.as_slice()).unwrap();
    assert_eq!(
        ir_executor::run_with_call_limit(saved.program(), saved.call_depth_limit()).unwrap(),
        expected
    );
    let code = image::save_vm_with_sources(&program, sources, depth).unwrap();
    let saved = image::load_vm(code.as_slice()).unwrap();
    assert_eq!(
        vm::run_with_call_limit(saved.program(), saved.call_depth_limit()).unwrap(),
        expected
    );
}
