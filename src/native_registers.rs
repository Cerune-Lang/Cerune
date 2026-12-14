//! Select x86-64 instructions once for either output format. Observing reuse
//! keeps the ordinary assembly and a second listing made from the same LIR.
use cerune_lang::{
    codegen::x86_64::{self as native, NativeProgram, ScalarRegister, ir},
    diagnostic::Diagnostic,
};
use serde_json::{Value, json};

const PASS: &str = "x86-64-reuse-loads-v1";
const ASM: &str = "program.reused.origins.s";
const RECORD: &str = "program.reused.json";

pub(crate) fn select(
    lir: &ir::Module,
    annotate: bool,
    trace: bool,
    reuse: bool,
) -> Result<NativeProgram, Diagnostic> {
    if reuse {
        native::build_program_with_register_reuse(lir, annotate, trace)
    } else {
        native::build_program_for_execution(lir, annotate, trace)
    }
}

fn origin(program: &NativeProgram, id: usize) -> Value {
    let entry = &program.origins()[id];
    let source = match entry.source {
        ir::Origin::Synthetic => Value::Null,
        ir::Origin::Source { node_id, span } => json!({
            "node":node_id.0,"file":span.source_id().index(),
            "start":span.start(),"end":span.end()
        }),
    };
    let mir = entry
        .mir
        .map(|m| json!({"block":m.block.0,"instruction":m.instruction.map(|i|i.0)}));
    json!({"id":id,"function":entry.function,"lir_instruction":entry.instruction,"mir":mir,"source":source})
}

pub(crate) fn observe(
    base: &str,
    program: &NativeProgram,
    files: &mut Vec<(&'static str, String)>,
) -> Result<String, String> {
    let mut manifest: Value = serde_json::from_str(base).map_err(|e| e.to_string())?;
    // The selected LIR is the final representation emitted by --lir.
    let steps = manifest["transformations"]
        .as_array_mut()
        .ok_or("missing transformations")?;
    let last = steps
        .last()
        .filter(|step| step["pass"] == "mir-lir-v1")
        .ok_or("missing selected LIR")?;
    let input = last["output"].as_str().ok_or("missing LIR key")?.to_owned();
    steps.push(
        json!({"order":steps.len(),"kind":"optimization","pass":PASS,"input":input,
                      "output":"reused_assembly","record":"register_record","options":{}}),
    );
    manifest["schema"] = json!("cerune-observation-v9");
    manifest["optimization_passes"]
        .as_array_mut()
        .ok_or("missing optimization list")?
        .push(json!(PASS));
    manifest["artifacts"]["reused_assembly"] = json!(ASM);
    manifest["artifacts"]["register_record"] = json!(RECORD);
    manifest["artifact_inputs"]["reused_assembly"] = json!(input);
    manifest["artifact_inputs"]["register_record"] = json!(input);
    let loads = program
        .reused_loads()
        .ok_or("missing register selections")?;
    let rows: Vec<_> = loads
        .iter()
        .map(|pair| {
            let (reg, bits) = match pair.register {
                ScalarRegister::Rax => ("rax", 64),
                ScalarRegister::Xmm0F32 => ("xmm0", 32),
                ScalarRegister::Xmm0F64 => ("xmm0", 64),
            };
            json!({"register":reg,"bits":bits,"offset":pair.offset,
               "store":origin(program,pair.store_origin),"load":origin(program,pair.load_origin)})
        })
        .collect();
    let record = json!({"pass":PASS,"input":input,"output":"reused_assembly","reused_loads":rows});
    let print = |v: &Value| {
        serde_json::to_string_pretty(v)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    };
    files.push((
        ASM,
        program.render_asm().map_err(|e| e.message().to_owned())?,
    ));
    files.push((RECORD, print(&record)?));
    print(&manifest)
}
