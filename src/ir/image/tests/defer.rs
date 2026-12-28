use super::*;

#[test]
fn deferred_calls_run_once_after_early_propagation_and_success() {
    let (ir, vm) = save(include_str!("../../../../examples/scope_exit.ceru"));
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let expected = "Err{error: 1}\n1\nErr{error: 2}\n2\n1\nOk{value: 3}\n";
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}

#[test]
fn saved_return_value_and_stop_keep_their_source_positions() {
    let (ir, vm) = save(
        "fn emit(n:i64)->void { print(n); }
         fn close(n:i64)->void { print(10/n); }
         fn mark(n:i64)->i64 { print(n); return n; }
         fn read(stop:bool)->i64 {
             defer emit(9);
             defer close(0);
             if stop { return mark(3); }
             return mark(4);
         }
         print(read(true));",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let error = ir_executor::run(ir.program()).unwrap_err();
    let other = crate::run_bytecode(vm.program()).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(ir.sources().slice(failure.span), Some("10/n"));
    assert_eq!(other.runtime_failure(), Some(failure));
    assert_eq!(error.output(), "3\n");
    assert_eq!(other.vm_error().output(), error.output());
}

#[test]
fn saved_deferred_array_keeps_its_value_on_both_return_paths() {
    let (ir, vm) = save(
        "fn show(v:[i64])->void { print(v); }
         fn get(early:bool)->[i64] {
             mut data:[i64] = array_copy([1]);
             defer show(data);
             data[0]=2;
             if early { return data; }
             data[0]=3;
             return data;
         }
         print(get(true));
         print(get(false));",
    );
    let ir = load_ir(&ir[..]).unwrap();
    let vm = load_vm(&vm[..]).unwrap();
    let expected = "[1]\n[2]\n[1]\n[3]\n";
    assert_eq!(ir_executor::run(ir.program()).unwrap(), expected);
    assert_eq!(crate::run_bytecode(vm.program()).unwrap(), expected);
}
