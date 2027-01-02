//! 動的配列のIR・MIR・VM・生成C・LLVM・QBE・WAT・ASM・自前Objectの結果・停止理由・出自を照合します。
#[path = "support/c_arrays.rs"]
mod c_arrays;
#[path = "support/crash_dialogs.rs"]
mod crash_dialogs;
#[path = "support/llvm_arrays.rs"]
mod llvm_arrays;
#[path = "support/native_arrays.rs"]
mod native_arrays;
#[path = "dynamic_arrays/properties.rs"]
mod properties;
#[path = "support/qbe_arrays.rs"]
mod qbe_arrays;
#[path = "support/wat_arrays.rs"]
mod wat_arrays;
use cerune_lang::{bytecode, compile_to_ir, ir, ir_executor, run_bytecode};

fn compare(source: &str, limit: u64) -> Result<String, ir_executor::ExecutionError> {
    let mut program = compile_to_ir(source).unwrap_or_else(|e| panic!("{source}\n{e:?}"));
    program.array_heap_limit = limit;
    let direct = ir_executor::run(&program);
    let mir_program = cerune_lang::mir::lower(&program).unwrap();
    let mir = cerune_lang::mir_executor::run(&mir_program);
    match (&direct, &mir) {
        (Ok(a), Ok(b)) => assert_eq!(a, b),
        (Err(a), Err(b)) => {
            assert!(a.runtime_failure().is_some(), "{a:?}");
            assert_eq!(a.runtime_failure(), b.runtime_failure(), "{b:?}");
            assert_eq!(a.output(), b.output());
        }
        _ => panic!("HIR: {direct:?}\nMIR: {mir:?}"),
    }
    let ssa = cerune_lang::mir::ssa::construct(&mir_program).unwrap();
    let ssa_result = cerune_lang::ssa_executor::run(&ssa);
    match (&direct, &ssa_result) {
        (Ok(a), Ok(b)) => assert_eq!(a, b),
        (Err(a), Err(b)) => {
            assert_eq!(a.runtime_failure(), b.runtime_failure());
            assert_eq!(a.output(), b.output());
        }
        _ => panic!("IR: {direct:?}\nSSA: {ssa_result:?}"),
    }
    let lowered = cerune_lang::mir::ssa::lower(&ssa).unwrap();
    assert_eq!(cerune_lang::mir_executor::run(&lowered.program), mir);
    let vm = run_bytecode(&bytecode::lower(&program).unwrap());
    match (&direct, &vm) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "{source}"),
        (Err(a), Err(b)) => {
            assert!(a.runtime_failure().is_some(), "{a:?}\n{source}");
            assert_eq!(a.runtime_failure(), b.runtime_failure(), "{source}");
            assert_eq!(a.output(), b.vm_error().output(), "{source}");
        }
        _ => panic!("IR: {direct:?}\nVM: {vm:?}\n{source}"),
    }
    c_arrays::compare(&program, &direct);
    llvm_arrays::compare(&program, &direct);
    qbe_arrays::compare(&program, &direct);
    wat_arrays::compare(&program, &direct);
    native_arrays::compare(&program, &direct);
    direct
}

#[test]
fn dispatch_forwards_the_callers_one_owned_copy_to_the_selected_target() {
    // The caller and the selected function each own two i64 values.
    let source = r#"type Box { data:[i64] }
        fn touch(b:Box)->bool { print(2); return b.data[0]==7; }
        fn show(b:Box)->void { print(b.data); }
        x: = Box{data:array_copy([7,8])};
        label: = concat("read","!");
        verify: = fn [label:string](b:Box)->bool { print(label); return b.data[1]==8; };
        print(1);
        print(invoke(fn touch,x));
        print(invoke(verify,x));
        invoke(fn show,x);
        print(x.data);"#;
    for entry in ["touch(x)", "invoke(fn touch,x)"] {
        let src = source.replace("invoke(fn touch,x)", entry);
        assert_eq!(
            compare(&src, 32).unwrap(),
            "1\n2\ntrue\nread!\ntrue\n[7, 8]\n[7, 8]\n"
        );
        let stop = compare(&src, 31).unwrap_err();
        let error = stop.runtime_failure().unwrap();
        let start = src.find(entry).unwrap() + entry.find('x').unwrap();
        assert_eq!(error.code.name(), "allocation-limit-exceeded");
        assert_eq!(stop.output(), "1\n");
        assert_eq!((error.span.start(), error.span.end()), (start, start + 1));
    }

    let deferred = r#"type Box { data:[i64] }
        fn show(b:Box)->void { print(b.data); }
        x: = Box{data:array_copy([7,8])};
        defer invoke(fn show,x);
        print(1);"#;
    assert_eq!(compare(deferred, 32).unwrap(), "1\n[7, 8]\n");
    failure(deferred, 31, "allocation-limit-exceeded", "");
}

#[test]
fn selecting_a_deferred_callback_from_a_record_evaluates_the_index_once() {
    let source = r#"type Event { data:[i64] }
        type Hooks<T> { close:[fn(T)->void;1] }
        fn finish(x:Event)->void { print(x.data); }
        fn index()->i64 { print(2); return 0; }
        fn id<V>(v:V)->V { return v; }
        fn read(x:u8)->u8 { return x; }
        fn get<T,U>(p:(T,U),f:fn(T)->u8)->u8 { (a,_):=p; return invoke(f,a); }
        hooks: = Hooks::<Event>{close:[fn finish]};
        x: = Event{data:array_copy([7,8])};
        print(1);
        defer invoke(hooks.close[index()], x);
        print(get((10,id(true)),fn read));"#;
    assert_eq!(compare(source, 32).unwrap(), "1\n2\n10\n[7, 8]\n");
    failure(source, 31, "allocation-limit-exceeded", "1\n2\n");
}

#[test]
fn tuple_payload_discards_skip_two_array_copies() {
    let direct = r#"enum Choice { Hit { pair: ([i64], i64) } }
        source: Choice = Choice::Hit { pair: (array_copy([5, 6]), 7) };
        print(1);
        match source { Choice::Hit { pair: (_, n) } => { print(n); }, }"#;
    let named = direct
        .replace("(_, n)", "pair")
        .replace("print(n);", "(_, n): = pair; print(n);");
    // Each array holds two i64s. Both forms keep the source and the subject.
    // The two-step form also stores the whole payload and its unpacking temporary.
    for (src, required) in [(direct, 32), (named.as_str(), 64)] {
        assert_eq!(compare(src, required).unwrap(), "1\n7\n");
        failure(src, required - 1, "allocation-limit-exceeded", "1\n");
    }
}

#[test]
fn deferred_call_and_return_transfer_the_saved_array_once() {
    let src = r#"fn show(v:[i64])->void { print(v); }
        fn get(early:bool)->[i64] {
            defer show(array_copy([1]));
            if early { return array_copy([2]); }
            return array_copy([3]);
        }
        print(get(true));
        print(get(false));"#;
    assert_eq!(compare(src, 16).unwrap(), "[1]\n[2]\n[1]\n[3]\n");
    failure(src, 15, "allocation-limit-exceeded", "");

    let capture = "fn show(v:[i64])->void {print(v);} defer show(array_copy([7]));";
    assert_eq!(compare(capture, 8).unwrap(), "[7]\n");
    let result = "fn done()->void{print(3);} fn get()->[i64]{defer done();return array_copy([7]);} print(get());";
    assert_eq!(compare(result, 8).unwrap(), "3\n[7]\n");
}

fn success(source: &str, expected: &str) {
    assert_eq!(
        compare(source, ir::DEFAULT_ARRAY_HEAP_LIMIT).unwrap(),
        expected,
        "{source}"
    );
}
fn failure(source: &str, limit: u64, code: &str, output: &str) {
    let e = compare(source, limit).unwrap_err();
    assert_eq!(e.runtime_failure().unwrap().code.name(), code, "{source}");
    assert_eq!(e.output(), output, "{source}");
}

#[test]
fn recursive_calls_release_local_arrays_before_the_next_allocation() {
    let source = r#"
        fn add(n: i64) -> i64 {
            slot: = array_copy([n]);
            if n == 0 { return slot[0]; }
            rest: = add(n - 1);
            return slot[0] + rest;
        }
        print(add(2));
        print(add(11));
        all_slots: = array_repeat::<i64>(7, 12);
        print(array_len(all_slots));"#;

    // 12 段の呼び出しが 1 要素ずつ保持します。復帰後は 96 バイトすべてを使えます。
    assert_eq!(compare(source, 96).unwrap(), "3\n66\n12\n");
    let error = compare(source, 95).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(error.output(), "3\n");
    assert_eq!(
        &source[failure.span.start()..failure.span.end()],
        "array_copy([n])"
    );
}

#[test]
fn repeated_stores_detach_shared_rows_and_evaluate_indices_before_values() {
    success(
        r#"
        fn index(i:i64) -> i64 {print(i);return i;}
        fn item(v:i64) -> i64 {print("value");return v;}
        mut board:[[i64;2];2]=[[1,2],[3,4]];
        snapshot: = board;
        row: = board[1];
        board[index(1)][index(0)] = item(board[0][1]);
        board[1][1] = board[1][0]+1;
        board[0] = board[1];
        board[1][1] = 7;
        print(board);
        print(snapshot);
        print(row);
        "#,
        "1\n0\nvalue\n[[2, 3], [2, 7]]\n[[1, 2], [3, 4]]\n[3, 4]\n",
    );
    failure(
        r#"
        fn index(i:i64) -> i64 {print(i);return i;}
        fn item() -> i64 {print("unreached");return 1;}
        mut board:[[i64;2];2]=[[1,2],[3,4]];
        board[index(1)][index(2)] = item();
        "#,
        1024,
        "array-index-out-of-bounds",
        "1\n2\n",
    );
}

#[test]
fn copies_nested_arrays_and_fixed_containers_independently() {
    success(
        r#"
        mut a:[[i64]]=array_copy([array_copy([1,2]),array_copy([3])]);
        b:infer=a; a[0][0]=9; a[1]=array_copy([4,5]); a=a;
        print(a); print(b); print(a==b);
        mut c:[[i64];2]=[array_copy([1]),array_copy([2])]; d:infer=c;
        c[0][0]=7; print(c); print(d);
    "#,
        "[[9, 2], [4, 5]]\n[[1, 2], [3]]\nfalse\n[[7], [2]]\n[[1], [2]]\n",
    );
}
#[test]
fn products_enums_generics_and_temporary_projection_preserve_ownership() {
    success(
        r#"
        type Pair { a:[i64], b:[i64] }
        enum E { A { value:Pair }, B }
        fn id<T>(v:T)->T { return v; }
        fn make()->Pair {return Pair{a:array_copy([1,2]),b:array_copy([3])};}
        mut a:[i64]=make().a; a[0]=7; print(a);
        p:Pair=make(); q:Pair=id::<Pair>(p); print(p==q);
        mut e:E=E::A{value:p}; saved:E=e; e=E::B{};
        print(e);
        selected:Pair=match saved { E::A{value:v}=>v, E::B{}=>make() };
        mut copy:[i64]=selected.a; copy[0]=8; print(selected.a); print(copy);
        updated:Pair=Pair{..q,a:array_copy([9])}; print(updated.a); print(updated.b); print(q.a); print(q.b);
    "#,
        "[7, 2]\ntrue\nB{}\n[1, 2]\n[8, 2]\n[9]\n[3]\n[1, 2]\n[3]\n",
    );
}
#[test]
fn iteration_uses_independent_snapshot_and_empty_arrays_work() {
    success(
        r#"
        mut a:[i64]=array_copy([1,2,3]);
        for (x:i64 in a) { print(x); a=array_copy([9]); }
        print(a);
        empty:[i64]=array_copy_range(a,1,1);
        for (x:i64 in empty) { print(99); }
        print(empty); print(array_len(empty)); print(empty==array_copy_range(a,0,0));
        print(empty==a); print(empty!=a);
        for (x:[i64] in array_copy([array_copy([1]),array_copy([2])])) {
            if x[0]==1 {continue;} print(x); break;
        }
    "#,
        "1\n2\n3\n[9]\n[]\n0\ntrue\nfalse\ntrue\n[2]\n",
    );
}
#[test]
fn all_scalar_types_and_exact_string_bytes() {
    for (ty, value, output) in [
        ("bool", "true", "true"),
        ("i8", "-128", "-128"),
        ("i16", "-32768", "-32768"),
        ("i32", "-2147483648", "-2147483648"),
        ("i64", "-9223372036854775808", "-9223372036854775808"),
        ("u8", "255", "255"),
        ("u16", "65535", "65535"),
        ("u32", "4294967295", "4294967295"),
        ("u64", "18446744073709551615", "18446744073709551615"),
        ("f32", "1.5", "1.5"),
        ("f64", "2.5", "2.5"),
    ] {
        success(
            &format!(
                "s:[{ty};1]=[{value}]; a:[{ty}]=array_copy(s); b:infer=a; print(b[0]);print(a==b);"
            ),
            &format!("{output}\ntrue\n"),
        );
    }
    success(
        r#"a:[string]=array_copy([concat("日","本\0\r\n"),"e\u{301}","é"]); b:infer=a;
        print(b[0]);print(b[1]==b[2]);print(a==b);"#,
        "日本\0\r\n\nfalse\ntrue\n",
    );
}
#[test]
fn ranges_evaluate_all_arguments_before_validation_and_preserve_output() {
    let source = r#"fn source()->[i64]{print("source");return array_copy([1,2]);}
        fn start()->i64{print("start");return -1;}
        fn end()->i64{print("end");return 2;}
        print(array_copy_range(source(),start(),end()));"#;
    failure(
        source,
        128,
        "array-range-out-of-bounds",
        "source\nstart\nend\n",
    );
    failure(
        r#"fn end()->i64{print("end");return 1/0;} a:[i64]=array_copy([1]);print(array_copy_range(a,-1,end()));"#,
        64,
        "division-by-zero",
        "end\n",
    );
    for (a, b) in [(-1, 0), (2, 1), (0, 4)] {
        failure(
            &format!("print(\"before\");print(array_copy_range([1,2,3],{a},{b}));"),
            0,
            "array-range-out-of-bounds",
            "before\n",
        );
    }
    success(
        "a:[i64]=array_copy_range([1,2,3],1,3);print(a);print(false && array_len(array_copy_range(a,-1,2))==0);",
        "[2, 3]\nfalse\n",
    );
}
#[test]
fn budget_counts_copies_but_not_reads_and_reclaims_scopes() {
    let reads = "a:[i64]=array_copy([1,2,3]);print(a);print(array_len(a));print(a==a);print(a[1]);";
    assert_eq!(compare(reads, 24).unwrap(), "[1, 2, 3]\n3\ntrue\n2\n");
    failure(reads, 23, "allocation-limit-exceeded", "");
    let self_copy = "mut a:[i64]=array_copy([1,2,3]);print(a);a=a;print(a);";
    failure(self_copy, 47, "allocation-limit-exceeded", "[1, 2, 3]\n");
    assert_eq!(compare(self_copy, 48).unwrap(), "[1, 2, 3]\n[1, 2, 3]\n");
    assert_eq!(
        compare(
            "for(mut i:i64=0;i<10;i=i+1){a:[i64]=array_copy([i]);print(a[0]);}",
            8
        )
        .unwrap(),
        "0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n"
    );
    assert_eq!(
        compare("print(array_copy_range([1],0,0));", 0).unwrap(),
        "[]\n"
    );
    failure(
        "fn later()->i64{print(99);return 0;} fn use_array(a:[i64],b:i64)->void{} a:[i64]=array_copy([1]); use_array(a,later());",
        8,
        "allocation-limit-exceeded",
        "",
    );
}
#[test]
fn bounds_fail_before_later_indices_or_rhs() {
    failure(
        r#"fn later()->i64{print(99);return 0;} mut a:[[i64]]=array_copy([array_copy([1])]);a[1][later()]=later();"#,
        64,
        "array-index-out-of-bounds",
        "",
    );
    failure(
        "a:[i64]=array_copy_range([1],0,0);print(a[0]);",
        0,
        "array-index-out-of-bounds",
        "",
    );
}
#[test]
fn copied_and_returned_parameters_have_one_owner_boundary() {
    let source = "fn size(a:[i64])->i64{return array_len(a);} print(size(array_copy([1,2,3])));";
    assert_eq!(compare(source, 24).unwrap(), "3\n");
    let source =
        "fn id<T>(a:T)->T{return a;} a:[i64]=array_copy([1]);b:[i64]=id::<[i64]>(a);print(b);";
    assert_eq!(compare(source, 24).unwrap(), "[1]\n");
}
#[test]
fn compiled_routes_accept_even_unused_dynamic_types() {
    use cerune_lang::codegen::{
        self,
        x86_64::{self, Target},
    };
    for source in [
        "print(array_copy([1]));",
        "type T{unused:[i64]} print(1);",
        "fn unused(a:[i64])->void{} print(1);",
    ] {
        let p = compile_to_ir(source).unwrap();
        c_arrays::compare(&p, &ir_executor::run(&p));
        llvm_arrays::compare(&p, &ir_executor::run(&p));
        qbe_arrays::compare(&p, &ir_executor::run(&p));
        wat_arrays::compare(&p, &ir_executor::run(&p));
        native_arrays::compare(&p, &ir_executor::run(&p));
        for result in [
            codegen::emit_x86_64_win_asm(&p),
            x86_64::emit_asm(&p, Target::X86_64UnknownLinuxGnu),
            x86_64::emit_asm_with_origins(&p, Target::X86_64PcWindowsMsvc),
        ] {
            assert!(!result.unwrap().is_empty());
        }
        for t in [Target::X86_64UnknownLinuxGnu, Target::X86_64PcWindowsMsvc] {
            assert!(!x86_64::emit_object(&p, t, true).unwrap().is_empty());
        }
    }
}

