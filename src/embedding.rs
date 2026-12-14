use std::{num::NonZeroU32, sync::Arc};

use crate::{
    ExecutionError,
    bytecode::{BytecodeProgram, ReturnType},
    ir, ir_executor,
    mir::{self, ssa},
    mir_executor, ssa_executor, vm,
};

mod scalar;
pub use scalar::{HostType, HostValue};

/// ホストが呼ぶ関数をどの形式で準備するか指定します。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IrRoute {
    Hir,
    Mir,
    Ssa,
    SsaConstFoldV1,
    SsaCopyElimV1,
    SsaSccpV1,
    SsaLicmV1,
}

#[derive(Debug, Clone)]
enum Prepared {
    Bytecode(Arc<BytecodeProgram>),
    Hir(Arc<ir::Program>),
    Mir(Arc<mir::Program>),
    Ssa(Arc<ssa::Program>),
}

/// プログラムとその中の関数番号を一緒に保持し、繰り返し呼び出せます。
#[derive(Debug, Clone)]
pub struct ResolvedFunction {
    program: Prepared,
    function_id: usize,
    parameters: Box<[HostType]>,
    result: Option<HostType>,
    call_limit: Option<NonZeroU32>,
}

impl ResolvedFunction {
    /// 引数の宣言順に型を返します。
    pub fn parameter_types(&self) -> &[HostType] {
        &self.parameters
    }
    /// 戻り値が void の関数では None を返します。
    pub fn return_type(&self) -> Option<HostType> {
        self.result
    }

    pub(crate) fn with_image_limit(mut self, limit: NonZeroU32) -> Self {
        self.call_limit = Some(limit);
        self
    }
    /// Limit saved in an image. Directly prepared functions use the host policy.
    pub fn call_depth_limit(&self) -> Option<NonZeroU32> {
        self.call_limit
    }
}

/// 関数名の解決に失敗した理由です。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FunctionResolutionError {
    NotFound { name: String },
    Ambiguous { name: String, matches: usize },
    UnsupportedParameterType { name: String, index: usize },
    UnsupportedReturnType { name: String },
    UnsupportedFunction { name: String },
    Lowering(Box<mir::Error>),
}

/// 生成済みbytecodeから関数名を解決します。
///
/// 引数には真偽値・整数・浮動小数点数を使えます。戻り値には `void` も指定できます。
///
/// 解決後の`ResolvedFunction`は、同じbytecodeを再コンパイルせずに
/// 繰り返し実行できます。
pub fn resolve_function(
    program: Arc<BytecodeProgram>,
    name: &str,
) -> Result<ResolvedFunction, FunctionResolutionError> {
    let function_id = {
        let mut matches = program
            .functions
            .iter()
            .enumerate()
            .filter(|(_, function)| function.name == name);

        let Some((function_id, _)) = matches.next() else {
            return Err(FunctionResolutionError::NotFound {
                name: name.to_owned(),
            });
        };

        let additional_matches = matches.count();
        if additional_matches != 0 {
            return Err(FunctionResolutionError::Ambiguous {
                name: name.to_owned(),
                matches: additional_matches + 1,
            });
        }

        function_id
    };

    let function = &program.functions[function_id];

    use FunctionResolutionError as E;
    if function.external.is_some() || function.lowering.is_some() {
        return Err(E::UnsupportedFunction { name: name.into() });
    }
    if function.parameter_count > function.slots.len() {
        return Err(E::UnsupportedParameterType {
            name: name.into(),
            index: function.slots.len(),
        });
    }
    let parameters = function.slots[..function.parameter_count]
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            HostType::bytecode(&slot.ty).ok_or_else(|| E::UnsupportedParameterType {
                name: name.into(),
                index,
            })
        })
        .collect::<Result<_, _>>()?;
    let result = match &function.return_type {
        ReturnType::Void => None,
        ReturnType::Value(ty) => Some(
            HostType::bytecode(ty).ok_or_else(|| E::UnsupportedReturnType { name: name.into() })?,
        ),
    };

    Ok(ResolvedFunction {
        program: Prepared::Bytecode(program),
        function_id,
        parameters,
        result,
        call_limit: None,
    })
}

