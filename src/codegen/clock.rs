//! C11 implementation shared by generated executables.
pub(super) const PREAMBLE: &str =
    "#if !defined(_WIN32) && !defined(_POSIX_C_SOURCE)\n#define _POSIX_C_SOURCE 200809L\n#endif\n";
pub(super) const RUNTIME: &str = include_str!("clock/runtime.c.inc");
pub(super) const ENTRY: &str = include_str!("clock/entry.c.inc");

/// Link the emitted C11 file with one LLVM, QBE or native executable.
pub fn runtime_c(with_trace: bool) -> String {
    if with_trace {
        return super::trace::runtime(true);
    }
    let mut out = String::from(PREAMBLE);
    out.push_str("#include <stdint.h>\n#include <stdio.h>\n");
    out.push_str(RUNTIME);
    out.push_str(
        r#"
extern const uint8_t cerune_clock_v1_settings;
#define CERUNE_CLOCK_OTHER_SETTINGS cerune_clock_v1_settings
extern int cerune_clock_v1_program(int argc, cerune_clock_char **argv);
"#,
    );
    out.push_str(&ENTRY.replace(
        "CERUNE_PROGRAM_ENTRY",
        "cerune_clock_v1_program(argc, argv)",
    ));
    out
}