#[test]
fn examples_and_generated_steps_match_checked_artifacts() {
    success(
        include_str!("../examples/dynamic_arrays/coordinates.ceru"),
        "[[1, 2], [3, 4]]\n[[11, 1], [13, 3]]\n[[99, 1], [13, 3]]\nfalse\n",
    );
    success(
        include_str!("../examples/dynamic_arrays/labels.ceru"),
        "[\"月\", \"火\"]\n[\"予定:月\", \"予定:火\"]\n[\"休み\", \"予定:火\"]\nfalse\n",
    );

    success(
        include_str!("../examples/dynamic_arrays/batches.ceru"),
        "[[99, 20], []]\n[[10, 20], [30]]\n2\n0\n",
    );
    success(
        include_str!("../examples/dynamic_arrays/readings.ceru"),
        "[{valid: false, value: 0}, {valid: true, value: 20}]\n[{valid: true, value: 15}, {valid: true, value: 20}]\n35\n",
    );
    success(
        include_str!("../examples/dynamic_arrays/window.ceru"),
        "[20, 30]\n[10, 20, 30]\n[99, 30]\n[]\n",
    );
    for (source, expected) in [
        (
            include_str!("../examples/dynamic_arrays/copy.ceru"),
            include_str!("fixtures/dynamic-arrays/copy.stdout"),
        ),
        (
            include_str!("../examples/dynamic_arrays/nested.ceru"),
            include_str!("fixtures/dynamic-arrays/nested.stdout"),
        ),
    ] {
        success(source, expected);
    }
    let p = compile_to_ir(include_str!("fixtures/dynamic-arrays/source.ceru")).unwrap();
    assert_eq!(
        cerune_lang::codegen::emit_wat(&p).unwrap(),
        include_str!("fixtures/dynamic-arrays/wat.wat")
    );
    assert_eq!(
        cerune_lang::codegen::llvm::emit_llvm_with_target(
            &p,
            Some(cerune_lang::codegen::llvm::Target::X86_64UnknownLinuxGnu)
        )
        .unwrap(),
        include_str!("fixtures/dynamic-arrays/llvm.ll")
    );
    assert_eq!(
        cerune_lang::codegen::qbe::emit_qbe_with_target(
            &p,
            Some(cerune_lang::codegen::qbe::Target::X86_64UnknownLinuxGnu)
        )
        .unwrap(),
        include_str!("fixtures/dynamic-arrays/qbe.ssa")
    );
    assert_eq!(
        cerune_lang::codegen::emit_c(&p).unwrap(),
        include_str!("fixtures/dynamic-arrays/c.c")
    );
    assert_eq!(
        ir::text::emit(&p),
        include_str!("fixtures/dynamic-arrays/ir.ceir")
    );
    assert_eq!(
        bytecode::format_program(&bytecode::lower(&p).unwrap()),
        include_str!("fixtures/dynamic-arrays/bytecode.cebc")
    );
    success(
        include_str!("fixtures/dynamic-arrays/source.ceru"),
        "[9, 2]\n[1, 2]\n",
    );
}
#[test]
fn temporary_projection_releases_unused_storage_before_next_argument() {
    let source = r#"type P {a:[i64],b:[i64]}
        fn make()->P{return P{a:array_copy([1]),b:array_copy([2,3])};}
        fn take(a:[i64],b:[i64])->void{print(a);print(b);}
        take(make().a,array_copy([4,5]));"#;
    assert_eq!(compare(source, 24).unwrap(), "[1]\n[4, 5]\n");
}
#[test]
fn array_and_string_budgets_are_independent() {
    let mut p = compile_to_ir(r#"a:[string]=array_copy([concat("a","b")]);print(a);"#).unwrap();
    p.array_heap_limit = 16;
    p.string_heap_limit = 2;
    c_arrays::compare(&p, &ir_executor::run(&p));
    llvm_arrays::compare(&p, &ir_executor::run(&p));
    qbe_arrays::compare(&p, &ir_executor::run(&p));
    wat_arrays::compare(&p, &ir_executor::run(&p));
    native_arrays::compare(&p, &ir_executor::run(&p));
    assert_eq!(ir_executor::run(&p).unwrap(), "[\"ab\"]\n");
    assert_eq!(
        run_bytecode(&bytecode::lower(&p).unwrap()).unwrap(),
        "[\"ab\"]\n"
    );
    p.string_heap_limit = 1;
    c_arrays::compare(&p, &ir_executor::run(&p));
    llvm_arrays::compare(&p, &ir_executor::run(&p));
    qbe_arrays::compare(&p, &ir_executor::run(&p));
    wat_arrays::compare(&p, &ir_executor::run(&p));
    native_arrays::compare(&p, &ir_executor::run(&p));
    let e = ir_executor::run(&p).unwrap_err();
    assert_eq!(
        e.runtime_failure().unwrap().code.name(),
        "allocation-limit-exceeded"
    );
    assert_eq!(
        e.runtime_failure(),
        run_bytecode(&bytecode::lower(&p).unwrap())
            .unwrap_err()
            .runtime_failure()
    );
    assert_eq!(
        &r#"a:[string]=array_copy([concat("a","b")]);print(a);"#
            [e.origin().unwrap().span.start()..e.origin().unwrap().span.end()],
        r#"concat("a","b")"#
    );
}
#[test]
fn rejects_invalid_types_calls_recursion_and_constant_allocation() {
    for source in [
        "a:[i64]=[1,2];",
        "a:[i64;2]=array_copy([1,2]);",
        "print(array_copy(1));",
        "print(array_copy());",
        "print(array_copy_range([1],0));",
        "print(array_copy_range([1],0.0,1));",
        "a:[i64]=array_copy([1]);print(a==[1]);",
        "type Recursive {values:[Recursive]}",
        "const A:[i64]=array_copy([1]);",
        "fn array_copy(a:i64)->i64{return a;}",
        "fn array_copy_range(a:i64)->i64{return a;}",
    ] {
        assert!(compile_to_ir(source).is_err(), "{source}");
    }
}

#[path = "support/process.rs"]
mod process;

#[test]
fn cli_examples_limits_modules_and_target_requirements_are_explicit() {
    use std::{
        fs,
        process::Command,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    struct Workspace(std::path::PathBuf);
    impl Drop for Workspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let w = Workspace(std::env::temp_dir().join(format!(
            "cerune-dynamic-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    fs::create_dir(&w.0).unwrap();
    let cli = |args: &[&str]| {
        process::bounded_output(
            Command::new(env!("CARGO_BIN_EXE_cerune")).args(args),
            &w.0,
            "dynamic-cli",
            Duration::from_secs(30),
        )
        .unwrap()
    };
    for (name, expected) in [
        ("copy", include_str!("fixtures/dynamic-arrays/copy.stdout")),
        (
            "nested",
            include_str!("fixtures/dynamic-arrays/nested.stdout"),
        ),
    ] {
        let file = format!("examples/dynamic_arrays/{name}.ceru");
        for command in ["run", "run-ir", "run-vm"] {
            let result = cli(&[command, &file]);
            assert!(
                result.status.success(),
                "{:?}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(result.stdout, expected.as_bytes());
        }
    }
    let file = "tests/fixtures/dynamic-arrays/source.ceru";
    for command in ["run", "run-vm"] {
        let result = cli(&[
            command,
            file,
            "--array-heap-limit",
            "32",
            "--string-heap-limit",
            "0",
        ]);
        assert!(
            result.status.success(),
            "{:?}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, b"[9, 2]\n[1, 2]\n");
        let result = cli(&[command, file, "--array-heap-limit", "31"]);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("allocation-limit-exceeded"));
    }
    for limit in ["32", "31"] {
        let wat = cli(&[
            "emit-wat",
            file,
            "--array-heap-limit",
            limit,
            "--string-heap-limit",
            "0",
        ]);
        assert!(wat.status.success(), "{wat:?}");
        let text = String::from_utf8(wat.stdout).unwrap();
        if let Some(actual) = wat_arrays::execute(&text) {
            let mut p = compile_to_ir(include_str!("fixtures/dynamic-arrays/source.ceru")).unwrap();
            p.array_heap_limit = limit.parse().unwrap();
            match ir_executor::run(&p) {
                Ok(expected) => {
                    assert!(actual.status.success(), "{actual:?}");
                    assert_eq!(actual.stdout, expected.as_bytes());
                    assert!(actual.stderr.is_empty());
                }
                Err(expected) => {
                    assert!(!actual.status.success());
                    assert_eq!(actual.stdout, expected.output().as_bytes());
                    assert_eq!(
                        String::from_utf8(actual.stderr).unwrap(),
                        format!("cerune: {}\n", expected.runtime_failure().unwrap().record())
                    );
                }
            }
        }
    }
    let preserved = w.0.join("missing-llvm-target.ll");
    fs::write(&preserved, b"keep").unwrap();
    let result = cli(&["emit-llvm", file, "-o", preserved.to_str().unwrap()]);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("call depth checks require an explicit --target")
    );
    assert_eq!(fs::read(&preserved).unwrap(), b"keep");
    let result = cli(&["emit-qbe", file, "-o", preserved.to_str().unwrap()]);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("call depth checks require an explicit --target")
    );
    assert_eq!(fs::read(&preserved).unwrap(), b"keep");
    for command in ["emit-asm", "emit-obj"] {
        for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"] {
            let out = w.0.join("native-output");
            let result = cli(&[
                command,
                file,
                "-o",
                out.to_str().unwrap(),
                "--target",
                target,
                "--annotate-origins",
            ]);
            assert!(result.status.success(), "{command}: {result:?}");
            assert!(!fs::read(&out).unwrap().is_empty());
        }
    }
    for options in [
        vec!["--array-heap-limit"],
        vec!["--array-heap-limit", "-1"],
        vec!["--array-heap-limit", "--string-heap-limit", "0", "32"],
        vec!["--array-heap-limit", "1.5"],
        vec!["--array-heap-limit", "9223372036854775808"],
        vec!["--array-heap-limit", "1", "--array-heap-limit", "2"],
    ] {
        let mut args = vec!["run", file];
        args.extend(options);
        let result = cli(&args);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("--array-heap-limit"));
    }
    for command in ["check", "emit-sources"] {
        assert!(
            !cli(&[command, file, "--array-heap-limit", "0"])
                .status
                .success()
        );
    }
    fs::write(
        w.0.join("values.ceru"),
        "pub fn make()->[i64]{return array_copy([1,2]);}",
    )
    .unwrap();
    let main = w.0.join("main.ceru");
    fs::write(
        &main,
        "import \"values.ceru\" as values; a:[i64]=values::make();print(a);",
    )
    .unwrap();
    let result = cli(&["run", main.to_str().unwrap()]);
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"[1, 2]\n");
    for module_source in [
        "pub fn make()->[i64]{return array_copy([1,2]);}",
        "pub fn make()->[i64]{print(7);return array_copy_range([1],-1,1);}",
    ] {
        fs::write(w.0.join("values.ceru"), module_source).unwrap();
        let p = cerune_lang::modules::load(&main).unwrap().to_ir().unwrap();
        let direct = ir_executor::run(&p);
        let vm = run_bytecode(&bytecode::lower(&p).unwrap());
        match (&direct, &vm) {
            (Ok(a), Ok(b)) => assert_eq!(a, b),
            (Err(a), Err(b)) => {
                assert_eq!(a.runtime_failure(), b.runtime_failure());
                assert_eq!(a.output(), b.vm_error().output());
            }
            _ => panic!("module IR/VM mismatch"),
        }
        c_arrays::compare(&p, &direct);
        llvm_arrays::compare(&p, &direct);
        qbe_arrays::compare(&p, &direct);
        wat_arrays::compare(&p, &direct);
        native_arrays::compare(&p, &direct);
    }
    fs::write(
        w.0.join("values.ceru"),
        "pub fn make()->[i64]{return array_copy([1,2]);}",
    )
    .unwrap();
    let result = cli(&["run-vm", main.to_str().unwrap()]);
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"[1, 2]\n");
}
#[test]
fn inactive_payloads_need_no_array_storage() {
    assert_eq!(
        compare("enum E{A{a:[string]},B} a:E=E::B{};b:E=a;print(a==b);", 0).unwrap(),
        "true\n"
    );
}

#[test]
fn partial_nested_copy_failure_and_element_replacement_keep_previous_output() {
    let source =
        r#"a:[[i64]]=array_copy([array_copy([1]),array_copy([2])]);print(a);b:infer=a;print(b);"#;
    failure(source, 88, "allocation-limit-exceeded", "[[1], [2]]\n");
    assert_eq!(compare(source, 96).unwrap(), "[[1], [2]]\n[[1], [2]]\n");
    let source = r#"mut a:[[i64]]=array_copy([array_copy([1])]);keep:[i64]=array_copy([7]);print(a);a[0]=a[0];print(a);"#;
    failure(source, 39, "allocation-limit-exceeded", "[[1]]\n");
    assert_eq!(compare(source, 40).unwrap(), "[[1]]\n[[1]]\n");
}

