use super::{caller, ir::Origin, process::text};
use crate::runtime::clock::Error;
use std::fmt::Write;

pub(super) const IMPORT: &str = r#"  (import "cerune" "clock_monotonic_ns_v1" (func $clock_monotonic_ns_v1 (param i64 i64 i64 i64) (result i64 i32)))
"#;
pub(super) const STATE: &str = r#"  (global $clock.read (mut i32) (i32.const 0))
  (global $clock.previous (mut i64) (i64.const 0))
"#;

pub(super) fn located(origin: Origin, name: &str, out: &mut String) {
    write!(out, "  (func ${name}").unwrap();
    caller::params(out);
    out.push_str(" (result i64) (local $ns i64) (local $status i32)\n");
    caller::fallback(origin, out);
    out.push_str(r#"    (call $clock_monotonic_ns_v1 (local.get $node) (local.get $source) (local.get $start) (local.get $end))
    local.set $status
    local.set $ns
    (if (i32.eqz (local.get $status)) (then
      (if (global.get $clock.read)
        (then
          (if (i64.ge_u (local.get $ns) (global.get $clock.previous)) (then
            (global.set $clock.previous (local.get $ns))
            (return (local.get $ns))))
"#);
    writeln!(
        out,
        "          (local.set $status (i32.const {})))",
        Error::Reversed.status()
    )
    .unwrap();
    out.push_str(
        r#"        (else
          (if (i64.eqz (local.get $ns)) (then
            (global.set $clock.read (i32.const 1))
            (global.set $clock.previous (i64.const 0))
            (return (i64.const 0))))))))
    (drop (call $flush_stdout_v1))
    (block $site
"#,
    );
    for error in [Error::Exhausted, Error::Reversed, Error::OutOfRange] {
        writeln!(
            out,
            "      (if (i32.eq (local.get $status) (i32.const {})) (then",
            error.status()
        )
        .unwrap();
        text(
            &format!("cerune: runtime-v1 code={} node=", error.name()),
            out,
        );
        out.push_str("        br $site))\n");
    }
    text("cerune-clock-abi-v1 invalid reply node=", out);
    out.push_str("    )\n");
    caller::diagnostic(out);
    out.push_str("    unreachable)\n");
}
