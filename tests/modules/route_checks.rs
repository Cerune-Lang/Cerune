use super::check_output;
use cerune_lang::{
    bytecode, ir, ir_executor, mir, mir_executor, modules, run_bytecode, ssa_executor,
};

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

pub(super) fn check_stop(
    module: &modules::Compilation,
    ir: &ir::Program,
    code: &str,
    site: &str,
    output: &str,
) {
    let stop = ir_executor::run(ir).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), code);
    let (file, _) = module.source_position(failure.span).unwrap();
    assert_eq!(&file.text()[failure.span.start()..failure.span.end()], site);
    assert_eq!(stop.output(), output);

    let mir = mir::lower(ir).unwrap();
    let ssa = mir::ssa::construct(&mir).unwrap();
    let m = mir_executor::run(&mir).unwrap_err();
    let s = ssa_executor::run(&ssa).unwrap_err();
    let v = run_bytecode(&bytecode::lower(ir).unwrap()).unwrap_err();
    for (reason, prior) in [
        (m.runtime_failure(), m.output()),
        (s.runtime_failure(), s.output()),
        (v.runtime_failure(), v.vm_error().output()),
    ] {
        assert_eq!(reason, Some(failure));
        assert_eq!(prior, stop.output());
    }
    for pass in mir::ssa::Pass::ALL {
        let optimized = pass.apply(&ssa).unwrap();
        let stopped = ssa_executor::run(optimized.program()).unwrap_err();
        assert_eq!(stopped.runtime_failure(), Some(failure), "{}", pass.name());
        assert_eq!(stopped.output(), stop.output(), "{}", pass.name());
    }
}