#[test]
fn c_allocation_boundaries_are_distinct_from_budget_and_empty_storage() {
    let p = compile_to_ir("print(array_copy([1]));").unwrap();
    c_arrays::runtime_boundaries(&p);
}

#[test]
fn llvm_allocation_failures_keep_the_original_operation_and_prior_output() {
    let p = compile_to_ir("print(7); print(array_copy([1]));").unwrap();
    llvm_arrays::runtime_boundaries(&p);
}

#[test]
fn array_memory_limit_is_independent_of_llvm_element_layout() {
    for (ty, value) in [("bool", "true"), ("f32", "1.5")] {
        let source = format!("source:[{ty};1]=[{value}]; a:[{ty}]=array_copy(source);print(a[0]);");
        assert_eq!(compare(&source, 8).unwrap(), format!("{value}\n"));
        failure(&source, 7, "allocation-limit-exceeded", "");
    }
}

#[test]
fn llvm_requires_explicit_array_target_and_preserves_origins() {
    use cerune_lang::codegen::llvm::{self, Options, Target};
    for source in [
        "print(array_copy([1]));",
        "type T{unused:[i64]} print(1);",
        "fn unused(a:[i64])->void{} print(1);",
    ] {
        let p = compile_to_ir(source).unwrap();
        assert!(
            llvm::emit_llvm(&p)
                .unwrap_err()
                .message()
                .contains("dynamic arrays require an explicit --target")
        );
        for target in [Target::X86_64UnknownLinuxGnu, Target::X86_64PcWindowsMsvc] {
            let plain = llvm::emit_llvm_with_target(&p, Some(target)).unwrap();
            let annotated = llvm::emit_llvm_with_options(
                &p,
                Options {
                    target: Some(target),
                    annotate_origins: true,
                },
            )
            .unwrap();
            let stripped = annotated
                .lines()
                .filter(|line| !line.trim_start().starts_with("; cerune-origin"))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            assert_eq!(plain, stripped);
        }
    }
}

#[test]
fn qbe_allocation_failures_keep_the_original_operation_and_prior_output() {
    let p = compile_to_ir("print(7); print(array_copy([1]));").unwrap();
    qbe_arrays::runtime_boundaries(&p);
}

#[test]
fn dynamic_arrays_and_stack_float_parameters_keep_their_types() {
    success(
        r#"
        fn choose(a:i64,b:i64,c:i64,d:i64,value:f32,source:[i64])->[f32] {
            print(source); return array_copy([value]);
        }
        fn pair(a:i64,b:i64,c:i64,value:f64,source:[i64])->[[f64];1] {
            print(source); return [array_copy([value])];
        }
        print(choose(1,2,3,4,1.5,array_copy([7])));
        print(pair(1,2,3,2.5,array_copy([8])));
    "#,
        "[7]\n[1.5]\n[8]\n[[2.5]]\n",
    );
}
#[test]
fn qbe_requires_an_explicit_array_target_even_for_unused_types() {
    use cerune_lang::codegen::qbe::{self, Target};
    for source in [
        "print(array_copy([1]));",
        "type T{unused:[i64]} print(1);",
        "fn unused(a:[i64])->void{} print(1);",
    ] {
        let p = compile_to_ir(source).unwrap();
        assert!(
            qbe::emit_qbe(&p)
                .unwrap_err()
                .message()
                .contains("dynamic arrays require an explicit --target")
        );
        for target in [Target::X86_64UnknownLinuxGnu, Target::X86_64PcWindowsMsvc] {
            let before = ir::text::emit(&p);
            assert!(
                qbe::emit_qbe_with_target(&p, Some(target))
                    .unwrap()
                    .contains(target.qbe_name())
            );
            assert_eq!(ir::text::emit(&p), before);
        }
    }
}

#[test]
fn wat_allocation_and_memory_boundaries_keep_original_origins() {
    let p = compile_to_ir("print(7); print(array_copy([1]));").unwrap();
    wat_arrays::runtime_boundaries(&p);
}

#[test]
fn wat_reuses_array_storage_and_string_storage_without_overlap() {
    wat_arrays::reuse_and_growth();
}

#[test]
fn dynamic_index_keeps_all_i64_bits_before_wasm32_addressing() {
    for index in ["-1", "4294967296", "9223372036854775807"] {
        failure(
            &format!("a:[i64]=array_copy([42]);print(7);print(a[{index}]);"),
            ir::DEFAULT_ARRAY_HEAP_LIMIT,
            "array-index-out-of-bounds",
            "7\n",
        );
        failure(
            &format!("mut a:[i64]=array_copy([42]);print(7);a[{index}]=9;"),
            ir::DEFAULT_ARRAY_HEAP_LIMIT,
            "array-index-out-of-bounds",
            "7\n",
        );
    }
}

#[test]
fn mixed_array_assignment_preserves_nested_index_call_temporaries() {
    success(
        r#"
        fn add(a:i64,b:i64)->i64 {print(a);return a+b;}
        mut a:[[i64;2]]=array_copy([[1,2],[3,4]]);
        keep:infer=a;
        a[add(0,add(0,1))][add(0,add(0,1))]=8;
        print(a);print(keep);
        mut b:[[i64];2]=[array_copy([1,2]),array_copy([3,4])];
        b[add(0,add(0,1))][add(0,add(0,1))]=9;
        print(b);
        "#,
        "0\n0\n0\n0\n[[1, 2], [3, 8]]\n[[1, 2], [3, 4]]\n0\n0\n0\n0\n[[1, 2], [3, 9]]\n",
    );
}
#[test]
fn native_origins_and_saved_assembly_match() {
    use cerune_lang::codegen::x86_64::{self, Target};
    let p = compile_to_ir(include_str!("fixtures/dynamic-arrays/source.ceru")).unwrap();
    for (target, expected) in [
        (
            Target::X86_64UnknownLinuxGnu,
            include_str!("fixtures/dynamic-arrays/linux.s"),
        ),
        (
            Target::X86_64PcWindowsMsvc,
            include_str!("fixtures/dynamic-arrays/windows.s"),
        ),
    ] {
        let plain = x86_64::emit_asm(&p, target).unwrap();
        assert_eq!(plain, expected);
        let annotated = x86_64::emit_asm_with_origins(&p, target).unwrap();
        let stripped = annotated
            .lines()
            .filter(|line| !line.starts_with("# cerune-") && !line.starts_with("cerune_origin_"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        assert_eq!(plain, stripped);
        assert!(!x86_64::emit_object(&p, target, true).unwrap().is_empty());
    }
}

#[test]
fn lowering_order_example_preserves_short_circuit_loop_edges_and_copy_failure() {
    let source = include_str!("../examples/dynamic_arrays/lowering_order.ceru");
    assert_eq!(compare(source, 48).unwrap(), "begin\n2\n40\n[10, 20, 30]\n");
    let error = compare(source, 47).unwrap_err();
    assert_eq!(error.output(), "begin\n");
    assert_eq!(
        error.runtime_failure().unwrap().code.name(),
        "allocation-limit-exceeded"
    );
    let start = source.find("positive(values, i)").unwrap() + "positive(".len();
    let span = error.origin().unwrap().span;
    assert_eq!((span.start(), span.end()), (start, start + "values".len()));
}

#[test]
fn mir_owned_values_example_matches_all_routes() {
    success(
        include_str!("../examples/ir_stages/owned_values.ceru"),
        "[\"こんにちは\", \"Cerune\"]\n[\"こんにちは！\", \"Cerune\"]\n[\"反復\"]\n",
    );
}

#[test]
fn repeat_evaluates_once_in_order_including_zero() {
    success(
        r#"
        fn seed()->i64 {print("seed");return 7;}
        fn count()->i64 {print("count");return 3;}
        print(array_repeat::<i64>(seed(),count()));
        print(array_repeat::<i64>(seed(),0));
    "#,
        "seed\ncount\n[7, 7, 7]\nseed\n[]\n",
    );
    assert_eq!(
        compare("print(array_repeat::<i64>(1,0));", 0).unwrap(),
        "[]\n"
    );
    failure(
        r#"fn seed()->i64{print("seed");return 1;}
        fn count()->i64{print("count");return -1;}
        print(array_repeat::<i64>(seed(),count()));"#,
        0,
        "array-length-out-of-range",
        "seed\ncount\n",
    );
    failure(
        r#"fn seed()->i64{print("seed");return 1/0;}
        fn count()->i64{print("count");return 0;}
        print(array_repeat::<i64>(seed(),count()));"#,
        0,
        "division-by-zero",
        "seed\n",
    );
    failure(
        r#"print(array_repeat::<i64>(1,1/0));"#,
        0,
        "division-by-zero",
        "",
    );
}
#[test]
fn repeat_nested_values_are_independent() {
    success(
        r#"
        fn copies<T>(seed:T,n:i64)->[T]{return array_repeat::<T>(seed,n);}
        mut seed:[i64]=array_copy([1,2]);
        mut repeated:[[i64]]=array_repeat::<[i64]>(seed,2);
        seed[0]=8; repeated[0][1]=9;
        print(seed);print(repeated);
        saved:infer=repeated; repeated[1][0]=7; print(saved);
        print(copies::<[i64;2]>([3,4],2));
        type P{values:[i64]}
        mut ps:[P]=array_repeat::<P>(P{values:array_copy([5])},2);
        ps[0]=P{values:array_copy([6])};print(ps);
        enum E{A{values:[i64]},B}
        es:[E]=array_repeat::<E>(E::A{values:array_copy([7])},2);
        print(es);print(es==es);
        e:E=E::B{};
        print(array_repeat::<i64>(match e {E::A{values:v}=>v[0],E::B{}=>4},1));
    "#,
        "[8, 2]\n[[1, 9], [1, 2]]\n[[1, 9], [1, 2]]\n[[3, 4], [3, 4]]\n[{values: [6]}, {values: [5]}]\n[A{values: [7]}, A{values: [7]}]\ntrue\n[4]\n",
    );
}
#[test]
fn repeat_budget_origin_and_temporary_release() {
    let source = "print(array_repeat::<i64>(3,-1));";
    let e = compare(source, 0).unwrap_err();
    let span = e.runtime_failure().unwrap().span;
    assert_eq!(
        &source[span.start()..span.end()],
        "array_repeat::<i64>(3,-1)"
    );
    failure(
        "print(array_repeat::<i64>(0,9223372036854775807));",
        0,
        "allocation-size-overflow",
        "",
    );
    failure(
        "print(array_repeat::<i64>(1,2));",
        15,
        "allocation-limit-exceeded",
        "",
    );
    assert_eq!(
        compare("print(array_repeat::<i64>(1,2));", 16).unwrap(),
        "[1, 1]\n"
    );
    let nested = "seed:[i64]=array_copy([1]);print(array_repeat::<[i64]>(seed,2));";
    assert_eq!(compare(nested, 56).unwrap(), "[[1], [1]]\n");
    let e = compare(nested, 55).unwrap_err();
    assert_eq!(
        e.runtime_failure().unwrap().code.name(),
        "allocation-limit-exceeded"
    );
    let span = e.runtime_failure().unwrap().span;
    assert_eq!(
        &nested[span.start()..span.end()],
        "array_repeat::<[i64]>(seed,2)"
    );
    assert_eq!(
        compare(
            "for(mut i:i64=0;i<3;i=i+1){print(array_repeat::<[i64]>(array_copy([1]),0));}",
            8
        )
        .unwrap(),
        "[]\n[]\n[]\n"
    );
    assert_eq!(
        compare(
            "seed:[i64]=array_copy([1]);print(array_repeat::<[i64]>(seed,0));print(seed);",
            8
        )
        .unwrap(),
        "[]\n[1]\n"
    );
}
#[test]
fn repeat_scalar_types_and_exact_strings() {
    for (ty, value) in [
        ("bool", "true"),
        ("i8", "-128"),
        ("i16", "-32768"),
        ("i32", "-2147483648"),
        ("i64", "-9223372036854775808"),
        ("u8", "255"),
        ("u16", "65535"),
        ("u32", "4294967295"),
        ("u64", "18446744073709551615"),
        ("f32", "1.5"),
        ("f64", "2.5"),
    ] {
        success(
            &format!("a:[{ty}]=array_repeat::<{ty}>({value},2);print(a[1]);print(a[0]==a[1]);"),
            &format!("{value}\ntrue\n"),
        );
    }
    success(
        r#"a:[string]=array_repeat::<string>(concat("日","本\0\r\n"),2);
        print(a[0]);print(a[0]==a[1]);print(array_repeat::<string>("e\u{301}",1)[0]=="é");"#,
        "日本\0\r\n\ntrue\nfalse\n",
    );
}
#[test]
fn array_empty_builds_typed_storage_without_a_seed() {
    let src = r#"
        const N: i64 = 2;
        type Row { bytes: [u8] }
        fn empty<T>() -> [T] { return array_empty::<T>(); }
        fn size<T>(items: [T]) -> i64 { return array_len(items); }
        print(size(array_empty::<u8>()));
        print(size(array_repeat::<u8>(0, 0)));
        rows: = empty::<Row>();
        print(rows);
        print(array_len(rows));
        print(array_capacity(rows));
        print(array_empty::<[string; N]>());
        print(array_empty::<(u8, bool)>());
        print(array_empty::<[i64]>());
    "#;
    assert_eq!(compare(src, 0).unwrap(), "0\n0\n[]\n0\n0\n[]\n[]\n[]\n");
    let src = r#"
        mut values: = array_empty::<i64>();
        print(array_try_push(values, 4));
        array_reserve(values, 1);
        print(array_try_push(values, 5));
        print(values);
    "#;
    assert_eq!(compare(src, 8).unwrap(), "false\ntrue\n[5]\n");
    failure(src, 7, "allocation-limit-exceeded", "false\n");
}

#[test]
fn array_empty_requires_one_element_type_and_no_value_arguments() {
    for source in [
        "array_empty::<u8>();",
        "print(array_empty());",
        "print(array_empty::<i64>(1));",
        "print(array_empty::<i64,u64>());",
        "print(array_empty::<2>());",
        "print(array_empty::<Unknown>());",
        "values: [u8] = array_empty::<i64>();",
        "const N: i64 = array_len(array_empty::<u8>());",
    ] {
        assert!(compile_to_ir(source).is_err(), "{source}");
    }
}

#[test]
fn array_empty_reports_previously_valid_local_names() {
    for (source, expected) in [
        (
            "fn array_empty() -> i64 { return 4; } fn main() -> void { print(array_empty()); }",
            "function name `array_empty` is reserved",
        ),
        (
            "fn array_empty<T>(x:T) -> T { return x; } fn main() -> void { print(array_empty::<i64>(7)); }",
            "reserved name `array_empty`",
        ),
        (
            "const array_empty:i64 = 9; fn main() -> void { print(array_empty); }",
            "constant name `array_empty` conflicts",
        ),
        (
            "fn id<array_empty>(x:array_empty) -> array_empty { return x; } fn main() -> void { print(id::<i64>(5)); }",
            "conflicting generic parameter array_empty",
        ),
    ] {
        let error = compile_to_ir(source).unwrap_err();
        assert!(error.message().contains(expected), "{source} {error:?}");
    }
}

#[test]
fn parcel_totals_match_generated_programs() {
    let source = include_str!("../examples/parcel_totals.ceru");
    assert_eq!(
        compare(source, 48).unwrap(),
        "1650\n[500, 550, 500]\n1650\n"
    );
    failure(source, 47, "allocation-limit-exceeded", "1650\n");
}

#[test]
fn parcel_types_match_generated_programs() {
    let source = include_str!("../examples/parcel_types.ceru");
    assert_eq!(compare(source, 48).unwrap(), "3\n[550, 700, 550]\n3\n");
    failure(source, 47, "allocation-limit-exceeded", "3\n");
}

#[test]
fn symbol_lookup_matches_generated_programs() {
    let source = include_str!("../examples/symbol_lookup.ceru");
    assert_eq!(compare(source, 0).unwrap(), "(3, 5)\n3\n10\n(3, 3)\n");
}

#[test]
fn symbol_keys_match_generated_programs() {
    success(
        include_str!("../examples/symbol_keys.ceru"),
        include_str!("fixtures/dynamic-arrays/symbol-keys.stdout"),
    );
    let src = r#"import "std:collections::map" as dict;
        fn key(n:i64)->i64 { print(n); return 12 / n; }
        items:[i64;3]=[4,0,2];
        print(dict::try_index_by(borrow items, fn key, 3));"#;
    failure(src, 48, "division-by-zero", "4\n0\n");
}

#[test]
fn specialized_function_values_match_generated_programs() {
    let symbols = include_str!("../examples/symbol_keys_by_type.ceru");
    assert_eq!(
        compare(symbols, 0).unwrap(),
        concat!(
            "Some{value: {source: 1, name: \"tick\", line: 6}}\nNone{}\n",
            "Some{value: {source: 2, name: \"tick\", line: 9}}\n",
            "Some{value: {source: 2, name: \"limit\", value: 30}}\n",
        )
    );

    // Two instantiations have identical signatures. Evaluate the selector and
    // operand once, then run only the selected body. Check its source position.
    let src = r#"fn divide<const N: i64>(x: i64) -> i64 {
            print(N);
            return N / x;
        }
        fn choose(i: i64) -> i64 { print(i); return i; }
        fn input(x: i64) -> i64 { print(x); return x; }
        functions: = [fn divide::<12>, fn divide::<18>];
        print(invoke(functions[choose(1)], input(3)));
        print(true || invoke(functions[choose(1)], input(0)) == 0);
        print(invoke(functions[choose(0)], input(0)));"#;
    let error = compare(src, 0).unwrap_err();
    assert_eq!(error.output(), "1\n3\n18\n6\ntrue\n0\n0\n12\n");
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "division-by-zero");
    assert_eq!(&src[failure.span.start()..failure.span.end()], "N / x");
}