/// 完成した HIR からホスト用の関数を選び、指定した経路で実行する準備を整えます。
/// MIR・SSA の生成、検証、指定された最適化はこの時点で行います。
pub fn resolve_ir_function(
    program: Arc<ir::Program>,
    name: &str,
    route: IrRoute,
) -> Result<ResolvedFunction, FunctionResolutionError> {
    use FunctionResolutionError as E;
    let mut matches = program
        .function_definitions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.name == name);
    let Some((function_id, f)) = matches.next() else {
        return Err(E::NotFound { name: name.into() });
    };
    let additional = matches.count();
    if additional > 0 {
        return Err(E::Ambiguous {
            name: name.into(),
            matches: 1 + additional,
        });
    }
    if f.id.0 != function_id || f.external.is_some() || f.lowering.is_some() {
        return Err(E::UnsupportedFunction { name: name.into() });
    }
    let parameters = f
        .parameters
        .iter()
        .enumerate()
        .map(|(index, p)| {
            HostType::ir(&p.ty)
                .filter(|_| p.borrow.is_none())
                .ok_or_else(|| E::UnsupportedParameterType {
                    name: name.into(),
                    index,
                })
        })
        .collect::<Result<_, _>>()?;
    let result = match &f.return_type {
        ir::ReturnType::Void => None,
        ir::ReturnType::Value(ty) => {
            Some(HostType::ir(ty).ok_or_else(|| E::UnsupportedReturnType { name: name.into() })?)
        }
    };
    let lowering = |e| E::Lowering(Box::new(e));
    let program = match route {
        IrRoute::Hir => Prepared::Hir(program),
        IrRoute::Mir => Prepared::Mir(Arc::new(mir::lower(&program).map_err(lowering)?)),
        route => {
            let mir = mir::lower(&program).map_err(lowering)?;
            let code = ssa::construct(&mir).map_err(lowering)?;
            let pass = match route {
                IrRoute::Ssa => None,
                IrRoute::SsaConstFoldV1 => Some(ssa::Pass::ConstFold),
                IrRoute::SsaCopyElimV1 => Some(ssa::Pass::CopyElim),
                IrRoute::SsaSccpV1 => Some(ssa::Pass::Sccp),
                IrRoute::SsaLicmV1 => Some(ssa::Pass::Licm),
                IrRoute::Hir | IrRoute::Mir => unreachable!("handled above"),
            };
            let selected = match pass {
                Some(p) => p.apply(&code).map_err(lowering)?.into_program(),
                None => code,
            };
            Prepared::Ssa(Arc::new(selected))
        }
    };
    Ok(ResolvedFunction {
        program,
        function_id,
        parameters,
        result,
        call_limit: None,
    })
}

/// 埋め込み関数実行の正常終了結果です。
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionExecution {
    return_value: Option<HostValue>,
    output: String,
}

impl FunctionExecution {
    /// 関数の戻り値を返します。
    pub fn return_value(&self) -> Option<&HostValue> {
        self.return_value.as_ref()
    }

    /// 関数実行中に生成された出力を返します。
    pub fn output(&self) -> &str {
        &self.output
    }
}

/// 埋め込み関数を呼び出せなかった理由です。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FunctionInvocationError {
    InvalidArgumentCount {
        expected: usize,
        actual: usize,
    },
    InvalidArgumentType {
        index: usize,
        expected: HostType,
        actual: HostType,
    },
    UnsupportedReturnValue,
    Execution(ExecutionError),
    Hir(Box<ir_executor::ExecutionError>),
    Mir(Box<mir_executor::ExecutionError>),
    Ssa(Box<ssa_executor::ExecutionError>),
}

