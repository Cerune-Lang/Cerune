use cerune_lang::{
    bytecode::BytecodeProgram,
    ir::{self, image},
    ir_executor, mir, modules, ssa_executor, vm,
};
use std::num::NonZeroU32;

const EXAMPLE: &str = include_str!("../../examples/lookup_field.ceru");
const EXPECTED: &str = concat!(
    "{warehouse: 10, rows: 3, net: 9}\n",
    "(\"invalid format\", 5, 11)\n",
    "{warehouse: 11, rows: 0, net: 0}\n",
    "(\"out of range\", 19, 39)\n",
    "{warehouse: 12, rows: 2, net: 0}\n",
);

fn images(
    source: &str,
    depth: NonZeroU32,
) -> (image::Loaded<ir::Program>, image::Loaded<BytecodeProgram>) {
    let module = modules::from_source(source).unwrap();
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    program.string_heap_limit = 0;
    let ir = image::save_ir_with_sources(&program, &module.sources, depth).unwrap();
    let vm = image::save_vm_with_sources(&program, &module.sources, depth).unwrap();
    let ir = image::load_ir(ir.as_slice()).unwrap();
    let vm = image::load_vm(vm.as_slice()).unwrap();
    assert_eq!(ir.call_depth_limit(), depth);
    assert_eq!(vm.call_depth_limit(), depth);
    assert_eq!(ir.program().array_heap_limit, 0);
    assert_eq!(ir.program().string_heap_limit, 0);
    assert_eq!(vm.program().array_heap_limit, 0);
    assert_eq!(vm.program().string_heap_limit, 0);
    (ir, vm)
}

#[test]
fn saved_fields_keep_offsets_and_totals_before_and_after_ssa_passes() {
    let fields = include_str!("../../examples/integer_parsing/range.ceru");
    let parsed =
        "Value{value: -42}\nValue{value: 18446744073709551615}\nInvalidFormat{}\nOutOfRange{}\n";
    for (source, expected, depth) in [(EXAMPLE, EXPECTED, 4), (fields, parsed, 2)] {
        let limit = NonZeroU32::new(depth).unwrap();
        let (ir, vm) = images(source, limit);
        assert_eq!(
            ir_executor::run_with_call_limit(ir.program(), limit).unwrap(),
            expected
        );
        assert_eq!(
            vm::run_with_call_limit(vm.program(), limit).unwrap(),
            expected
        );
        let m = mir::lower(ir.program()).unwrap();
        let ssa = mir::ssa::construct(&m).unwrap();
        assert_eq!(
            ssa_executor::run_with_call_limit(&ssa, limit).unwrap(),
            expected
        );
        for pass in mir::ssa::Pass::ALL {
            let optimized = pass.apply(&ssa).unwrap();
            assert_eq!(
                ssa_executor::run_with_call_limit(optimized.program(), limit).unwrap(),
                expected,
                "{}",
                pass.name()
            );
        }
    }
}

#[test]
fn one_missing_frame_stops_at_the_matching_magnitude_call_in_each_parser() {
    for parser in ["parse_u64", "parse_i64"] {
        let call = format!(r#"field::{parser}("港42", 3, 5)"#);
        let source = format!(
            r#"import "std:num::range" as field;
            print("reading");
            print({call});
            print("done");"#
        );
        let (ir, vm) = images(&source, NonZeroU32::MIN);
        let stop =
            ir_executor::run_with_call_limit(ir.program(), ir.call_depth_limit()).unwrap_err();
        let other = vm::run_with_call_limit(vm.program(), vm.call_depth_limit()).unwrap_err();
        assert_eq!(stop.output(), "reading\n");
        assert_eq!(other.output(), stop.output());
        let failure = stop.call_failure().unwrap();
        assert_eq!(other.call_failure(), Some(failure));
        let [frame] = failure.active() else {
            panic!("expected one parser frame")
        };
        let caller = frame.origin.unwrap().span;
        let site = failure.attempted().origin.unwrap().span;
        for sources in [ir.sources(), vm.sources()] {
            assert_eq!(sources.slice(caller), Some(call.as_str()));
            let file = sources.get(site.source_id()).unwrap();
            assert_eq!(file.name(), "std:num::range");
            let expression = "magnitude(text, start, end)";
            assert_eq!(sources.slice(site), Some(expression));
            let start = file.text().find(&format!("pub fn {parser}(")).unwrap();
            assert_eq!(
                site.start(),
                start + file.text()[start..].find(expression).unwrap()
            );
        }
    }
}