#[test]
fn borrowed_record_matches_generated_programs() {
    let source = include_str!("../examples/borrowed_record.ceru");
    // The two morning readings and their snapshot use 16 bytes each.
    // Replacing the report allocates 8 more before releasing the old readings.
    assert_eq!(
        compare(source, 40).unwrap(),
        "2\n12\n9\n{name: \"morning\", readings: [12, 17]}\n"
    );
    // With room for only the original data, both reads still finish.
    let error = compare(source, 16).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "2\n12\n");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    let start = source.find("return batch;").unwrap() + "return ".len();
    assert_eq!((stop.span.start(), stop.span.end()), (start, start + 5));
}

#[test]
fn borrowed_operations_reuse_both_parcel_arrays() {
    let source = include_str!("../examples/borrowed_operations.ceru");
    // Three weights use 24 bytes. Two lots with two i64 fields use another 32.
    // Both arrays are live when the four callbacks read them.
    assert_eq!(compare(source, 56).unwrap(), "(3, 900)\n(5, 1200)\n");
    let error = compare(source, 55).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.start(), source.rfind("array_copy(").unwrap());
}

#[test]
fn search_rows_borrows_each_parcel_without_copying_its_weights() {
    let source = include_str!("../examples/search_rows.ceru");
    // The two parcels hold four i64 weights, leaving no space for a copy.
    assert_eq!(
        compare(source, 32).unwrap(),
        "Some{value: 1}\nSome{value: 0}\nSome{value: 1}\nNone{}\n"
    );
    let error = compare(source, 31).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "array_copy([300, 200, 400])"
    );
}

#[test]
fn record_search_stops_at_the_matching_row_or_the_failing_predicate() {
    let source = r#"import "std:collections::search" as search;
        type Row { key: i64 }
        fn matches(borrow row: Row, k: i64) -> bool {
            print(row.key);
            return 12 / row.key == k;
        }
        rows: = [Row { key: 5 }, Row { key: 3 }, Row { key: 0 }, Row { key: 4 }];
        print(search::position_by(borrow rows, 4, fn matches));
        print(search::rposition_by(borrow rows, 4, fn matches));
        print(99);"#;
    let error = compare(source, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "5\n3\nSome{value: 1}\n4\n0\n");
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(&source[stop.span.start()..stop.span.end()], "12 / row.key");
}

#[test]
fn record_search_passes_the_query_by_value_for_each_comparison() {
    let source = r#"import "std:collections::search" as search;
        type Row { key: i64 }
        type Filter { keys: [i64] }
        fn matches(borrow row: Row, filter: Filter) -> bool {
            print(row.key);
            return row.key == filter.keys[0];
        }
        rows: = [Row { key: 1 }, Row { key: 2 }];
        wanted: = Filter { keys: array_copy([2]) };
        print(search::position_by(borrow rows, wanted, fn matches));
        print(wanted.keys[0]);"#;
    // The caller, search and one active comparison each own one i64.
    assert_eq!(compare(source, 24).unwrap(), "1\n2\nSome{value: 1}\n2\n");
    let error = compare(source, 23).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.source_id().index(), 2);
    let module = include_str!("../src/standard/collections_search.ceru");
    assert_eq!(&module[stop.span.start()..stop.span.end()], "query");

    // Borrow the same filter for both comparisons. Only the caller owns an array.
    let borrowed = source
        .replace("filter: Filter", "borrow filter: Filter")
        .replace(
            "position_by(borrow rows, wanted",
            "position_with(borrow rows, borrow wanted",
        );
    assert_eq!(compare(&borrowed, 8).unwrap(), "1\n2\nSome{value: 1}\n2\n");
    let error = compare(&borrowed, 7).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(
        &borrowed[stop.span.start()..stop.span.end()],
        "array_copy([2])"
    );
}

#[test]
fn recall_search_borrows_product_lists_on_both_sides() {
    let source = include_str!("../examples/recall.ceru");
    // Five products and two recalled codes, each one i64.
    assert_eq!(
        compare(source, 56).unwrap(),
        "Some{value: 1}\nSome{value: 2}\n"
    );
    let error = compare(source, 55).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "array_copy([110, 305])"
    );
}

#[test]
fn borrowed_query_preserves_the_order_and_origin_of_a_failed_comparison() {
    let source = r#"import "std:collections::search" as search;
        type Row { key: i64 }
        type Filter { keys: [i64] }
        fn matches(borrow row: Row, borrow filter: Filter) -> bool {
            print(row.key);
            return filter.keys[row.key] == 7;
        }
        rows: = [Row { key: 0 }, Row { key: 2 }, Row { key: 1 }];
        wanted: = Filter { keys: array_copy([7, 8]) };
        print(search::position_with(borrow rows, borrow wanted, fn matches));
        print(search::rposition_with(borrow rows, borrow wanted, fn matches));
        print(99);"#;
    let error = compare(source, 16).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "0\nSome{value: 0}\n1\n2\n");
    assert_eq!(stop.code.name(), "array-index-out-of-bounds");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "filter.keys[row.key]"
    );
}

#[test]
fn invoke_checks_the_borrowed_fixed_row_before_the_next_argument() {
    let source = r#"type Row { n:i64 }
        fn mark(i:i64)->i64 { print(i); return i; }
        fn read(borrow r:Row,k:i64)->i64 { return r.n; }
        rows: = [Row{n:4}];
        print(invoke(fn read,borrow rows[mark(0)],mark(9)));"#;
    assert_eq!(compare(source, 0).unwrap(), "0\n9\n4\n");
    let bad = source.replace("mark(0)", "mark(1)");
    let error = compare(&bad, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "1\n");
    assert_eq!(stop.code.name(), "array-index-out-of-bounds");
    assert_eq!(&bad[stop.span.start()..stop.span.end()], "rows[mark(1)]");
}

#[test]
fn deque_push_front_copies_the_job_before_advancing_the_cursor() {
    let source = r#"import "std:collections::deque" as deque;
        type Job { id: i64, data: [i64] }
        fn main() -> void {
            mut slots: [Job; 2] = [
                Job { id: 0, data: array_empty::<i64>() },
                Job { id: 0, data: array_empty::<i64>() },
            ];
            job: = Job { id: 7, data: array_copy([11, 13]) };
            mut c: = deque::start(borrow slots);
            deque::Push::Ready { index: i, next: after } =
                deque::plan_push_front(borrow slots, c) else { return; };
            print((i, c.head, c.len));
            slots[i] = job;
            c = after;
            print((c.head, c.len));
            print(slots[c.head]);
        }"#;
    // 元の仕事と追加先が i64 の値を 2 個ずつ持つため、合計 32 バイトを使う。
    assert_eq!(
        compare(source, 32).unwrap(),
        "(1, 0, 0)\n(1, 1)\n{id: 7, data: [11, 13]}\n"
    );
    let error = compare(source, 31).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "(1, 0, 0)\n");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.source_id().index(), 1);
    let start = source.rfind("job;").unwrap();
    assert_eq!((stop.span.start(), stop.span.end()), (start, start + 3));
}

#[test]
fn arena_get_copies_only_a_present_nested_array() {
    let source = r#"import "std:collections::arena" as arena;
        import "std:option" as opt;
        fn main() -> void {
            mut rows: [[i64]; 1] = [array_copy([6, 7])];
            opt::Option::<arena::Id<[i64]>>::Some { value: first } =
                arena::id_at(borrow rows, 0) else { return; };
            print(arena::contains(borrow rows, first));
            print(arena::get(borrow rows, arena::next_id(borrow rows)));
            saved: = arena::get(borrow rows, first);
            rows[0][0] = 9;
            print(saved);
            print(rows[0]);
        }"#;
    assert_eq!(
        compare(source, 32).unwrap(),
        "true\nNone{}\nSome{value: [6, 7]}\n[9, 7]\n"
    );
    let stop = compare(source, 31).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.output(), "true\nNone{}\n");
    let module = cerune_lang::modules::from_source(source).unwrap();
    let (file, _) = module.source_position(failure.span).unwrap();
    assert_eq!(file.name(), "std:collections");
    assert_eq!(
        &file.text()[failure.span.start()..failure.span.end()],
        "items[index]"
    );
}

#[test]
fn arena_reservation_keeps_earlier_ids_and_reports_the_growth_site() {
    let source = include_str!("../examples/block_arena.ceru");
    assert_eq!(compare(source, 120).unwrap(), "0\n1\n2\n");
    let stop = compare(source, 119).unwrap_err();
    let failure = stop.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.output(), "");
    assert_eq!(
        &source[failure.span.start()..failure.span.end()],
        "array_reserve(blocks, 3)"
    );
}

#[test]
fn bitset_uses_the_high_bit_and_checks_the_requested_size_before_indexing() {
    let source = r#"import "std:collections::bitset" as bits;
        fn main() -> void {
            mut words: [u64] = array_copy([0u64, 0u64]);
            for (bit: i64 in [63, 64, 63, 65, -1]) {
                bits::Edit::Ready { index: i, value: word, changed: first } =
                    bits::plan_insert(borrow words, 65, bit) else { print(bit); continue; };
                words[i] = word;
                print((i, word, first));
            }
            print(bits::plan_remove(borrow words, 65, 63));
            print(bits::contains(borrow words[0..1], 65, 0));
            print(words);
        }"#;
    assert_eq!(
        compare(source, 16).unwrap(),
        concat!(
            "(0, 9223372036854775808, true)\n(1, 1, true)\n",
            "(0, 9223372036854775808, false)\n65\n-1\n",
            "Ready{index: 0, value: 0, changed: true}\nNone{}\n[9223372036854775808, 1]\n",
        )
    );
}

#[test]
fn symbol_index_matches_generated_programs() {
    success(
        include_str!("../examples/symbol_index.ceru"),
        include_str!("fixtures/dynamic-arrays/symbol-index.stdout"),
    );
    success(
        include_str!("fixtures/dynamic-arrays/hash-records.ceru"),
        include_str!("fixtures/dynamic-arrays/hash-records.stdout"),
    );

    // All keys start in slot 5 of 6. After comparing 0 with 3, probing wraps
    // to slot 0. The equal-parity pair (2, 0) reaches the failing division.
    let source = r#"import "std:collections::hash" as hash;
        fn bucket(n:i64)->u64 { print(n); return 5u64; }
        fn equal(a:i64,b:i64)->bool {
            if a == b { return true; }
            print((a,b));
            return a % 2 == b % 2 && 12 / a == 12 / b;
        }
        rows: = [3,2,0,6];
        set: = hash::try_collect(borrow rows, hash::keys(fn bucket, fn equal), 3);"#;
    let error = compare(source, 72).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "3\n2\n(3, 2)\n0\n(3, 0)\n(2, 0)\n");
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(&source[stop.span.start()..stop.span.end()], "12 / b");
}

#[test]
fn inventory_map_matches_generated_programs() {
    let stock = include_str!("../examples/inventory_map.ceru");
    success(
        stock,
        include_str!("fixtures/dynamic-arrays/inventory-map.stdout"),
    );
    success(&stock.replace("collect(3)", "collect(2)"), "Full{}\n");
    failure(stock, 0, "allocation-limit-exceeded", "");
    success(
        include_str!("fixtures/dynamic-arrays/map-edits.ceru"),
        include_str!("fixtures/dynamic-arrays/map-edits.stdout"),
    );
}

#[test]
fn parcel_weights_compare_the_loop_and_both_ways_to_pass_a_row() {
    let source = include_str!("../examples/parcel_weights.ceru");
    let (loop_only, _) = source.split_once("weights: = transform::map_rows").unwrap();
    // The loop reads all eight input weights without allocating a result array.
    assert_eq!(compare(loop_only, 64).unwrap(), "1650\n");
    let error = compare(loop_only, 63).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(
        &loop_only[stop.span.start()..stop.span.end()],
        "array_copy([250, 250])"
    );

    // Both maps reserve 24 bytes. Returning the results needs another 24,
    // while passing the largest parcel by value takes 32 during the call.
    let owned = source
        .replace("map_rows(", "map(")
        .replace("borrow parcel: Parcel", "parcel: Parcel");
    let module = include_str!("../src/standard/collections_transform.ceru");
    for (program, limit, site) in [
        (source, 112, "results"),
        (owned.as_str(), 120, "items[index]"),
    ] {
        assert_eq!(
            compare(program, limit).unwrap(),
            "1650\n[500, 550, 500]\n1650\n"
        );
        let error = compare(program, limit - 1).unwrap_err();
        let stop = error.runtime_failure().unwrap();
        assert_eq!(error.output(), "1650\n");
        assert_eq!(stop.code.name(), "allocation-limit-exceeded");
        assert_eq!(stop.span.source_id().index(), 2);
        assert_eq!(&module[stop.span.start()..stop.span.end()], site);
    }
}