impl FunctionInvocationError {
    /// Active source calls and the rejected call when a saved limit is reached.
    pub fn call_failure(&self) -> Option<&crate::runtime::call::Failure> {
        match self {
            Self::Execution(e) => e.vm_error().call_failure(),
            Self::Hir(e) => e.call_failure(),
            Self::Mir(e) => e.call_failure(),
            Self::Ssa(e) => e.call_failure(),
            Self::InvalidArgumentType { .. }
            | Self::InvalidArgumentCount { .. }
            | Self::UnsupportedReturnValue => None,
        }
    }

    /// 停止理由と、処理を止めた式の NodeId・ソース範囲を返します。
    pub fn runtime_failure(&self) -> Option<crate::runtime::RuntimeFailure> {
        match self {
            Self::Execution(e) => e.runtime_failure(),
            Self::Hir(e) => e.runtime_failure(),
            Self::Mir(e) => e.runtime_failure(),
            Self::Ssa(e) => e.runtime_failure(),
            Self::InvalidArgumentType { .. }
            | Self::InvalidArgumentCount { .. }
            | Self::UnsupportedReturnValue => None,
        }
    }

    /// 停止までに出力した文字列を返します。呼出し前の引数エラーでは空です。
    pub fn output(&self) -> &str {
        match self {
            Self::Execution(e) => e.vm_error().output(),
            Self::Hir(e) => e.output(),
            Self::Mir(e) => e.output(),
            Self::Ssa(e) => e.output(),
            Self::InvalidArgumentType { .. }
            | Self::InvalidArgumentCount { .. }
            | Self::UnsupportedReturnValue => "",
        }
    }
}

