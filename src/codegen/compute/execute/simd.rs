//! Four independent positions in a column travel together. Preserve the first
//! failing instruction of each position, then let the ordinary host choose
//! the lowest failing position across the complete output.
use super::{super::*, Lane};
use crate::{
    ir::{BinaryOp as B, UnaryOp as U},
    mir::{
        InstructionKind, Literal, Operation,
        ssa::{Operand::Value, TerminatorKind},
    },
    types::{IntegerType as Int, WrappingOp},
};
use std::arch::x86_64::*;

type V = __m128i;
const LANES: usize = 4;

#[target_feature(enable = "sse2")]
fn load(words: &[u32]) -> V {
    let mut a = [0; LANES];
    a[..words.len()].copy_from_slice(words);
    _mm_setr_epi32(a[0] as i32, a[1] as i32, a[2] as i32, a[3] as i32)
}
#[target_feature(enable = "sse2")]
fn unpack(v: V) -> [u32; LANES] {
    [
        _mm_cvtsi128_si32(v) as u32,
        _mm_cvtsi128_si32(_mm_srli_si128::<4>(v)) as u32,
        _mm_cvtsi128_si32(_mm_srli_si128::<8>(v)) as u32,
        _mm_cvtsi128_si32(_mm_srli_si128::<12>(v)) as u32,
    ]
}

#[target_feature(enable = "sse2")]
fn greater(a: V, b: V, signed: bool) -> V {
    if signed {
        _mm_cmpgt_epi32(a, b)
    } else {
        // Bias both operands so signed ordering matches unsigned ordering.
        let sign = _mm_set1_epi32(i32::MIN);
        _mm_cmpgt_epi32(_mm_xor_si128(a, sign), _mm_xor_si128(b, sign))
    }
}

#[target_feature(enable = "sse2")]
fn checked(
    a: V,
    b: V,
    signed: bool,
    subtract: bool,
    site: Site,
    errors: &mut [Option<Site>; LANES],
) -> V {
    let result = if subtract {
        _mm_sub_epi32(a, b)
    } else {
        _mm_add_epi32(a, b)
    };
    let overflow = match (signed, subtract) {
        // On signed overflow the result changes sign relative to a. For
        // addition it also changes relative to b. For subtraction a and b differ.
        (true, false) => _mm_and_si128(_mm_xor_si128(a, result), _mm_xor_si128(b, result)),
        (true, true) => _mm_and_si128(_mm_xor_si128(a, result), _mm_xor_si128(a, b)),
        (false, false) => greater(a, result, false),
        (false, true) => greater(b, a, false),
    };
    mark_overflow(overflow, site, errors);
    result
}

// PMULUDQ multiplies lanes 0 and 2 as unsigned words. Shift lanes 1 and 3
// into those positions for the second multiply, then transpose the two pairs
// of 64-bit products back into low and high words in original lane order.
#[target_feature(enable = "sse2")]
fn product_words(a: V, b: V) -> (V, V) {
    let even = _mm_mul_epu32(a, b);
    let odd = _mm_mul_epu32(_mm_srli_epi64::<32>(a), _mm_srli_epi64::<32>(b));
    let first = _mm_unpacklo_epi32(even, odd);
    let last = _mm_unpackhi_epi32(even, odd);
    (
        _mm_unpacklo_epi64(first, last),
        _mm_unpackhi_epi64(first, last),
    )
}

#[target_feature(enable = "sse2")]
fn multiply(a: V, b: V, signed: bool, site: Site, errors: &mut [Option<Site>; LANES]) -> V {
    let (low, mut high) = product_words(a, b);
    let expected = if signed {
        // Each negative operand represents its unsigned word minus 2^32.
        // This subtracts the other operand from the high word. The cross
        // term for two negative operands vanishes modulo 2^64.
        high = _mm_sub_epi32(high, _mm_and_si128(_mm_srai_epi32::<31>(a), b));
        high = _mm_sub_epi32(high, _mm_and_si128(_mm_srai_epi32::<31>(b), a));
        _mm_srai_epi32::<31>(low)
    } else {
        _mm_setzero_si128()
    };
    let overflow = _mm_xor_si128(_mm_cmpeq_epi32(high, expected), _mm_set1_epi32(-1));
    mark_overflow(overflow, site, errors);
    low
}

#[target_feature(enable = "sse2")]
fn mark_overflow(overflow: V, site: Site, errors: &mut [Option<Site>; LANES]) {
    let mut mask = _mm_movemask_ps(_mm_castsi128_ps(overflow)) as u32;
    while mask != 0 {
        errors[mask.trailing_zeros() as usize].get_or_insert(site);
        mask &= mask - 1;
    }
}