#[test]
fn parcel_rows_borrow_the_weights_while_a_value_step_copies_the_largest_row() {
    let source = include_str!("../examples/parcel_columns.ceru");
    let expected = "1650\nOk{value: 1650}\nErr{error: {left_len: 3, right_len: 2}}\n";
    // The five input weights occupy 40 bytes. The callback can borrow each row.
    assert_eq!(compare(source, 40).unwrap(), expected);
    let error = compare(source, 39).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(
        stop.span.start(),
        source.rfind("array_copy([250, 250])").unwrap()
    );

    // With a value parameter the two longest rows each need 16 bytes, one at a time.
    let owned = source
        .replace("fold_rows(", "fold(")
        .replace("borrow batch: Batch", "batch: Batch");
    assert_eq!(compare(&owned, 56).unwrap(), expected);
    let error = compare(&owned, 55).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    let module = include_str!("../src/standard/collections_transform.ceru");
    assert_eq!(error.output(), "");
    assert_eq!(stop.code.name(), "allocation-limit-exceeded");
    assert_eq!(stop.span.source_id().index(), 2);
    assert_eq!(&module[stop.span.start()..stop.span.end()], "items[index]");
}

#[test]
fn try_folds_keep_the_first_error_and_only_copy_owned_rows() {
    let shape = include_str!("../examples/shape_product.ceru");
    assert_eq!(
        compare(shape, 0).unwrap(),
        include_str!("fixtures/dynamic-arrays/shape-product.stdout")
    );

    let layers = include_str!("../examples/layer_chain.ceru");
    let expected = include_str!("fixtures/dynamic-arrays/layer-chain.stdout");
    let owned = layers
        .replace("try_fold_rows(", "try_fold(")
        .replace("borrow layer: Layer", "layer: Layer");
    let module = include_str!("../src/standard/collections_transform.ceru");
    // 27 f64s in the input. By value the largest step copies 9 more.
    for (source, limit, file, location, text) in [
        (
            layers,
            216,
            1,
            layers,
            "array_repeat::<f64>(0.0, 3 * 1 + 1)",
        ),
        (owned.as_str(), 288, 2, module, "items[index]"),
    ] {
        assert_eq!(compare(source, limit).unwrap(), expected);
        let failure = compare(source, limit - 1).unwrap_err();
        let stop = failure.runtime_failure().unwrap();
        assert_eq!(stop.code.name(), "allocation-limit-exceeded");
        assert_eq!(failure.output(), "");
        assert_eq!(stop.span.source_id().index(), file);
        assert_eq!(&location[stop.span.start()..stop.span.end()], text);
    }
}

#[test]
fn a_returned_error_skips_the_zero_divisor_but_a_later_call_stops_on_it() {
    let source = r#"import "std:collections::transform" as t;
        import "std:result" as r;
        type Row { divisor: i64 }
        type Check = r::Result<i64, i64>;
        fn step(total: i64, borrow row: Row) -> Check {
            print(row.divisor);
            if row.divisor < 0 { return Check::Err { error: total }; }
            return Check::Ok { value: total + 8 / row.divisor };
        }
        rows: = [Row { divisor: 2 }, Row { divisor: -1 }, Row { divisor: 0 }];
        print(t::try_fold_rows(borrow rows, 1, fn step));
        print(t::try_fold_rows(borrow rows[2 .. 3], 10, fn step));
        print(99);"#;
    let error = compare(source, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(error.output(), "2\n-1\nErr{error: 5}\n0\n");
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "8 / row.divisor"
    );
}

#[test]
fn zip_fold_accumulates_floating_point_products_from_left_to_right() {
    // The 1 is lost when added to 10^16. Cancelling the large terms first would give 1.
    let source = r#"import "std:collections::transform" as t;
        fn add_product(sum: f64, x: f64, y: f64) -> f64 { return sum + x * y; }
        x: = [1.0, 10000000000000000.0, -10000000000000000.0];
        y: = [1.0, 1.0, 1.0];
        print(t::try_zip_fold(borrow x, borrow y, 0.0, fn add_product));
        a: = [1.5, -2.0, 3.0];
        b: = [4.0, 5.0, 0.5];
        print(t::try_zip_fold(borrow a, borrow b, 0.0, fn add_product));"#;
    assert_eq!(
        compare(source, 0).unwrap(),
        "Ok{value: 0}\nOk{value: -2.5}\n"
    );
}

#[test]
fn zip_fold_reports_unequal_lengths_then_stops_only_at_the_failing_pair() {
    let source = r#"import "std:collections::transform" as t;
        fn add(n: i64, a: i64, b: i64) -> i64 {
            print((n, a, b));
            return n + a / b;
        }
        left: = [6, 4, 9];
        right: = [2, 0, 3];
        print(t::try_zip_fold(borrow left[0 .. 2], borrow right, 1, fn add));
        print(t::try_zip_fold(borrow left[0 .. 0], borrow right[3 .. 3], 1, fn add));
        print(t::try_zip_fold(borrow left, borrow right, 1, fn add));
        print(99);"#;
    let error = compare(source, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(
        error.output(),
        "Err{error: {left_len: 2, right_len: 3}}\nOk{value: 1}\n(1, 6, 2)\n(4, 4, 0)\n"
    );
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(stop.span.source_id().index(), 1);
    assert_eq!(&source[stop.span.start()..stop.span.end()], "a / b");
}

#[test]
fn parcel_limits_match_generated_programs() {
    let source = include_str!("../examples/parcel_limits.ceru");
    assert_eq!(
        compare(source, 48).unwrap(),
        "[550, 700, 550]\ntrue\nfalse\n"
    );

    // Only filter reaches zero. Each printed argument records one predicate call.
    let source = r#"import "std:collections::transform" as t;
        fn over(n: i64) -> bool { print(n); return 6 / n > 1; }
        data: = [6, 3, 6, 0, 1];
        print(t::any(borrow data, fn over));
        print(t::all(borrow data[1 .. 5], fn over));
        print(t::filter(borrow data, fn over));"#;
    failure(
        source,
        48,
        "division-by-zero",
        "6\n3\ntrue\n3\n6\nfalse\n6\n3\n6\n0\n",
    );
}

#[test]
fn repeat_requires_explicit_types_and_rejects_invalid_calls() {
    for source in [
        "array_repeat::<i64>(1,2);",
        "print(array_repeat(1,2));",
        "print(array_repeat::<i64>());",
        "print(array_repeat::<i64>(1));",
        "print(array_repeat::<i64>(1,2,3));",
        "print(array_repeat::<i64,u64>(1,2));",
        "print(array_repeat::<2>(1,2));",
        "print(array_repeat::<bool>(1,2));",
        "n:u64=2;print(array_repeat::<i64>(1,n));",
        "const X:[i64]=array_repeat::<i64>(1,0);",
        "fn array_repeat()->i64{return 1;}",
    ] {
        assert!(compile_to_ir(source).is_err(), "{source}");
    }
}

#[test]
fn repeat_examples_match_all_routes() {
    success(
        include_str!("../examples/dynamic_arrays/repeat.ceru"),
        include_str!("fixtures/dynamic-arrays/repeat.stdout"),
    );
    success(
        include_str!("../examples/dynamic_arrays/repeat_empty.ceru"),
        include_str!("fixtures/dynamic-arrays/repeat-empty.stdout"),
    );
}
#[test]
fn repeat_defaults_const_lengths_short_circuit_and_recursion() {
    success(
        r#"
        const N:i64=2;
        fn repeat_fixed<T,const L:i64>(v:[T;L])->[[T;L]]{
            return array_repeat::<[T;L]>(v,2);
        }
        type P{tag:bool,items:[i64]=array_repeat::<i64>(9,2)}
        p:P=P{tag:true};print(p.items);
        print(repeat_fixed::<i64,N>([1,2]));
        print(false && array_len(array_repeat::<i64>(1,-1))==0);
    "#,
        "[9, 9]\n[[1, 2], [1, 2]]\nfalse\n",
    );
    for source in [
        "fn f()->i64{return array_repeat::<i64>(f(),1)[0];}print(f());",
        "fn f()->i64{return array_repeat::<i64>(1,f())[0];}print(f());",
    ] {
        compile_to_ir(source).unwrap();
    }
}

#[test]
fn repeat_generation_exposes_allocation_copy_loop_and_release() {
    let p = compile_to_ir(include_str!("fixtures/dynamic-arrays/repeat.ceru")).unwrap();
    assert_eq!(
        ir::text::emit(&p),
        include_str!("fixtures/dynamic-arrays/repeat.ceir")
    );
    assert_eq!(
        bytecode::format_program(&bytecode::lower(&p).unwrap()),
        include_str!("fixtures/dynamic-arrays/repeat.cebc")
    );
    let mir = cerune_lang::mir::lower(&p).unwrap();
    cerune_lang::mir::validate(&mir).unwrap();
    for target in [
        cerune_lang::codegen::x86_64::Target::X86_64UnknownLinuxGnu,
        cerune_lang::codegen::x86_64::Target::X86_64PcWindowsMsvc,
    ] {
        let lir = cerune_lang::codegen::x86_64::lower_mir(&mir, target).unwrap();
        cerune_lang::codegen::x86_64::lir::validate(&lir).unwrap();
    }
}

#[test]
fn floating_point_rounding_survives_owned_array_storage_across_routes() {
    success(
        include_str!("../examples/float_rounding.ceru"),
        "0\n0\n0\n0\n-0\n-0\ntrue\ntrue\n",
    );
}

#[test]
fn append_grows_an_empty_array_and_preserves_saved_values() {
    success(
        include_str!("../examples/dynamic_arrays/append.ceru"),
        "[18]\n[19, 21]\n",
    );
    success(
        r#"
        fn append<T>(a:[T], v:T)->[T] {return array_append(a,v);}
        mut x:[string]=array_copy([concat("日","本")]);
        mut result:[[string]]=append::<[string]>(array_copy([x]),x);
        x[0]="orig";
        result[0][0]="first";
        print(result[1][0]);print(x[0]);print(result[0][0]);
        print(array_append([1u8],255));"#,
        "日本\norig\nfirst\n[1, 255]\n",
    );
}
#[test]
fn append_evaluates_operands_before_allocation_and_preserves_failure_origin() {
    let source = r#"fn values()->[i64]{print(1);return array_copy([5]);}
        fn item()->i64{print(2);return 7;}
        print(array_append(values(),item()));"#;
    assert_eq!(compare(source, 24).unwrap(), "1\n2\n[5, 7]\n");
    let failure = compare(source, 23).unwrap_err();
    assert_eq!(failure.output(), "1\n2\n");
    assert_eq!(
        failure.runtime_failure().unwrap().code.name(),
        "allocation-limit-exceeded"
    );
    let span = failure.origin().unwrap().span;
    assert_eq!(
        &source[span.start()..span.end()],
        "array_append(values(),item())"
    );
    let item_failure = r#"fn item()->i64{print(3);return 2/0;}
        print(array_append([1],item()));"#;
    let failure = compare(item_failure, 0).unwrap_err();
    assert_eq!(failure.output(), "3\n");
    assert_eq!(
        failure.runtime_failure().unwrap().code.name(),
        "division-by-zero"
    );
    let span = failure.origin().unwrap().span;
    assert_eq!(&item_failure[span.start()..span.end()], "2/0");
}

#[test]
fn append_to_borrowed_ranges_allocates_only_the_result_and_its_nested_copies() {
    let numbers = r#"
        fn item() -> i64 { print("item"); return 40; }
        fn extend(borrow values: [i64]) -> [i64] {
            return array_append(values, item());
        }
        fn tail(borrow values: [i64]) -> [i64] {
            return extend(borrow values[1 .. array_len(values)]);
        }
        mut data: = array_copy([90, 10, 20, 30, 99]);
        print(extend(borrow data[5 .. 5]));
        saved: = tail(borrow data[1 .. 4]);
        data[2] = 7;
        print(saved);
        print(data);"#;
    let nested = r#"
        fn repeat_first<T>(borrow rows: [T]) -> [T] {
            return array_append(rows, rows[0]);
        }
        mut rows: = [array_copy([1]), array_copy([2, 3]), array_copy([4])];
        mut result: = repeat_first::<[i64]>(borrow rows[1 .. 2]);
        rows[1][0] = 8;
        result[1][1] = 9;
        print(rows);
        print(result);"#;
    for (source, limit, expected, prior, site) in [
        // Five source values survive while the three result values are allocated.
        (
            numbers,
            (5 + 3) * 8,
            "item\n[40]\nitem\n[20, 30, 40]\n[90, 10, 7, 30, 99]\n",
            "item\n[40]\nitem\n",
            "array_append(values, item())",
        ),
        // The four source values stay live. Each result row owns a slot and two values.
        (
            nested,
            4 * 8 + 2 * (16 + 2 * 8),
            "[[1], [8, 3], [4]]\n[[2, 3], [2, 9]]\n",
            "",
            "array_append(rows, rows[0])",
        ),
    ] {
        assert_eq!(compare(source, limit).unwrap(), expected);
        let stop = compare(source, limit - 1).unwrap_err();
        let failure = stop.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), "allocation-limit-exceeded");
        assert_eq!(stop.output(), prior);
        assert_eq!(&source[failure.span.start()..failure.span.end()], site);
    }
}

#[test]
fn append_rejects_wrong_types_arity_and_unused_results() {
    for source in [
        "print(array_append(1,2));",
        "print(array_append([1],true));",
        "print(array_append([1]));",
        "print(array_append([1],2,3));",
        "array_append([1],2);",
        "fn array_append()->i64{return 1;}",
        "const X:[i64]=array_append([1],2);",
    ] {
        assert!(compile_to_ir(source).is_err(), "{source}");
    }
}

#[test]
fn a_failed_second_choice_releases_the_first_array_before_the_next_call() {
    let source = r#"import "std:result" as r;
fn fetch(i:i64) -> r::Result<[u8],i64> {
    print(i);
    return r::Result::<[u8],i64>::Ok{value:array_copy([u8(i),9u8])};
}
fn sum(skip:bool) -> r::Result<i64,i64> {
    mut a:[u8]=fetch(1)?;
    b:[u8]=if skip { r::Result::<[u8],i64>::Err{error:55} } else { fetch(2) }?;
    a[1]=55;
    return r::Result::<i64,i64>::Ok{value:i64(a[1])+i64(b[1])};
}
print(sum(true));
print(sum(false));"#;
    let expected = "1\nErr{error: 55}\n1\n2\nOk{value: 64}\n";
    // Two arrays, each with a subject, a pattern binding and a local copy.
    assert_eq!(compare(source, 96).unwrap(), expected);
    let error = compare(source, 95).unwrap_err();
    assert_eq!(error.output(), "1\nErr{error: 55}\n1\n2\n");
    assert_eq!(
        error.runtime_failure().unwrap().code.name(),
        "allocation-limit-exceeded"
    );
    assert_eq!(
        error.origin().unwrap().span.start(),
        source.rfind('?').unwrap()
    );
}

#[test]
fn protected_arithmetic_checks_the_operands_once_before_the_next_call() {
    let source = r#"import "std:runtime" as rt;
fn trace(n:i64)->i64 { print(n); return n; }
fn calculate(left:i64, right:i64)->i64 {
    values:[i64] = array_copy([left, right]);
    return trace(values[0]) * trace(values[1]) + trace(1);
}
min:i64 = -9223372036854775808;
print(rt::attempt::<i64>(calculate(min,0)));
print(rt::attempt::<i64>(calculate(3,-1)));
match rt::attempt::<i64>(calculate(min,-1)) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(calculate(min,-1));"#;
    let error = compare(source, 16).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "integer-overflow");
    assert_eq!(
        &source[stop.span.start()..stop.span.end()],
        "trace(values[0]) * trace(values[1])"
    );
    let min = i64::MIN;
    assert_eq!(
        error.output(),
        format!(
            "{min}\n0\n1\nOk{{value: 1}}\n3\n-1\n1\nOk{{value: -2}}\n{min}\n-1\ninteger-overflow\n{}\n{}\n{}\n{}\n{min}\n-1\n",
            stop.node_id.0,
            stop.span.source_id().index(),
            stop.span.start(),
            stop.span.end()
        )
    );
}

