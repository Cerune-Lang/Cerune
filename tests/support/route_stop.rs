use cerune_lang::{
    bytecode, ir, ir_executor, mir, mir_executor, modules, run_bytecode, ssa_executor,
};

pub(crate) fn check_stop(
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