/// 解決済み関数を、ホスト値の引数で実行します。
///
/// 解決時に選んだ実行器で関数本体を呼び、戻り値とその呼出し中の出力を返します。
pub fn invoke_function(
    function: &ResolvedFunction,
    arguments: &[HostValue],
) -> Result<FunctionExecution, FunctionInvocationError> {
    if arguments.len() != function.parameters.len() {
        return Err(FunctionInvocationError::InvalidArgumentCount {
            expected: function.parameters.len(),
            actual: arguments.len(),
        });
    }

    use FunctionInvocationError as E;
    for (index, (arg, &expected)) in arguments.iter().zip(&function.parameters).enumerate() {
        let actual = arg.ty();
        if actual != expected {
            return Err(E::InvalidArgumentType {
                index,
                expected,
                actual,
            });
        }
    }
    let id = ir::FunctionId(function.function_id);
    let args = || arguments.iter().copied().map(HostValue::into_ir).collect();
    let finish = |return_value: Option<HostValue>, output| {
        if return_value.map(HostValue::ty) != function.result {
            return Err(E::UnsupportedReturnValue);
        }
        Ok(FunctionExecution {
            return_value,
            output,
        })
    };
    let (value, output) = match &function.program {
        Prepared::Bytecode(program) => {
            let vm_args = arguments.iter().copied().map(HostValue::into_vm).collect();
            let (value, output) = vm::execute_function(program, id.0, vm_args, function.call_limit)
                .map_err(|e| E::Execution(ExecutionError::from_vm_error(program, e)))?;
            return finish(
                value
                    .map(|v| HostValue::from_vm(v).ok_or(E::UnsupportedReturnValue))
                    .transpose()?,
                output,
            );
        }
        Prepared::Hir(p) => ir_executor::execute_function(p, id, args(), function.call_limit)
            .map_err(|e| E::Hir(Box::new(e)))?,
        Prepared::Mir(p) => mir_executor::execute_function(p, id, args(), function.call_limit)
            .map_err(|e| E::Mir(Box::new(e)))?,
        Prepared::Ssa(p) => ssa_executor::execute_function(p, id, args(), function.call_limit)
            .map_err(|e| E::Ssa(Box::new(e)))?,
    };
    finish(
        value
            .map(|v| HostValue::from_ir(v).ok_or(E::UnsupportedReturnValue))
            .transpose()?,
        output,
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{
        FunctionInvocationError, FunctionResolutionError, HostValue, invoke_function,
        resolve_function,
    };
    use crate::{compile_to_bytecode, vm::VmErrorKind};

    #[test]
    fn repeated_host_calls_use_the_selected_executor_and_skip_the_program_entry() {
        use super::{IrRoute::*, resolve_ir_function};
        let source = r#"
    fn plus(a:f64,b:f64)->f64 {return a+b;}
    fn entry(a:f64,b:f64)->f64 {
        print("called");
        if a < 0.0 { v:[f64;1]=[a]; return v[1]; }
        return plus(a,b);
    }
    fn log()->void {print(1);}
    fn bad(x:string)->string {return x;}
    print("skipped");
    "#;
        let hir = Arc::new(crate::compile_to_ir(source).unwrap());
        let vm = resolve_function(Arc::new(compile_to_bytecode(source).unwrap()), "entry").unwrap();
        let args = |a, b| [HostValue::F64(a), HostValue::F64(b)];
        let failure = invoke_function(&vm, &args(-1.0, 0.0)).unwrap_err();
        let expected = failure.runtime_failure().unwrap();
        assert_eq!(expected.code.name(), "array-index-out-of-bounds");
        assert_eq!(failure.output(), "called\n");
        for route in [
            Hir,
            Mir,
            Ssa,
            SsaConstFoldV1,
            SsaCopyElimV1,
            SsaSccpV1,
            SsaLicmV1,
        ] {
            let resolve = |name| resolve_ir_function(hir.clone(), name, route);
            let entry = resolve("entry").unwrap();
            let bad = invoke_function(&entry, &args(-1.0, 0.0)).unwrap_err();
            assert_eq!(bad.output(), failure.output());
            assert_eq!(bad.runtime_failure(), Some(expected));
            assert!(matches!(
                (route, bad),
                (Hir, FunctionInvocationError::Hir(_))
                    | (Mir, FunctionInvocationError::Mir(_))
                    | (
                        Ssa | SsaConstFoldV1 | SsaCopyElimV1 | SsaSccpV1 | SsaLicmV1,
                        FunctionInvocationError::Ssa(_)
                    )
            ));
            for (a, b) in [(0.1, 0.2), (-0.0, -0.0), (7.0, -2.0)] {
                let out = invoke_function(&entry, &args(a, b)).unwrap();
                assert_eq!(out.output(), "called\n");
                let Some(HostValue::F64(v)) = out.return_value() else {
                    panic!()
                };
                assert_eq!(v.to_bits(), (a + b).to_bits());
            }
            let out = invoke_function(&resolve("log").unwrap(), &[]).unwrap();
            assert_eq!(out.output(), "1\n");
            assert!(out.return_value().is_none());
            assert!(matches!(
                resolve("bad"),
                Err(FunctionResolutionError::UnsupportedParameterType { index: 0, .. })
            ));
            assert!(matches!(
                resolve("missing"),
                Err(FunctionResolutionError::NotFound { .. })
            ));
            assert!(matches!(
                invoke_function(&entry, &[]),
                Err(FunctionInvocationError::InvalidArgumentCount {
                    expected: 2,
                    actual: 0
                })
            ));
        }
    }

    #[test]
    fn every_integer_width_preserves_its_extremes_through_direct_calls() {
        use super::{HostType, IrRoute::*, resolve_ir_function};
        use crate::types::IntegerType::*;
        let cases = [
            (I8, HostValue::I8(i8::MIN), HostValue::I8(i8::MAX)),
            (U8, HostValue::U8(0), HostValue::U8(u8::MAX)),
            (I16, HostValue::I16(i16::MIN), HostValue::I16(i16::MAX)),
            (U16, HostValue::U16(0), HostValue::U16(u16::MAX)),
            (I32, HostValue::I32(i32::MIN), HostValue::I32(i32::MAX)),
            (U32, HostValue::U32(0), HostValue::U32(u32::MAX)),
            (I64, HostValue::I64(i64::MIN), HostValue::I64(i64::MAX)),
            (U64, HostValue::U64(0), HostValue::U64(u64::MAX)),
        ];
        for (kind, min, max) in cases {
            let ty = kind.name();
            let source = format!("fn keep(value:{ty})->{ty}{{return value;}}");
            let program = Arc::new(crate::compile_to_ir(&source).unwrap());
            let vm =
                resolve_function(Arc::new(compile_to_bytecode(&source).unwrap()), "keep").unwrap();
            let paths = [
                Hir,
                Mir,
                Ssa,
                SsaConstFoldV1,
                SsaCopyElimV1,
                SsaSccpV1,
                SsaLicmV1,
            ]
            .into_iter()
            .map(|route| resolve_ir_function(program.clone(), "keep", route).unwrap());
            for f in paths.chain([vm]) {
                assert_eq!(f.parameter_types(), &[HostType::Integer(kind)]);
                assert_eq!(f.return_type(), Some(HostType::Integer(kind)));
                for value in [min, max] {
                    assert_eq!(
                        invoke_function(&f, &[value]).unwrap().return_value(),
                        Some(&value)
                    );
                }
            }
        }
    }

    #[test]
    fn f32_values_keep_their_bits_and_reject_implicit_widening() {
        use super::{HostType, IrRoute::*, resolve_ir_function};
        let source = "fn first(sample:f32, keep:bool)->f32 { if keep {return sample;} else { return 0.0f32; } }";
        let program = Arc::new(crate::compile_to_ir(source).unwrap());
        let vm = resolve_function(Arc::new(compile_to_bytecode(source).unwrap()), "first").unwrap();
        let paths = [
            Hir,
            Mir,
            Ssa,
            SsaConstFoldV1,
            SsaCopyElimV1,
            SsaSccpV1,
            SsaLicmV1,
        ]
        .into_iter()
        .map(|route| resolve_ir_function(program.clone(), "first", route).unwrap());
        for f in paths.chain([vm]) {
            let call = |value| invoke_function(&f, &[value, HostValue::Bool(true)]);
            assert_eq!(
                call(HostValue::F64(1.0)).unwrap_err(),
                FunctionInvocationError::InvalidArgumentType {
                    index: 0,
                    expected: HostType::F32,
                    actual: HostType::F64
                }
            );
            for bits in [0, 1, 0x80000000, 0x7fc01234, 0xff800000] {
                let result = call(HostValue::F32(f32::from_bits(bits))).unwrap();
                let Some(HostValue::F32(value)) = result.return_value() else {
                    panic!("expected f32")
                };
                assert_eq!(value.to_bits(), bits);
            }
        }
    }

    #[test]
    fn direct_calls_require_a_cerune_function_body() {
        let source = r#"extern "C" fn hook(n:f64)->f64; print(hook(1.0));"#;
        let ir = Arc::new(crate::compile_to_ir(source).unwrap());
        let vm = Arc::new(compile_to_bytecode(source).unwrap());
        let error = FunctionResolutionError::UnsupportedFunction {
            name: "hook".into(),
        };
        assert_eq!(resolve_function(vm, "hook").unwrap_err(), error);
        assert_eq!(
            super::resolve_ir_function(ir, "hook", super::IrRoute::Hir).unwrap_err(),
            error
        );
    }

    #[test]
    fn resolves_function_by_name() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn add(lhs: f64, rhs: f64) -> f64 {
                    return lhs + rhs;
                }
                "#,
            )
            .unwrap(),
        );

        let resolved = resolve_function(Arc::clone(&program), "add").unwrap();

        let expected_id = program
            .functions
            .iter()
            .position(|function| function.name == "add")
            .unwrap();

        assert_eq!(resolved.function_id, expected_id);
    }

    #[test]
    fn reports_missing_function() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn add(lhs: f64, rhs: f64) -> f64 {
                    return lhs + rhs;
                }
                "#,
            )
            .unwrap(),
        );

        assert!(matches!(
            resolve_function(Arc::clone(&program), "missing"),
            Err(FunctionResolutionError::NotFound { name })
                if name == "missing"
        ));
    }

    #[test]
    fn rejects_ambiguous_function_name() {
        let mut program = compile_to_bytecode(
            r#"
            fn add(lhs: f64, rhs: f64) -> f64 {
                return lhs + rhs;
            }
            "#,
        )
        .unwrap();

        let duplicate = program.functions[0].clone();
        program.functions.push(duplicate);

        let program = Arc::new(program);

        assert!(matches!(
            resolve_function(Arc::clone(&program), "add"),
            Err(FunctionResolutionError::Ambiguous { name, matches: 2 })
                if name == "add"
        ));
    }

    #[test]
    fn rejects_unsupported_parameter_type() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn identity(value: string) -> string {
                    return value;
                }
                "#,
            )
            .unwrap(),
        );

        assert!(matches!(
            resolve_function(Arc::clone(&program), "identity"),
            Err(FunctionResolutionError::UnsupportedParameterType {
                name,
                index: 0,
            }) if name == "identity"
        ));
    }

    #[test]
    fn rejects_unsupported_return_type() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn constant() -> string {
                    return "x";
                }
                "#,
            )
            .unwrap(),
        );

        assert!(matches!(
            resolve_function(Arc::clone(&program), "constant"),
            Err(FunctionResolutionError::UnsupportedReturnType { name })
                if name == "constant"
        ));
    }

    #[test]
    fn invokes_resolved_f64_function() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn add(lhs: f64, rhs: f64) -> f64 {
                    return lhs + rhs;
                }
                "#,
            )
            .unwrap(),
        );

        let function = resolve_function(Arc::clone(&program), "add").unwrap();
        let execution =
            invoke_function(&function, &[HostValue::F64(1.25), HostValue::F64(2.5)]).unwrap();

        assert_eq!(execution.return_value(), Some(&HostValue::F64(3.75)));
        assert_eq!(execution.output(), "");
    }

    #[test]
    fn reports_invalid_argument_count() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn add(lhs: f64, rhs: f64) -> f64 {
                    return lhs + rhs;
                }
                "#,
            )
            .unwrap(),
        );

        let function = resolve_function(Arc::clone(&program), "add").unwrap();

        assert_eq!(
            invoke_function(&function, &[HostValue::F64(1.0)]),
            Err(FunctionInvocationError::InvalidArgumentCount {
                expected: 2,
                actual: 1,
            })
        );
    }

    #[test]
    fn preserves_vm_error_origin() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
                fn pick(value: f64) -> f64 {
                    values: [f64; 1] = [value];
                    return values[1];
                }
                "#,
            )
            .unwrap(),
        );

        let function = resolve_function(Arc::clone(&program), "pick").unwrap();
        let error = invoke_function(&function, &[HostValue::F64(2.0)]).unwrap_err();

        let FunctionInvocationError::Execution(error) = error else {
            panic!("expected VM execution error");
        };

        assert_eq!(
            error.vm_error().kind(),
            VmErrorKind::ArrayIndexOutOfBounds {
                index: 1,
                length: 1,
            }
        );
        assert!(error.origin().is_some());
    }

    #[test]
    fn reuses_resolved_function_for_repeated_invocation() {
        let program = Arc::new(
            compile_to_bytecode(
                r#"
            fn add(lhs: f64, rhs: f64) -> f64 {
                return lhs + rhs;
            }
            "#,
            )
            .unwrap(),
        );

        let function = resolve_function(Arc::clone(&program), "add").unwrap();

        let first =
            invoke_function(&function, &[HostValue::F64(1.0), HostValue::F64(2.0)]).unwrap();
        let second =
            invoke_function(&function, &[HostValue::F64(10.5), HostValue::F64(20.25)]).unwrap();

        assert_eq!(first.return_value(), Some(&HostValue::F64(3.0)));
        assert_eq!(second.return_value(), Some(&HostValue::F64(30.75)));
        assert_eq!(first.output(), "");
        assert_eq!(second.output(), "");
    }
}