#[test]
fn protected_arithmetic_checks_shift_counts_before_left_shift_overflow() {
    let source = r#"import "std:runtime" as rt;
fn show<T>(r:rt::result::Result<T,rt::Stop>)->void {
    match r {
        rt::result::Result::<T,rt::Stop>::Ok {value:n} => { print(n); },
        rt::result::Result::<T,rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
values:[i8] = array_copy([-128i8,127i8,-1i8,0i8,1i8,7i8,8i8]);
show::<i8>(rt::attempt::<i8>(values[2] << values[5]));
show::<i8>(rt::attempt::<i8>(values[4] << values[5]));
show::<i8>(rt::attempt::<i8>(values[0] << values[6]));
show::<i8>(rt::attempt::<i8>(values[0] >> values[2]));
show::<i8>(rt::attempt::<i8>(values[0] >> values[5]));
show::<i8>(rt::attempt::<i8>(values[0] - values[4]));
show::<i8>(rt::attempt::<i8>(values[1] - values[2]));
show::<i8>(rt::attempt::<i8>(values[0] + values[2]));
show::<i8>(rt::attempt::<i8>((~values[0] & values[1]) ^ values[1]));
show::<u64>(rt::attempt::<u64>(0u64 - 1));
show::<u64>(rt::attempt::<u64>(1u64 << 63));
show::<u64>(rt::attempt::<u64>(1u64 << 18446744073709551615u64));
show::<u64>(rt::attempt::<u64>(18446744073709551615u64 * 2));
show::<f64>(rt::attempt::<f64>((1.5 + 2.0) * 3.0 - 0.5));"#;
    assert_eq!(
        compare(source, 7 * 8).unwrap(),
        concat!(
            "-128\ninteger-overflow\ninvalid-shift-count\ninvalid-shift-count\n-1\n",
            "integer-overflow\ninteger-overflow\ninteger-overflow\n0\ninteger-overflow\n",
            "9223372036854775808\ninvalid-shift-count\ninteger-overflow\n10\n",
        )
    );
}

#[test]
fn protected_float_conversions_check_width_rounding_and_nonfinite_inputs() {
    let source = r#"import "std:runtime" as rt;
fn show<T>(r:rt::result::Result<T,rt::Stop>)->void {
    match r {
        rt::result::Result::<T,rt::Stop>::Ok {value:n} => { print(n); },
        rt::result::Result::<T,rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
values:[f64] = array_copy([-0.0, 0.0 / 0.0, 1.0 / 0.0, -128.5, 127.5, 0.5]);
show::<i8>(rt::attempt::<i8>(i8(values[0])));
show::<i8>(rt::attempt::<i8>(i8(values[1])));
show::<f32>(rt::attempt::<f32>(f32(values[1])));
show::<i64>(rt::attempt::<i64>(trunc<i64>(values[2])));
show::<i8>(rt::attempt::<i8>(saturating_trunc<i8>(values[2])));
show::<i8>(rt::attempt::<i8>(round_ties_even<i8>(values[3])));
show::<i8>(rt::attempt::<i8>(round<i8>(values[3])));
show::<i8>(rt::attempt::<i8>(round_ties_even<i8>(values[4])));
show::<i8>(rt::attempt::<i8>(floor<i8>(values[4])));
show::<i8>(rt::attempt::<i8>(ceil<i8>(values[4])));
show::<f32>(rt::attempt::<f32>(f32(values[5])));
show::<i8>(rt::attempt::<i8>(i8(values[5])));
show::<f32>(rt::attempt::<f32>(f32(16777217)));
show::<f64>(rt::attempt::<f64>(f64(18446744073709551615u64)));
show::<u64>(rt::attempt::<u64>(u64(18446744073709551616.0)));"#;
    assert_eq!(
        compare(source, 48).unwrap(),
        concat!(
            "conversion-negative-zero\nconversion-not-finite\nconversion-nan\n",
            "conversion-not-finite\n127\n-128\nconversion-out-of-range\n",
            "conversion-out-of-range\n127\nconversion-out-of-range\n0.5\n",
            "conversion-inexact\nconversion-inexact\nconversion-inexact\nconversion-out-of-range\n",
        )
    );
}

#[test]
fn protected_float_conversions_keep_the_first_site_across_numeric_calls() {
    let source = r#"import "std:runtime" as rt;
fn narrow(n:f64)->f32 { print("narrow"); return f32(n); }
fn read(i:i64)->i64 {
    a:[f64] = array_copy([1.0, 0.1]);
    return i64(narrow(a[i]));
}
print(rt::attempt::<i64>(read(0)));
match rt::attempt::<i64>(read(1)) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(read(1));"#;
    let error = compare(source, 16).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "conversion-inexact");
    assert_eq!(&source[stop.span.start()..stop.span.end()], "f32(n)");
    assert_eq!(
        error.output(),
        format!(
            "narrow\nOk{{value: 1}}\nnarrow\nconversion-inexact\n{}\n{}\n{}\n{}\nnarrow\n",
            stop.node_id.0,
            stop.span.source_id().index(),
            stop.span.start(),
            stop.span.end(),
        )
    );
}

#[test]
fn protected_assignment_checks_each_subscript_before_the_value() {
    let source = include_str!("../examples/runtime_assignment.ceru");
    assert_eq!(
        compare(source, 32).unwrap(),
        "array-index-out-of-bounds\ncolumn\narray-index-out-of-bounds\ncolumn\nvalue\ndivision-by-zero\ncolumn\nvalue\n8\n"
    );
    failure(source, 31, "allocation-limit-exceeded", "");
}

#[test]
fn protected_assignment_preserves_order_and_prior_output_on_an_ordinary_stop() {
    let source = r#"import "std:runtime" as rt;
fn trace(n:i64)->i64 { print(n); return n; }
fn update(i:i64, j:i64)->i64 {
    mut a:[[i64;2];2] = [[1,2],[3,4]];
    a[trace(i)][trace(j)] = trace(7);
    return a[1][0];
}
print(update(1,0));
print(rt::attempt::<i64>(update(1,0)));
match rt::attempt::<i64>(update(1,4294967296)) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(update(1,4294967296));"#;
    let error = compare(source, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "array-index-out-of-bounds");
    assert_eq!(&source[stop.span.start()..stop.span.end()], "[trace(j)]");
    assert_eq!(
        error.output(),
        format!(
            "1\n0\n7\n7\n1\n0\n7\nOk{{value: 7}}\n1\n4294967296\narray-index-out-of-bounds\n{}\n{}\n{}\n{}\n1\n4294967296\n",
            stop.node_id.0,
            stop.span.source_id().index(),
            stop.span.start(),
            stop.span.end(),
        )
    );
}

#[test]
fn protected_booleans_short_circuit_and_resume_after_failure() {
    let source = include_str!("../examples/runtime_boolean.ceru");
    assert_eq!(
        compare(source, 0).unwrap(),
        "false\ntrue\n0\ndivision-by-zero\n3\ntrue\n"
    );
}

#[test]
fn protected_booleans_mix_result_types_and_evaluate_arguments_once() {
    let source = r#"import "std:runtime" as rt;
fn mark(n:i64)->i64 { print(n); return n; }
fn flag(value:bool)->bool { print(value); return !value; }
fn choose(test:bool, n:i64)->i64 { if test { return n; } return 0; }
a:[bool;2]=[false,true];
print(rt::attempt::<bool>(flag(a[mark(1)]) || (mark(2) < mark(3))));
print(rt::attempt::<bool>(flag(false) == flag(true)));
print(rt::attempt::<bool>(false && a[mark(9)]));
print(rt::attempt::<bool>(true || (mark(4) / mark(0) > 3)));
print(rt::attempt::<bool>("日本語" == "日本語"));
print(rt::attempt::<i64>(choose(flag(a[mark(0)]),mark(5))));
print(choose(flag(true),mark(6)));"#;
    assert_eq!(
        compare(source, 0).unwrap(),
        concat!(
            "1\ntrue\n2\n3\nOk{value: true}\nfalse\ntrue\nOk{value: false}\n",
            "Ok{value: false}\nOk{value: true}\nOk{value: true}\n",
            "0\nfalse\n5\nOk{value: 5}\ntrue\n6\n0\n"
        )
    );
}

#[test]
fn protected_booleans_release_temporary_arrays_but_keep_resource_stops() {
    let source = r#"import "std:runtime" as rt;
print(rt::attempt::<bool>(true || array_copy([false])[0]));
print(rt::attempt::<bool>(array_copy([true])[0] == array_copy([true])[0]));
print("done");"#;
    assert_eq!(
        compare(source, 8).unwrap(),
        "Ok{value: true}\nOk{value: true}\ndone\n"
    );
    failure(source, 7, "allocation-limit-exceeded", "Ok{value: true}\n");
}

#[test]
fn protected_booleans_report_the_numeric_callee_before_comparing_the_right_side() {
    let source = r#"import "std:runtime" as rt;
fn divide(d:i64)->i64 { print(d); return 8 / d; }
fn check(d:i64)->bool { return divide(d) < divide(2); }
match rt::attempt::<bool>(check(0)) {
    rt::result::Result::<bool,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<bool,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(check(0));"#;
    let error = compare(source, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(&source[stop.span.start()..stop.span.end()], "8 / d");
    assert_eq!(
        error.output(),
        format!(
            "0\ndivision-by-zero\n{}\n{}\n{}\n{}\n0\n",
            stop.node_id.0,
            stop.span.source_id().index(),
            stop.span.start(),
            stop.span.end()
        )
    );
}

#[test]
fn protected_booleans_propagate_a_slice_failure_before_the_next_argument() {
    let source = r#"import "std:runtime" as rt;
fn read(borrow bits:[bool],i:i64)->bool { print(i); return bits[i]; }
fn later()->i64 { print("later"); return 2; }
fn choose(valid:bool,n:i64)->i64 { if valid { return n; } return 0; }
bits:[bool]=array_copy([true,false,true]);
match rt::attempt::<i64>(choose(read(borrow bits[1 .. 2],1),later())) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(read(borrow bits[1 .. 2],1));"#;
    let error = compare(source, 24).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "array-index-out-of-bounds");
    assert_eq!(&source[stop.span.start()..stop.span.end()], "bits[i]");
    assert_eq!(
        error.output(),
        format!(
            "1\narray-index-out-of-bounds\n{}\n{}\n{}\n{}\n1\n",
            stop.node_id.0,
            stop.span.source_id().index(),
            stop.span.start(),
            stop.span.end()
        )
    );
}

#[test]
fn protected_slices_borrow_fixed_and_dynamic_storage() {
    let source = include_str!("../examples/runtime_slice.ceru");
    assert_eq!(
        compare(source, 0).unwrap(),
        "20\narray-index-out-of-bounds\narray-range-out-of-bounds\n40\n"
    );
    let nested = r#"import "std:runtime" as rt;
fn sum(borrow x:[i64])->i64 {
    mut n:i64 = 0;
    for (v:infer in borrow x) { n = n + v; }
    return n;
}
fn inner(borrow x:[i64], end:i64)->i64 {
    return sum(borrow x[1 .. end]);
}
mut a:[i64]=array_copy([10,20,30,40]);
print(rt::attempt::<i64>(inner(borrow a[1 .. 3],2)));
print(rt::attempt::<i64>(inner(borrow a[1 .. 3],1)));
a[2] = 90;
print(inner(borrow a,3));
print(a);"#;
    assert_eq!(
        compare(nested, 32).unwrap(),
        "Ok{value: 30}\nOk{value: 0}\n110\n[10, 20, 90, 40]\n"
    );
}

#[test]
fn protected_slices_evaluate_bounds_before_the_next_argument() {
    let src = r#"import "std:runtime" as rt;
fn mark(n:i64)->i64 { print(n); return n; }
fn get(borrow y:[i64],i:i64)->i64 { print("get"); return y[i]; }
fn show(r:rt::result::Result<i64,rt::Stop>)->void {
    match r {
        rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
        rt::result::Result::<i64,rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
a:[i64;3] = [10,20,30];
show(rt::attempt::<i64>(get(borrow a[mark(-1) .. mark(3)],mark(1))));
show(rt::attempt::<i64>(get(borrow a[mark(2) .. mark(1)],mark(1))));
show(rt::attempt::<i64>(get(borrow a[mark(1) / mark(0) .. mark(3)],mark(1))));
show(rt::attempt::<i64>(get(borrow a[mark(1) .. mark(3)],mark(9223372036854775807))));
show(rt::attempt::<i64>(get(borrow a[mark(1) .. mark(3)],mark(-1))));
show(rt::attempt::<i64>(get(borrow a[mark(1) .. mark(3)],mark(0)) + a[0]));"#;
    assert_eq!(
        compare(src, 0).unwrap(),
        concat!(
            "-1\n3\narray-range-out-of-bounds\n2\n1\narray-range-out-of-bounds\n1\n0\ndivision-by-zero\n",
            "1\n3\n9223372036854775807\nget\narray-index-out-of-bounds\n1\n3\n-1\nget\narray-index-out-of-bounds\n",
            "1\n3\n0\nget\n30\n"
        )
    );
}

#[test]
fn protected_slices_check_a_loop_range_relative_to_the_received_view() {
    let src = r#"import "std:runtime" as rt;
fn sum(borrow x:[i32], count:i64)->i32 {
    mut total:i32 = 0;
    for (v:infer in borrow x[0 .. count]) { print(v); total = total + v; }
    return total;
}
a:[i32;4] = [10,20,30,40];
print(rt::attempt::<i32>(sum(borrow a[1 .. 3],2)));
match rt::attempt::<i32>(sum(borrow a[1 .. 3],3)) {
    rt::result::Result::<i32,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i32,rt::Stop>::Err {error:e} => { print(e.code); print(e.node_id); },
}
print(sum(borrow a[1 .. 3],3));"#;
    let error = compare(src, 0).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "array-range-out-of-bounds");
    assert_eq!(
        error.output(),
        format!(
            "20\n30\nOk{{value: 50}}\narray-range-out-of-bounds\n{}\n",
            stop.node_id.0
        )
    );
}

#[test]
fn protected_slices_report_the_same_origin_as_the_ordinary_stop() {
    for (end, i, code, excerpt, prior) in [
        (
            3,
            0,
            "array-range-out-of-bounds",
            "borrow x[mark(0) .. mark(end)]",
            "0\n3\n",
        ),
        (2, 2, "array-index-out-of-bounds", "y[i]", "0\n2\n2\n"),
    ] {
        let src = r#"import "std:runtime" as rt;
fn mark(n:i64)->i64 { print(n); return n; }
fn get(borrow y:[i64],i:i64)->i64 { return y[i]; }
fn read(borrow x:[i64], end:i64, i:i64)->i64 {
    return get(borrow x[mark(0) .. mark(end)], mark(i));
}
a:[i64]=array_copy([10,20,30,40]);
match rt::attempt::<i64>(read(borrow a[1 .. 3],END,INDEX)) {
    rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
    rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
        print(e.code); print(e.node_id); print(e.source_id); print(e.byte_start); print(e.byte_end);
    },
}
print(read(borrow a[1 .. 3],END,INDEX));"#
            .replace("END", &end.to_string())
            .replace("INDEX", &i.to_string());
        let error = compare(&src, 32).unwrap_err();
        let stop = error.runtime_failure().unwrap();
        assert_eq!(stop.code.name(), code);
        assert_eq!(&src[stop.span.start()..stop.span.end()], excerpt);
        assert_eq!(
            error.output(),
            format!(
                "{prior}{code}\n{}\n{}\n{}\n{}\n{prior}",
                stop.node_id.0,
                stop.span.source_id().index(),
                stop.span.start(),
                stop.span.end()
            )
        );
    }
}

#[test]
fn protected_index_borrows_existing_storage_and_preserves_the_owner() {
    let source = include_str!("../examples/runtime_index.ceru");
    assert_eq!(
        compare(source, 16).unwrap(),
        "array-index-out-of-bounds\n20\narray-index-out-of-bounds\n[10, 30]\n[10, 20]\n"
    );
    failure(source, 15, "allocation-limit-exceeded", "");
}

#[test]
fn protected_index_releases_temporaries_and_checks_length_after_reserving() {
    let source = r#"import "std:runtime" as rt;
fn show(r:rt::result::Result<i64, rt::Stop>)->void {
    match r {
        rt::result::Result::<i64, rt::Stop>::Ok {value:v} => { print(v); },
        rt::result::Result::<i64, rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
show(rt::attempt::<i64>(array_copy([8,7,6,5])[0] / array_copy([2,3,4,5])[0]));
show(rt::attempt::<i64>(array_copy([1,2,3,4])[4]));
show(rt::attempt::<i64>(array_copy([1,2,3,4])[0]));
show(rt::attempt::<i64>(array_copy([1,2,3,4])[-1]));
mut a:[i64] = array_copy([5]);
array_reserve(a, 3);
print(array_capacity(a));
show(rt::attempt::<i64>(a[1]));
print(array_try_push(a, 6));
show(rt::attempt::<i64>(a[1]));"#;
    assert_eq!(
        compare(source, 32).unwrap(),
        "4\narray-index-out-of-bounds\n1\narray-index-out-of-bounds\n3\narray-index-out-of-bounds\ntrue\n6\n"
    );
}

#[test]
fn protected_index_evaluates_each_subscript_once_and_stops_at_the_first_failure() {
    let source = r#"import "std:runtime" as rt;
fn index(n:i64)->i64 { print(n); return n; }
fn pick(row:[i64;2], i:i64)->i64 { return row[index(i)]; }
fn show(r:rt::result::Result<i64, rt::Stop>)->void {
    match r {
        rt::result::Result::<i64, rt::Stop>::Ok {value:v} => { print(v); },
        rt::result::Result::<i64, rt::Stop>::Err {error:e} => { print(e.code); },
    }
}
rows:[[i64];2] = [array_copy([10,20]),array_copy([30])];
show(rt::attempt::<i64>(rows[index(2)][index(0)]));
show(rt::attempt::<i64>(rows[index(1)][index(4294967296)]));
show(rt::attempt::<i64>(rows[index(0)][index(1)]));
show(rt::attempt::<i64>(pick([7,8], -1)));
show(rt::attempt::<i64>(pick([7,8], 1)));
print(rows);"#;
    assert_eq!(
        compare(source, 24).unwrap(),
        "2\narray-index-out-of-bounds\n1\n4294967296\narray-index-out-of-bounds\n0\n1\n20\n-1\narray-index-out-of-bounds\n1\n8\n[[10, 20], [30]]\n"
    );
}

#[test]
fn borrowed_iteration_uses_only_source_storage_and_indexes_relative_to_start() {
    let source = include_str!("../examples/dynamic_arrays/borrowed_range.ceru");
    assert_eq!(compare(source, 24).unwrap(), "0\n20\n1\n30\n90\n");
    let text = ir::text::emit(&compile_to_ir(source).unwrap());
    assert!(text.contains("$for_in_borrow_"));
    assert!(text.contains("array.check-range"));
    assert!(!text.contains("$for_in_snapshot_"));
    let snapshot = "a:[i64]=array_copy([1,2,3]); print(9); for (x:infer in a) {print(x);}";
    failure(snapshot, 24, "allocation-limit-exceeded", "9\n");
}

#[test]
fn borrowed_ranges_check_both_bounds_before_entering_the_body() {
    let header = "for (x:infer in borrow a[start()..end()])";
    assert_eq!(
        compare(
            "a:[i64;3]=[1,2,3]; for (x:infer in borrow a[1..2]) {print(x);}",
            0
        )
        .unwrap(),
        "2\n"
    );
    for (start, end) in [(-1, 1), (2, 1), (0, 4)] {
        let source = format!(
            "fn start()->i64 {{print(1);return {start};}} fn end()->i64 {{print(2);return {end};}} a:[i64;3]=[1,2,3]; {header} {{ print(x); }} print(9);"
        );
        let error = compare(&source, 0).unwrap_err();
        let cause = error.runtime_failure().unwrap();
        assert_eq!(cause.code.name(), "array-range-out-of-bounds");
        assert_eq!(&source[cause.span.start()..cause.span.end()], header);
        assert_eq!(error.output(), "1\n2\n");
    }
}

#[test]
fn borrowed_iteration_scopes_preserve_owners_elements_and_control_flow() {
    success(
        r#"
        fn first<T>(items:[T], fallback:T)->T {
            for (x:infer in borrow items) {return x;} return fallback;
        }
        fn borrow()->[i64;1] {return [7];}
        mut a:[[i64]]=array_copy([array_copy([1]),array_copy([2])]);
        for (mut row:infer in borrow a) {
            row[0]=9;
            for (other:infer in borrow a) {print(other[0]);break;}
            continue;
        }
        for (x:infer in borrow a[2..2]) {print(99);}
        for (mut a:infer in borrow a) {a[0]=5;}
        a[1][0]=3;
        print(a);
        print(first::<[i64]>(a,array_copy([0])));
        for (x:infer in borrow()) {print(x);}
        borrow:[i64;1]=[8]; for (x:infer in borrow) {print(x);}
        "#,
        "1\n1\n[[1], [3]]\n[1]\n7\n8\n",
    );
}

#[test]
fn borrowed_iteration_rejects_writes_to_the_active_owner() {
    for write in [
        "a=array_copy([2]);",
        "a[0]=2;",
        "for (y:infer in borrow a) {a[0]=2;}",
    ] {
        let source =
            format!("mut a:[i64]=array_copy([1]); for (x:infer in borrow a) {{ {write} }}");
        let error = compile_to_ir(&source).unwrap_err();
        assert!(
            error.message().contains("cannot assign to borrowed array"),
            "{error:?}"
        );
        let span = error.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], "a");
    }
}

#[test]
fn capacity_reads_temporary_once_and_preserves_element_storage() {
    let source = r#"
        fn readings()->[i64] {print("make"); return array_copy([20,30]);}
        fn slots()->i64 { return array_capacity(readings()); }
        print(slots());
        a:[i64]=array_copy_range([7],0,0);
        print(array_capacity(a));
        mut indexed:[[i64];1]=[array_copy([5])];
        print(array_capacity(indexed[0]));
    "#;
    success(source, "make\n2\n0\n1\n");
    let program = compile_to_ir(source).unwrap();
    assert!(ir::text::emit(&program).contains("array.capacity("));
    assert!(
        bytecode::format_program(&bytecode::lower(&program).unwrap()).contains("array.capacity ")
    );
    success(
        "fn slots()->i64 { return array_capacity(array_copy([1])); } print(slots());",
        "1\n",
    );
    for invalid in [
        "array_capacity()",
        "array_capacity([1,2])",
        "array_capacity(1)",
        "array_capacity(array_copy([1]), 2)",
    ] {
        assert!(
            compile_to_ir(&format!("print({invalid});"))
                .unwrap_err()
                .message()
                .contains("array_capacity")
        );
    }
}

#[test]
fn try_push_checks_mutability_and_evaluates_even_when_full() {
    let source = r#"
        fn make()->[i64] {print("item");return array_copy([99]);}
        mut data:[[i64]]=array_copy([array_copy([10])]);
        print(false && array_try_push(data,make()));
        print(array_try_push(data,make()));
        print(data);
    "#;
    success(source, "false\nitem\nfalse\n[[10]]\n");
    let p = compile_to_ir(source).unwrap();
    let text = ir::text::emit(&p);
    assert!(text.contains("array.capacity("));
    assert!(text.contains("array.open-slot"));
    assert!(bytecode::format_program(&bytecode::lower(&p).unwrap()).contains("array.open-slot"));
    for (src, message) in [
        (
            "mut a:[i64]=array_copy([1]); for (x:infer in borrow a) {print(array_try_push(a,2));}",
            "borrowed array",
        ),
        (
            "a:[i64]=array_copy([1]); print(array_try_push(a,2));",
            "immutable",
        ),
        (
            "mut a:[i64;1]=[1]; print(array_try_push(a,2));",
            "dynamic array",
        ),
        ("print(array_try_push(array_copy([1]),2));", "variable"),
        (
            "mut a:[i64]=array_copy([1]); print(array_try_push(a,true));",
            "expected i64",
        ),
        (
            "mut a:[i64]=array_copy([1]); array_try_push(a,2);",
            "must be used",
        ),
    ] {
        assert!(
            compile_to_ir(src).unwrap_err().message().contains(message),
            "{src}"
        );
    }
}

#[test]
fn reserve_retry_charges_only_added_slots_and_preserves_the_source_copy() {
    let src = include_str!("../examples/dynamic_arrays/reserve_retry.ceru");
    assert_eq!(
        compare(src, 32).unwrap(),
        "false\ntrue\n[10, 20]\n3\n[10]\n"
    );
    let error = compare(src, 31).unwrap_err();
    let failure = error.runtime_failure().unwrap();
    assert_eq!(failure.code.name(), "allocation-limit-exceeded");
    assert_eq!(error.output(), "false\n");
    assert_eq!(
        &src[failure.span.start()..failure.span.end()],
        "array_reserve(values, 3)"
    );
    let p = compile_to_ir(src).unwrap();
    assert!(ir::text::emit(&p).contains("array.reserve"));
    assert!(bytecode::format_program(&bytecode::lower(&p).unwrap()).contains("array.reserve"));
}

#[test]
fn reserve_moves_nested_owners_and_handles_empty_arrays_and_smaller_requests() {
    let src = r#"
        fn size(n:i64)->i64 {print(n);return n;}
        mut data:[[string]]=array_copy_range([array_copy(["x"])],0,0);
        array_reserve(data,size(0));
        array_reserve(data,size(2));
        print(array_len(data));
        print(array_try_push(data,array_copy([concat("a","b")])));
        print(array_try_push(data,array_copy(["other"])));
        array_reserve(data,size(1));
        array_reserve(data,size(2));
        array_reserve(data,size(4));
        print(array_capacity(data));
        print(data);
        copy:[[string]]=data;
        data[0][0]="new";
        print(copy[0][0]);
        print(data[0][0]);
    "#;
    success(
        src,
        "0\n2\n0\ntrue\ntrue\n1\n2\n4\n4\n[[\"ab\"], [\"other\"]]\nab\nnew\n",
    );
}
#[test]
fn reserve_checks_requested_size_after_evaluation_and_before_later_statements() {
    for (total, code) in [
        ("-1", "array-length-out-of-range"),
        ("9223372036854775807", "allocation-size-overflow"),
    ] {
        let src = format!(
            "fn n()->i64 {{print(2);return {total};}} mut a:[i64]=array_copy([1]);print(1);array_reserve(a,n());print(3);"
        );
        failure(&src, 24, code, "1\n2\n");
    }
    for (src, message) in [
        ("a:[i64]=array_copy([1]);array_reserve(a,2);", "immutable"),
        ("mut a:[i64;1]=[1];array_reserve(a,2);", "dynamic array"),
        (
            "mut a:[i64]=array_copy([1]);array_reserve(a,true);",
            "expected i64",
        ),
        (
            "mut a:[i64]=array_copy([1]);for (x:infer in borrow a) {array_reserve(a,2);}",
            "borrowed array",
        ),
        ("array_reserve(array_copy([1]),2);", "variable"),
        (
            "mut a:[i64]=array_copy([1]);print(array_reserve(a,2));",
            "void",
        ),
    ] {
        let e = compile_to_ir(src).unwrap_err();
        assert!(e.message().contains(message), "{src}: {e:?}");
    }
}

#[test]
fn borrowed_parameters_read_without_element_storage_and_copy_on_request() {
    let source = include_str!("../examples/dynamic_arrays/borrowed_parameter.ceru");
    assert_eq!(
        compare(source, 48).unwrap(),
        "60\n[10, 20, 30]\n[99, 20, 30]\n"
    );
    failure(source, 24, "allocation-limit-exceeded", "60\n");
    let mixed = "fn show(borrow a:[i64],owned:[i64],borrow b:[i64])->void{print(a[0]+owned[0]+b[0]);}
        fn read(borrow a:[i64],n:i64)->i64{return a[n];}
        fn again(borrow a:[i64])->i64{return read(borrow a,0);}
        mut x:[i64]=array_copy([7]); show(borrow x,x,borrow x); print(again(borrow x)); x[0]=42;print(x[0]);";
    assert_eq!(compare(mixed, 16).unwrap(), "21\n7\n42\n");
    failure(mixed, 15, "allocation-limit-exceeded", "");
}

#[test]
fn borrowed_range_reads_and_copies_only_selected_elements() {
    let source = include_str!("../examples/dynamic_arrays/slice_argument.ceru");
    assert_eq!(compare(source, 40).unwrap(), "50\n[20, 30]\n");
    failure(source, 39, "allocation-limit-exceeded", "50\n");
    let nested = r#"
        fn first(borrow x:[i64])->i64{return x[0];}
        fn show(borrow x:[i64])->void {
            print(array_len(x)); print(first(borrow x[1 .. 2]));
            print(array_copy_range(x, 0, 1));
            for (v:infer in borrow x[1 .. 2]) {print(v);}
        }
        fn length(borrow x:[i64])->i64{return array_len(x);}
        a:[i64]=array_copy([10,20,30,40]);
        show(borrow a[1 .. 3]); print(length(borrow a[4 .. 4]));
    "#;
    assert_eq!(compare(nested, 40).unwrap(), "2\n30\n[20]\n30\n0\n");
}

#[test]
fn indexed_borrow_nests_calls_and_uses_relative_indices() {
    let src = r#"
        type Row { values:[i64] }
        fn mark(i:i64)->i64 { print(i); return i; }
        fn first<T>(borrow x:[T])->T { return x[0]; }
        fn offset(borrow rows:[Row])->i64 {
            return first(borrow rows[mark(0)].values[mark(1)..mark(2)]);
        }
        fn size(borrow x:[i64])->i64 { return array_len(x); }
        rows: = [Row{values:array_copy([0])}, Row{values:array_copy([3,4])}];
        print(offset(borrow rows[1..2]));
        print(size(borrow rows[mark(1)].values[
            first::<i64>(borrow rows[mark(0)].values)..mark(2)]));
        cells: = [array_copy([6,7])];
        print(first::<i64>(borrow cells[mark(0)][1..2]));
        print(false && size(borrow cells[mark(9)]) > 0);
    "#;
    assert_eq!(
        compare(src, 40).unwrap(),
        "0\n1\n2\n4\n1\n0\n2\n2\n0\n7\nfalse\n"
    );
}

#[test]
fn indexed_borrow_in_attempt_returns_the_first_failure_and_releases_the_loan() {
    let src = r#"
        import "std:runtime" as rt;
        type Row { values:[i64] }
        fn mark(i:i64)->i64 { print(i); return i; }
        fn first(borrow x:[i64])->i64 { return x[0]; }
        fn show(r:rt::result::Result<i64,rt::Stop>)->void {
            match r {
                rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
                rt::result::Result::<i64,rt::Stop>::Err {error:e} => { print(e.code); },
            }
        }
        rows: = [Row{values:array_copy([2,3])}];
        show(rt::attempt::<i64>(first(borrow rows[mark(1)].values[0..mark(2)])));
        show(rt::attempt::<i64>(first(borrow rows[mark(0)].values[0..mark(3)])));
        show(rt::attempt::<i64>(first(borrow rows[mark(0)].values[1..2])));
        print(first(borrow rows[0].values));
    "#;
    assert_eq!(
        compare(src, 16).unwrap(),
        "1\narray-index-out-of-bounds\n0\n3\narray-range-out-of-bounds\n0\n3\n2\n"
    );
}

#[test]
fn indexed_borrow_reads_the_original_array_once() {
    let source = include_str!("../examples/dynamic_arrays/indexed_slice.ceru");
    let hir = ir::text::emit(&compile_to_ir(source).unwrap());
    assert!(!hir.contains("array.borrowed-length"));
    assert_eq!(hir.matches("call %index@").count(), 1);
    assert_eq!(hir.matches("array.allocate-elements").count(), 1);
    assert_eq!(compare(source, 16).unwrap(), "7\n2\n2\n");
    let copy = source.replace(
        "print(count(borrow rows[index()].values));",
        "selected: = rows[index()].values; print(count(borrow selected));",
    );
    failure(&copy, 31, "allocation-limit-exceeded", "7\n");
    assert_eq!(compare(&copy, 32).unwrap(), "7\n2\n2\n");
}

#[test]
fn indexed_borrow_preserves_evaluation_order_and_stops_at_the_first_error() {
    let prefix = "type Row { values:[i64] }
        fn mark(n:i64)->i64{print(n);return n;}
        fn pair(i:i64,borrow a:[i64],borrow b:[i64],j:i64)->i64{return a[0]+b[0];}
        fn show(borrow a:[i64])->void{print(array_len(a));}
        mut rows: = array_copy([Row{values:array_copy([2,3])}]);";
    let call = "print(pair(mark(8), borrow rows[mark(0)].values[mark(1) .. mark(2)],
        borrow rows[mark(0)].values, mark(9)));";
    let src = format!(
        "{prefix}{call}
        show(borrow rows[mark(0)].values[2 .. 2]);
        for (v:infer in borrow rows[mark(0)].values) {{print(v);}}
        array_reserve(rows, 2);"
    );
    success(&src, "8\n0\n1\n2\n0\n9\n5\n0\n0\n0\n2\n3\n");
    for (bad, code, printed, excerpt) in [
        (
            call.replacen("mark(0)", "mark(-1)", 1),
            "array-index-out-of-bounds",
            "8\n-1\n",
            "rows[mark(-1)]",
        ),
        (
            call.replace("mark(2)", "mark(3)"),
            "array-range-out-of-bounds",
            "8\n0\n1\n3\n",
            "borrow rows[mark(0)].values[mark(1) .. mark(3)]",
        ),
    ] {
        let bad = format!("{prefix}{bad}");
        let stop = compare(&bad, 48).unwrap_err();
        let error = stop.runtime_failure().unwrap();
        assert_eq!(error.code.name(), code);
        assert_eq!(stop.output(), printed);
        assert_eq!(&bad[error.span.start()..error.span.end()], excerpt);
    }
}

#[test]
fn borrowed_range_checks_relative_bounds_before_later_effects() {
    let base = "fn bound(i:i64)->i64{print(i);return i;} fn read(borrow x:[i64],i:i64)->i64{return x[i];} a:[i64]=array_copy([10,20,30]);";
    for (call, code, output, excerpt) in [
        (
            "read(borrow a[bound(2) .. bound(1)],bound(0))",
            "array-range-out-of-bounds",
            "2\n1\n",
            "borrow a[bound(2) .. bound(1)]",
        ),
        (
            "read(borrow a[bound(0) .. bound(1)],bound(1))",
            "array-index-out-of-bounds",
            "0\n1\n1\n",
            "x[i]",
        ),
        (
            "read(borrow a[1 .. 2],9223372036854775807)",
            "array-index-out-of-bounds",
            "",
            "x[i]",
        ),
        (
            "read(borrow a[1 .. 2],-1)",
            "array-index-out-of-bounds",
            "",
            "x[i]",
        ),
    ] {
        let src = format!("{base}print({call});");
        let error = compare(&src, 24).unwrap_err();
        let failure = error.runtime_failure().unwrap();
        assert_eq!(failure.code.name(), code);
        assert_eq!(error.output(), output);
        assert_eq!(&src[failure.span.start()..failure.span.end()], excerpt);
    }
}

#[test]
fn borrowed_fixed_arguments_use_the_original_storage_and_copy_explicitly() {
    let src = include_str!("../examples/dynamic_arrays/fixed_slice_argument.ceru");
    assert_eq!(compare(src, 16).unwrap(), "50\n[20, 30]\n170\n");
    failure(src, 0, "allocation-limit-exceeded", "50\n");
    let src = r#"
        fn at(borrow a:[i64],i:i64)->i64{return a[i];}
        fn sum(borrow a:[i64],borrow b:[i64])->i64{return at(borrow a[1 .. 2],0)+b[0];}
        fn local(a:[i64;4])->i64{return sum(borrow a[1 .. 3],borrow a[0 .. 1]);}
        mut a:[i64;4]=[1,2,3,4];
        for (mut i:i64=0;i<3;i=i+1) {a[2]=i;print(local(a));}
    "#;
    assert_eq!(compare(src, 0).unwrap(), "1\n2\n3\n");
}

#[test]
fn borrowed_fixed_fields_search_only_the_supplied_edges_without_allocating() {
    let source = include_str!("../examples/dynamic_arrays/borrowed_fields.ceru");
    assert_eq!(
        compare(source, 0).unwrap(),
        "Some{value: 1}\nSome{value: 1}\nNone{}\nSome{value: 2}\n"
    );
}

#[test]
fn borrowed_fixed_fields_follow_the_owner_across_repeated_calls() {
    let source = r#"
        type Pair { left: [i64;2], right: [i64;2] }
        type Frame { before: i64, pair: Pair, after: i64 }
        fn show(borrow a:[i64], borrow b:[i64]) -> void {
            print((array_len(a), a[0], array_len(b), b[0], b[1]));
        }
        mut g: = Frame { before: 7, pair: Pair { left: [10,11], right: [20,21] }, after: 8 };
        fixed: [i64;2] = [30,31];
        data: [i64] = array_copy([40,41]);
        for (mut i:i64=0; i<2; i=i+1) {
            show(borrow g.pair.left[1 .. 2], borrow g.pair.right);
            show(borrow fixed[1 .. 2], borrow data);
            print((g.before, g.after));
            g = Frame { ..g, pair: Pair { left: g.pair.right, right: g.pair.left } };
        }
        show(borrow data[1 .. 2], borrow fixed);
    "#;
    // Only data needs heap space. Each call to show reads the current pair of slices.
    assert_eq!(
        compare(source, 16).unwrap(),
        "(1, 11, 2, 20, 21)\n(1, 31, 2, 40, 41)\n(7, 8)\n\
         (1, 21, 2, 10, 11)\n(1, 31, 2, 40, 41)\n(7, 8)\n\
         (1, 41, 2, 30, 31)\n"
    );
}

#[test]
fn borrowed_fixed_ranges_stop_at_the_selected_source_span() {
    let prefix = r#"
        type Pair { left:[i64;2], right:[i64;2] }
        fn show(i:i64)->i64{print(i);return i;}
        fn at(borrow a:[i64],i:i64)->i64{return a[i];}
        a:[i64;3]=[1,2,3];
        g:Pair=Pair{left:[10,11],right:[20,21]};
    "#;
    for (call, code, prior, site) in [
        (
            "at(borrow a[show(1) .. show(4)],show(0))",
            "array-range-out-of-bounds",
            "1\n4\n",
            "borrow a[show(1) .. show(4)]",
        ),
        (
            "at(borrow g.left[show(1) .. show(3)],show(0))",
            "array-range-out-of-bounds",
            "1\n3\n",
            "borrow g.left[show(1) .. show(3)]",
        ),
        (
            "at(borrow a[1 .. 1],show(0))",
            "array-index-out-of-bounds",
            "0\n",
            "a[i]",
        ),
    ] {
        let src = format!("{prefix}print({call});");
        let error = compare(&src, 0).unwrap_err();
        let f = error.runtime_failure().unwrap();
        assert_eq!(f.code.name(), code);
        assert_eq!(error.output(), prior);
        assert_eq!(&src[f.span.start()..f.span.end()], site);
    }
}

#[test]
fn borrowed_fixed_aggregate_elements_keep_their_owners() {
    let source = r#"
        type Reading { values: [i64], label: string }
        fn second(borrow rows:[Reading])->Reading { return rows[0]; }
        fn saved<T>(borrow data:[T])->[T] {return array_copy(data);}
        mut rows:[Reading;2]=[Reading{values:array_copy([1]),label:"first"},Reading{values:array_copy([2,3]),label:concat("日","本")}];
        selected:Reading=second(borrow rows[1 .. 2]);
        labels:[string;2]=[selected.label,"end"];
        print(saved::<string>(borrow labels[0 .. 1]));
        rows[1]=Reading{values:array_copy([9]),label:"new"};
        print(selected.values); print(rows[1].values);
    "#;
    success(source, "[\"日本\"]\n[2, 3]\n[9]\n");
}

#[test]
fn field_slice_uses_existing_storage_for_calls_and_iteration() {
    let example = include_str!("../examples/dynamic_arrays/field_slice.ceru");
    assert_eq!(compare(example, 32).unwrap(), "278\n23\n0\n255\n13\n");
    failure(example, 31, "allocation-limit-exceeded", "");
    let src = r#"
        type Frame { data: [i64] }
        fn first<T>(borrow data: [T]) -> T { return data[0]; }
        fn same(borrow a:[i64],borrow b:[i64])->bool{return a[0]==b[0];}
        mut f:Frame=Frame{data:array_copy([4,5])};
        print(first::<i64>(borrow f.data[1 .. 2]));
        print(same(borrow f.data,borrow f.data[0 .. 1]));
        f=Frame{data:array_copy([9])};
        print(first::<i64>(borrow f.data));
    "#;
    assert_eq!(compare(src, 24).unwrap(), "5\ntrue\n9\n");
}

#[test]
fn field_slice_checks_bounds_before_later_arguments_and_preserves_the_origin() {
    let src = r#"
        type Frame { data:[i64] }
        fn log(n:i64)->i64{print(n);return n;}
        fn get(borrow x:[i64],i:i64)->i64{return x[i];}
        frame:Frame=Frame{data:array_copy([10,20])};
        print(get(borrow frame.data[log(1) .. log(3)],log(0)));
    "#;
    let error = compare(src, 16).unwrap_err();
    let stop = error.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "array-range-out-of-bounds");
    assert_eq!(error.output(), "1\n3\n");
    assert_eq!(
        &src[stop.span.start()..stop.span.end()],
        "borrow frame.data[log(1) .. log(3)]"
    );
}

#[test]
fn field_slice_failure_is_recoverable_inside_attempt() {
    let src = r#"
        import "std:runtime" as rt;
        type Frame { data:[i64] }
        fn get(borrow data:[i64])->i64{return data[0];}
        frame:Frame=Frame{data:array_copy([10,20])};
        match rt::attempt::<i64>(get(borrow frame.data[2 .. 2])) {
            rt::result::Result::<i64,rt::Stop>::Ok {value:v} => { print(v); },
            rt::result::Result::<i64,rt::Stop>::Err {error:e} => { print(e.code); },
        }
        print(get(borrow frame.data));
    "#;
    assert_eq!(compare(src, 16).unwrap(), "array-index-out-of-bounds\n10\n");
}

#[test]
fn standard_byte_search_uses_slice_relative_offsets_and_reads_no_neighbouring_byte() {
    let source = include_str!("../examples/repolarium/search.ceru");
    assert_eq!(
        compare(source, 0).unwrap(),
        "0\n-1\n0\n1\n0\n2\n3\n-1\n-1\n-1\n5\ntrue\nfalse\ntrue\ntrue\ntrue\nfalse\nfalse\nfalse\n"
    );
    let record = r#"
        import "std:bytes" as scan;
        type Record { bytes: [u8] }
        rec: Record = Record { bytes: array_copy([0u8,255u8,0u8,13u8]) };
        nul: [u8;1] = [0u8];
        print(scan::find(borrow rec.bytes[1 .. 2], borrow nul));
        print(scan::find(borrow rec.bytes[1 .. 3], borrow nul));
        print(scan::starts_with(borrow rec.bytes[1 .. 4], borrow rec.bytes[1 .. 3]));
    "#;
    assert_eq!(
        compare(record, 32).unwrap(),
        "None{}\nSome{value: 1}\ntrue\n"
    );
}

#[test]
fn standard_little_endian_fields_match_rust_without_heap_storage() {
    use std::fmt::Write;

    let source = r#"
        import "std:bytes" as b;
        fn scan(borrow field: [u8]) -> void {
            for (mut at: i64 = -1; at <= 8; at = at + 1) {
                for (mut size: i64 = 0; size <= 9; size = size + 1) {
                    print(b::read_le(borrow field, at, size));
                }
            }
        }
        packet: [u8; 10] = [99, 16, 50, 84, 118, 152, 186, 220, 254, 77];
        scan(borrow packet[1..9]);
        print(b::read_le(borrow packet[2..2], 0, 1));
        print(b::read_le(borrow packet, -9223372036854775808, 8));
        print(b::read_le(borrow packet, 9223372036854775807, 8));
        print(b::read_le(borrow packet, 1, -9223372036854775808));
        print(b::read_le(borrow packet, 1, 9223372036854775807));
        print(b::encode_u16_le(4660));
        print(b::encode_u32_le(2309737967));
        print(b::encode_u64_le(18364758544493064720u64));
        full: = b::encode_u64_le(18446744073709551615u64);
        print(b::read_le(borrow full, 0, 8));
    "#;
    let mut expected = String::new();
    let bytes = 0xfedc_ba98_7654_3210u64.to_le_bytes();
    for at in -1i32..=8 {
        for size in 0..=9 {
            if at >= 0 && size > 0 && at + size <= 8 {
                let mut word = [0; 8];
                word[..size as usize].copy_from_slice(&bytes[at as usize..(at + size) as usize]);
                writeln!(expected, "Some{{value: {}}}", u64::from_le_bytes(word)).unwrap();
            } else {
                expected.push_str("None{}\n");
            }
        }
    }
    expected.push_str(&"None{}\n".repeat(5));
    writeln!(expected, "{:?}", 0x1234u16.to_le_bytes()).unwrap();
    writeln!(expected, "{:?}", 0x89ab_cdefu32.to_le_bytes()).unwrap();
    writeln!(expected, "{bytes:?}").unwrap();
    writeln!(expected, "Some{{value: {}}}", u64::MAX).unwrap();
    assert_eq!(compare(source, 0).unwrap(), expected);
}
