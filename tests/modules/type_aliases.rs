use super::{
    Workspace, check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{ast, compile, compile_to_ir, ir, modules};

#[test]
fn names_for_weights_callbacks_and_slices_work_in_saved_programs() {
    let source = include_str!("../../examples/parcel_types.ceru");
    let app = modules::from_source(source).unwrap();
    check_saved(&app, "3\n[550, 700, 550]\n3\n", 8);
    assert_eq!(app.type_aliases().len(), 3);
}

#[test]
fn a_scalar_alias_changes_no_instruction_type_or_node_at_the_same_offsets() {
    let text =
        "type Net = i64;\nfn fee(x: Net) -> Net { return x + 1; }\nx: Net = 500;\nprint(fee(x));";
    let expanded = text
        .replace("type Net = i64;", &" ".repeat("type Net = i64;".len()))
        .replace("Net", "i64");
    let source = compile(text).unwrap();
    assert!(
        matches!(&source.items[0], ast::Item::TypeAlias(d) if d.name == "Net" && d.target.is_named("i64"))
    );
    let program = ir::builder::build(&source).unwrap();
    let expected = ir::text::emit(&compile_to_ir(&expanded).unwrap());
    assert_eq!(ir::text::emit(&program), expected);
    let app = modules::from_source(text).unwrap();
    assert_eq!(ir::text::emit(&app.to_ir().unwrap()), expected);
    check_saved(&app, "501\n", 2);
    let alias = &app.type_aliases()[0];
    assert_eq!(alias.uses.len(), 3);
    for at in &alias.uses {
        assert_eq!(&text[at.start()..at.end()], "Net");
        assert_eq!(at.source_id().index(), 0);
    }
    assert!(
        app.source_manifest()
            .contains(r#""type_aliases":[{"name":"Net","public":false"#)
    );
    assert!(
        !modules::from_source(&expanded)
            .unwrap()
            .source_manifest()
            .contains("type_aliases")
    );
}

#[test]
fn forward_and_nested_aliases_substitute_the_callers_types_once() {
    let text = r#"
        type Swap<A, B> = Pair<B, A>;
        type Pair<L, R> = (L, R);
        type Id<T> = T;
        type Weights = [Mass; N];
        type Mass = i64;
        const N:i64 = 2;
        type Bytes<T> = [T];
        type Octet = u8;
        fn sum(borrow xs: Bytes<Mass>) -> Mass { return xs[0] + xs[1]; }
        fn swap<B, A>(a:A,b:B) -> Swap<A,B> { return (b,a); }
        xs: Weights = [10,20];
        (n,b): Swap<bool, Id<Id<i64>>> = swap::<Mass,bool>(true,sum(borrow xs));
        print(convert<Octet>(n)); print(b);
        print(array_len(array_empty::<Mass>()));
    "#;
    check_saved(&modules::from_source(text).unwrap(), "30\ntrue\n0\n", 8);
}

#[test]
fn record_aliases_share_a_specialization_and_resolve_in_the_defining_file() {
    let w = Workspace::new();
    w.put(
        "lib.ceru",
        r#"
        pub type Bag = Cell<i64>;
        pub type Boxed<T> = Cell<T>;
        pub type Cell<T> { value:T }
        pub fn get<T>(c:Boxed<T>)->T { return c.value; }
        pub fn two()->Bag { return Bag { value:2 }; }
    "#,
    );
    let file = w.put(
        "entry.ceru",
        r#"import "./lib.ceru" as lib;
        type Cell<T> { count:T }
        type Local = lib::Bag;
        x: Local = lib::Bag { value:4 };
        y: lib::Cell<i64> = lib::Boxed::<i64> { value:3 };
        print(lib::get(x) + lib::get(y) + lib::get(lib::two()));
    "#,
    );
    let app = modules::load(&file).unwrap();
    let ir = app.to_ir().unwrap();
    check_output(&ir, "9\n");
    assert_eq!(
        ir.type_definitions
            .iter()
            .filter(|d| d.generic_origin.is_some())
            .count(),
        1
    );
    let bag = &app.type_aliases()[1];
    assert_eq!(bag.definition.name, "Bag");
    assert!(bag.public);
    assert_eq!(bag.definition.name_span.source_id().index(), 2);
    let sites = bag
        .uses
        .iter()
        .map(|s| {
            let (file, _) = app.source_position(*s).unwrap();
            (s.source_id().index(), &file.text()[s.start()..s.end()])
        })
        .collect::<Vec<_>>();
    assert_eq!(
        sites,
        [(1, "lib::Bag"), (1, "lib::Bag"), (2, "Bag"), (2, "Bag")]
    );
}

#[test]
fn an_option_alias_works_in_patterns_constructors_and_question_mark() {
    let app = modules::from_source(
        r#"import "std:option" as opt;
        type Maybe<T> = opt::Option<T>;
        type Count = Maybe<i64>;
        fn inc(x: Count)->Count {
            n:i64 = x?;
            return Count::Some { value: n + 1 };
        }
        fn show(x: Count)->i64 {
            Count::Some { value: n } = inc(x) else { return -1; };
            return n;
        }
        print(show(Count::Some { value:4 }));
        print(show(Maybe::<i64>::None {}));"#,
    )
    .unwrap();
    check_saved(&app, "5\n-1\n", 4);
}

#[test]
fn aliases_keep_conversion_checks_failure_site_and_prior_output() {
    let app=modules::from_source("type Net=i64; fn share(amount:Net,n:Net)->Net {print(amount);return amount / n;} print(share(42,0));").unwrap();
    check_stop(
        &app,
        &app.to_ir().unwrap(),
        "division-by-zero",
        "amount / n",
        "42\n",
    );
    let text = "type Mass = i64; fn Mass(x:Mass)->Mass {return x+1;} print(Mass(1)); print(convert<Mass>(1));";
    check_output(&compile_to_ir(text).unwrap(), "2\n1\n");
}

#[test]
fn an_invoked_reader_stops_at_the_end_of_the_slice_inside_a_longer_array() {
    let app = modules::from_source(
        r#"type Reader = fn(borrow [i64]) -> i64;
        fn second(borrow xs: [i64]) -> i64 {
            print(xs[0]);
            return xs[1];
        }
        read: Reader = fn second;
        data: = [10, 20, 30];
        print(invoke(read, borrow data[1 .. 2]));"#,
    )
    .unwrap();
    check_stop(
        &app,
        &app.to_ir().unwrap(),
        "array-index-out-of-bounds",
        "xs[1]",
        "20\n",
    );
}

#[test]
fn aliases_do_not_publish_private_declarations_or_hide_unknown_types() {
    let w = Workspace::new();
    let entry = w.put(
        "entry.ceru",
        r#"import "./lib.ceru" as lib; x: lib::Mass = 1;"#,
    );
    for (lib, reason) in [
        ("type Mass = i64;", "private type `lib::Mass`"),
        (
            "type Local { grams:i64 } pub type Mass = Local;",
            "private type `Local`",
        ),
        (
            "type Local = i64; pub type Mass = [Local];",
            "private type `Local`",
        ),
        ("pub type Mass = Missing;", "unknown type `Missing`"),
        (
            "pub type Mass = i64; pub type Mass { grams:i64 }",
            "duplicate type `Mass`",
        ),
    ] {
        w.put("lib.ceru", lib);
        let error = modules::load(&entry).unwrap_err();
        assert!(error.diagnostic.message().contains(reason), "{error:?}");
    }
}

#[test]
fn invalid_targets_are_diagnosed_even_when_unused() {
    for (text, reason) in [
        ("type Wrong = infer;", "explicit type"),
        ("type Wrong = fn(infer)->i64;", "explicit type"),
        ("type Wrong = fn([i64])->i64;", "function values require"),
        (
            "type Mass = i64; type Wrong = fn(borrow Mass)->i64;",
            "borrow",
        ),
        ("type Wrong = fn(borrow [i64; 2])->i64;", "borrow"),
        (
            "type Wrong = fn(borrow [[fn(i64)->i64; 2]])->i64;",
            "nested function types",
        ),
        (
            "type Wrong = fn(i64)->fn(i64)->i64;",
            "function values require",
        ),
        (
            "type Predicate<T> = fn(T)->bool; type Wrong = Predicate<[i64;2]>;",
            "function values require",
        ),
        ("type A = [B]; type B = A;", "cyclic type alias"),
        ("type A<T> = A<[T]>;", "cyclic type alias"),
        ("type A<T> = [T]; type X = A;", "requires 1 type arguments"),
        (
            "type A<T> = [T]; type X = A<i64,bool>;",
            "requires 1 type arguments",
        ),
        ("type A<T> = i64;", "unused type parameter"),
        ("type A<T,T> = T;", "conflicting generic parameter"),
        ("type A<T: Integer> = T;", "constraint on the target"),
        (
            "type Cell<T: Integer> { value:T } type X = Cell<string>;",
            "requires Integer, found string",
        ),
        (
            "type Cell<T: Integer> { value:T } type A<T> = Cell<T>; type X = A<bool>;",
            "requires Integer, found bool",
        ),
        (
            "type Cell<T: Integer> { value:T } type X = Cell<(i64,bool)>;",
            "requires Integer, found (i64, bool)",
        ),
        (
            "type Cell<T: Integer> { value:T } type X = Cell<fn((u8,))->bool>;",
            "requires Integer, found fn((u8,)) -> bool",
        ),
        ("const N:i64 = 0; type A = [i64;N];", "greater than zero"),
        ("type i64 = u64;", "reserved"),
        ("type A=i64; fn bad(borrow x:A)->void {}", "borrowed slice"),
        ("type A=i64; x:A=A{value:1};", "constructor requires"),
        ("type A=i64; type B { value:i64 } x:A=B{value:1};", "i64"),
        (
            "type A=string; fn f(x:A)->A {return x;} print(f(1));",
            "expects string",
        ),
    ] {
        let e = compile_to_ir(text).unwrap_err();
        assert!(
            e.message().contains(reason) && e.primary_span().is_some(),
            "{text}: {e:?}"
        );
    }
}

#[test]
fn resolved_record_names_cannot_be_captured_by_an_alias_parameter() {
    let source = "pub type Item { x:i64 }
        type Trap<module_1_Item> = Item;
        x:Trap<bool> = true; print(x);";
    let error = modules::from_source(source).unwrap_err().diagnostic;
    assert!(
        error
            .message()
            .contains("conflicting generic parameter module_1_Item")
    );
    assert_eq!(
        error.primary_span().unwrap().start(),
        source.find("module_1_Item").unwrap()
    );
}

#[test]
fn expansion_is_bounded_before_recursive_or_repeated_substitution() {
    let mut input = String::from("type T0 = i64;\n");
    for i in 0..16 {
        input.push_str(&format!("type T{} = (T{i},T{i});\n", i + 1));
    }
    let e = compile_to_ir(&input).unwrap_err();
    assert!(e.message().contains("compilation budget"), "{e:?}");
    let mut input = String::new();
    for i in 0..20 {
        input.push_str(&format!("type T{i} = T{};\n", i + 1));
    }
    input.push_str("type T20=i64;");
    let e = compile_to_ir(&input).unwrap_err();
    assert!(e.message().contains("active definitions"), "{e:?}");
}

#[test]
fn adding_a_name_does_not_force_unused_single_file_templates_to_run() {
    for template in [
        "fn later<T>(x:T) -> T { return missing(x); }",
        "fn later<T>(x:T) -> T { return missing::<T>(x); }",
        "type Later<T> { value: Missing, tag: T }",
    ] {
        for prefix in ["", "type Mass = i64;"] {
            let source = format!("{prefix} {template} print(1);");
            check_output(&compile_to_ir(&source).unwrap(), "1\n");
            let compiled = modules::from_source(&source).unwrap();
            check_output(&compiled.to_ir().unwrap(), "1\n");
        }
    }
    let bad = "type Mass=i64; fn later<T>(x:T) -> T {return missing(x);} print(later::<Mass>(1));";
    assert!(
        compile_to_ir(bad)
            .unwrap_err()
            .message()
            .contains("missing")
    );
}

#[test]
fn imported_function_values_resolve_the_callers_alias_and_exported_length() {
    let w = Workspace::new();
    w.put(
        "keys.ceru",
        r#"pub type Row<K> { id: K }
        pub const WIDTH: u8 = 2;
        pub fn key<T, const N:i64>(row:T)->i64 { return i64(row.id) + N; }"#,
    );
    let file = w.put(
        "entry.ceru",
        r#"import "keys.ceru" as keys;
        type Header = keys::Row<u64>;
        fn apply<T, K>(f:fn(T)->K, x:T)->K { return invoke(f,x); }
        row: = Header { id: 40 };
        print(apply(fn keys::key::<Header, keys::WIDTH>, row));
        print(keys::key::<keys::Row<u64>, 2>(row));"#,
    );
    let app = modules::load(&file).unwrap();
    let ir = app.to_ir().unwrap();
    check_output(&ir, "42\n42\n");
    let origin = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .find(|o| o.template.ends_with("_key"))
        .unwrap();
    assert_eq!(origin.calls.len(), 2);
    let value = origin.calls.iter().find(|u| u.function_value).unwrap();
    assert_ne!(value.span.source_id(), origin.definition.source_id());
    assert_eq!(
        app.sources.slice(value.span),
        Some("fn keys::key::<Header, keys::WIDTH>")
    );
    let arguments = value
        .argument_spans
        .iter()
        .map(|at| app.sources.slice(*at).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(arguments, ["Header", "keys::WIDTH"]);
}

#[test]
fn imported_callback_aliases_forward_the_record_and_its_slice_without_copying() {
    let w = Workspace::new();
    let manifest = w.put(
        "Cerune.toml",
        r#"schema = 1
[project]
name = "readings"
default-target = "total"
[sources]
roots = ["src"]
[targets.total]
kind = "application"
entry = "src/entry.ceru"
"#,
    );
    w.put(
        "src/keys.ceru",
        r#"pub type Row<T> { id: T, data: [T] }
        pub type Read<T> = fn(borrow Row<T>) -> T;
        pub type Slice<T> = [T];
        pub type Sample<T> = fn(borrow Slice<T>) -> T;
        pub fn key<T>(borrow row: Row<T>) -> T { return row.id; }"#,
    );
    w.put(
        "src/entry.ceru",
        r#"import "keys.ceru" as keys;
        type Header = keys::Row<i64>;
        fn head(borrow xs: [i64]) -> i64 { return xs[0]; }
        fn total(borrow row: Header, f: keys::Read<i64>, g: keys::Sample<i64>) -> i64 {
            return invoke(f, borrow row) + invoke(g, borrow row.data[1 .. 3]);
        }
        fn main() -> void {
            row: = Header { id: 20, data: array_copy([11, 22, 33]) };
            print(total(borrow row, fn keys::key::<i64>, fn head));
            print(keys::key(borrow row));
        }"#,
    );
    let targets = cerune_lang::project::read_targets(&manifest).unwrap();
    let app = targets.load_application(&manifest, &w.0, "total").unwrap();
    check_saved(&app, "42\n20\n", 3);
    let mut ir = app.to_ir().unwrap();
    // Only the three elements in row.data fit in the array heap.
    ir.array_heap_limit = 3 * 8;
    check_output(&ir, "42\n20\n");
    let mut keys = ir
        .function_definitions
        .iter()
        .filter_map(|f| f.generic_origin.as_ref())
        .filter(|o| o.template.ends_with("_key"));
    let origin = keys.next().unwrap();
    assert!(keys.next().is_none());
    assert_eq!(origin.calls.len(), 2);
    let usage = origin.calls.iter().find(|u| u.function_value).unwrap();
    assert_eq!(app.sources.slice(usage.span), Some("fn keys::key::<i64>"));
    assert_eq!(app.sources.slice(usage.argument_spans[0]), Some("i64"));
    assert_ne!(usage.span.source_id(), origin.definition.source_id());
}

#[test]
fn imported_function_values_check_visibility_of_the_target_type_and_length() {
    let w = Workspace::new();
    w.put(
        "keys.ceru",
        r#"type Hidden = u8;
        const WIDTH: i64 = 2;
        fn secret<T>(x:T)->T { return x; }
        pub fn key<T, const N:i64>(x:T)->T { return x; }"#,
    );
    for (reference, site, reason) in [
        ("fn keys::secret::<u8>", "keys::secret", "private function"),
        (
            "fn keys::key::<keys::Hidden, 2>",
            "keys::Hidden",
            "private type",
        ),
        (
            "fn keys::key::<u8, keys::WIDTH>",
            "keys::WIDTH",
            "private constant",
        ),
    ] {
        let entry = w.put(
            "entry.ceru",
            &format!(r#"import "keys.ceru" as keys; f: = {reference};"#),
        );
        let err = modules::load(&entry).unwrap_err();
        let at = err.diagnostic.primary_span().unwrap();
        assert_eq!(err.sources.slice(at), Some(site), "{err:?}");
        assert!(err.diagnostic.message().contains(reason), "{err:?}");
    }
}