#[target_feature(enable = "sse2")]
fn eval(
    f: &ssa::Function,
    i: &ssa::Instruction,
    regs: &mut [V],
    errors: &mut [Option<Site>; LANES],
) -> Result<()> {
    let unsupported = || {
        format!(
            "unsupported SIMD operation at MIR instruction {} ({:?})",
            i.original_instruction.0, i.origin
        )
    };
    let InstructionKind::Assign {
        destination: Value(dst),
        value,
    } = &i.kind
    else {
        return Err(unsupported());
    };
    let site = || {
        Ok::<_, String>(Site {
            instruction: i.original_instruction,
            source: i.origin.source().ok_or_else(unsupported)?,
            code: FailureCode::IntegerOverflow,
        })
    };
    let one = _mm_set1_epi32(1);
    let all = _mm_set1_epi32(-1);
    regs[dst.0] = match *value {
        Operation::Literal(Literal::Integer(x)) => _mm_set1_epi32(x as i32),
        Operation::Literal(Literal::Boolean(x)) => _mm_set1_epi32(i32::from(x)),
        Operation::Copy(Value(v)) => regs[v.0],
        Operation::Unary {
            op,
            value: Value(v),
        } => match op {
            U::BitNot => _mm_xor_si128(regs[v.0], all),
            U::Not => _mm_xor_si128(regs[v.0], one),
            U::Negate => checked(_mm_setzero_si128(), regs[v.0], true, true, site()?, errors),
        },
        Operation::Binary {
            op,
            left: Value(l),
            right: Value(r),
        } => {
            let (a, b) = (regs[l.0], regs[r.0]);
            let signed = matches!(f.values[l.0].ty, Type::Integer(Int::I32));
            // The host represents a boolean by 0 or 1. SSE comparisons
            // produce a mask with every bit set for a true lane.
            match op {
                B::Add | B::Subtract => checked(a, b, signed, op == B::Subtract, site()?, errors),
                B::Multiply => multiply(a, b, signed, site()?, errors),
                B::Wrapping(WrappingOp::Add) => _mm_add_epi32(a, b),
                B::Wrapping(WrappingOp::Subtract) => _mm_sub_epi32(a, b),
                B::Wrapping(WrappingOp::Multiply) => product_words(a, b).0,
                B::BitAnd => _mm_and_si128(a, b),
                B::BitOr => _mm_or_si128(a, b),
                B::BitXor => _mm_xor_si128(a, b),
                B::Equal => _mm_and_si128(_mm_cmpeq_epi32(a, b), one),
                B::NotEqual => _mm_andnot_si128(_mm_cmpeq_epi32(a, b), one),
                B::Greater => _mm_and_si128(greater(a, b, signed), one),
                B::Less => _mm_and_si128(greater(b, a, signed), one),
                B::LessEqual => _mm_andnot_si128(greater(a, b, signed), one),
                B::GreaterEqual => _mm_andnot_si128(greater(b, a, signed), one),
                _ => return Err(unsupported()),
            }
        }
        _ => return Err(unsupported()),
    };
    Ok(())
}

pub(super) fn run(f: &ssa::Function, words: &[u32], n: usize, r: &mut Json) -> Result<Vec<Lane>> {
    // SAFETY: execute.rs compiles this module only for x86-64 targets
    // with SSE2 enabled. No other instruction set is required.
    unsafe { run_sse2(f, words, n, r) }
}

#[target_feature(enable = "sse2")]
fn run_sse2(f: &ssa::Function, words: &[u32], n: usize, r: &mut Json) -> Result<Vec<Lane>> {
    r["simd"] =
        json!({"isa":"x86-64-sse2","width":LANES,"groups":n.div_ceil(LANES),"tail":n%LANES});
    let [block] = f.blocks.as_slice() else {
        return Err("SIMD requires one straight-line block".into());
    };
    let TerminatorKind::Return(Some(Value(out))) = block.terminator.kind else {
        return Err("SIMD requires a scalar return".into());
    };
    for value in &f.values {
        if !matches!(value.ty, Type::Integer(Int::I32 | Int::U32) | Type::Bool) {
            return Err(format!(
                "SIMD supports i32, u32 and bool, found {}",
                mir::text::type_name(&value.ty)
            ));
        }
    }
    let mut regs = vec![_mm_setzero_si128(); f.values.len()];
    let mut rows = Vec::with_capacity(n);
    // Check instruction support on empty input as well. A padded lane
    // contributes neither a result nor a failure to the caller.
    for start in (0..n.max(1)).step_by(LANES) {
        let active = LANES.min(n - start);
        for (col, param) in f.parameters.iter().enumerate() {
            let Value(v) = param else {
                return Err("SIMD requires scalar parameters".into());
            };
            let offset = col * n + start;
            regs[v.0] = load(&words[offset..offset + active]);
        }
        let mut errors = [None; LANES];
        for i in &block.instructions {
            eval(f, i, &mut regs, &mut errors)?;
        }
        let output = unpack(regs[out.0]);
        for lane in 0..active {
            rows.push(errors[lane].map_or(Ok(output[lane]), Err));
        }
    }
    Ok(rows)
}
