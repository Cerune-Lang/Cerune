use super::*;
use crate::{
    runtime::{numeric::Number, value::Value},
    ssa_executor,
};
use std::time::Instant;

#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
mod simd;

#[derive(Clone, Copy, Debug)]
pub struct Device<'a> {
    pub api: &'a str,
    pub software: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub enum Backend<'a> {
    #[default]
    Cpu,
    Simd,
    CompareSimd,
    Gpu(Device<'a>),
    Compare(Device<'a>),
}
impl<'a> Backend<'a> {
    fn device(self) -> Option<Device<'a>> {
        match self {
            Self::Gpu(d) | Self::Compare(d) => Some(d),
            _ => None,
        }
    }
    fn runs_reference(self) -> bool {
        matches!(self, Self::Cpu | Self::Compare(_) | Self::CompareSimd)
    }
}

#[derive(Debug)]
pub struct Options<'a> {
    pub backend: Backend<'a>,
    pub workers: usize,
    pub atol: f64,
    pub rtol: f64,
}
impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            backend: Backend::Cpu,
            workers: 1,
            atol: 0.,
            rtol: 0.,
        }
    }
}
/// Saved even on failure. Reports contain positions and statistics, not argument values.
pub struct Run {
    pub report: Json,
    pub output: Result<Vec<Json>>,
}
type Lane = std::result::Result<u32, Site>;

fn input(t: &Type, x: &Json) -> Option<u32> {
    match t {
        Type::Bool => x.as_bool().map(u32::from),
        Type::Integer(i) => x.as_i64().filter(|n| i.contains(*n)).map(|n| n as u32),
        Type::F32 => {
            let raw = x.as_f64()?;
            let v = raw as f32;
            (v.is_finite() && !v.is_subnormal() && (v != 0. || raw == 0.)).then_some(v.to_bits())
        }
        _ => None,
    }
}
fn unpack(t: &Type, w: u32) -> Value {
    match t {
        Type::Bool => Value::Bool(w != 0),
        Type::Integer(i) => Value::Number(Number::Integer(
            if i.is_signed() {
                (w as i32).into()
            } else {
                w.into()
            },
            *i,
        )),
        Type::F32 => Value::Number(Number::F32(f32::from_bits(w))),
        _ => unreachable!(),
    }
}
fn output(t: &Type, w: u32) -> Result<Json> {
    match unpack(t, w) {
        Value::Bool(x) if w <= 1 => Ok(json!(x)),
        Value::Number(Number::Integer(x, i)) if i.contains(x) => Ok(json!(x as i64)),
        Value::Number(Number::F32(x)) if x.is_finite() && !x.is_subnormal() => Ok(json!(x)),
        _ => Err("invalid compute result word".into()),
    }
}
fn lane(program: &ssa::Program, id: ir::FunctionId, args: Vec<Value>) -> Result<Lane> {
    match ssa_executor::compute_lane(program, id, args) {
        Ok(Value::Number(Number::Integer(x, _))) => Ok(Ok(x as u32)),
        Ok(Value::Number(Number::F32(x))) => Ok(Ok(x.to_bits())),
        Ok(Value::Bool(x)) => Ok(Ok(u32::from(x))),
        Ok(_) => Err("expected compute scalar".into()),
        Err(e) => match (e.runtime_failure(), e.location(), e.origin()) {
            (Some(f), Some(l), Some(source)) => Ok(Err(Site {
                instruction: l.original_instruction,
                source,
                code: f.code,
            })),
            _ => Err(format!("CPU compute {e} at {:?}", e.origin())),
        },
    }
}
fn cpu(
    k: &Kernel<'_>,
    p: &ssa::Program,
    words: &[u32],
    n: usize,
    workers: usize,
) -> Result<Vec<Lane>> {
    if n == 0 {
        return Ok(vec![]);
    }
    let batch = |start: usize, end: usize| {
        (start..end)
            .map(|j| {
                let args = k
                    .inputs
                    .iter()
                    .enumerate()
                    .map(|(col, t)| unpack(t, words[col * n + j]))
                    .collect();
                lane(p, k.id, args).map_err(|e| format!("lane {j}: {e}"))
            })
            .collect::<Result<Vec<_>>>()
    };
    if workers == 1 {
        return batch(0, n);
    }
    std::thread::scope(|scope| {
        let mut tasks = Vec::new();
        let chunk = n.div_ceil(workers);
        for start in (0..n).step_by(chunk) {
            let batch = &batch;
            tasks.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || batch(start, (start + chunk).min(n)))
                    .map_err(|e| format!("compute worker: {e}"))?,
            );
        }
        let mut rows = Vec::with_capacity(n);
        for h in tasks {
            rows.extend(h.join().map_err(|_| "compute worker panicked")??);
        }
        Ok(rows)
    })
}
#[cfg(any(test, feature = "gpu"))]
fn decode(raw: &[u32], sites: &[Site], ty: &Type) -> Result<Vec<Lane>> {
    let (pairs, tail) = raw.as_chunks::<2>();
    if !tail.is_empty() {
        return Err("incomplete GPU transfer".into());
    }
    pairs
        .iter()
        .enumerate()
        .map(|(j, pair)| match pair {
            [1, w] => {
                output(ty, *w).map_err(|e| format!("GPU lane {j}: {e}"))?;
                Ok(Ok(*w))
            }
            [tag, 0] if *tag >= 2 => sites
                .get(*tag as usize - 2)
                .copied()
                .map(Err)
                .ok_or_else(|| format!("unknown GPU status at lane {j}")),
            _ => Err(format!("invalid or missing GPU result at lane {j}")),
        })
        .collect()
}
fn compare(a: &[Lane], b: &[Lane], float: bool, o: &Options<'_>, r: &mut Json) -> Result<()> {
    if a.len() != b.len() {
        return Err("compute length mismatch".into());
    }
    let mut exact = 0;
    let mut first = None;
    let mut abs = 0f64;
    let mut rel = 0f64;
    let mut nonzero_at_zero = 0;
    for (j, (left, right)) in a.iter().zip(b).enumerate() {
        if left == right {
            exact += 1;
            continue;
        }
        if let (true, Ok(x), Ok(y)) = (float, left, right) {
            let a = f32::from_bits(*x) as f64;
            let b = f32::from_bits(*y) as f64;
            let delta = (a - b).abs();
            abs = abs.max(delta);
            if a != 0. {
                rel = rel.max(delta / a.abs())
            } else if b != 0. {
                nonzero_at_zero += 1
            }
            if (o.atol > 0. || o.rtol > 0.) && delta <= o.atol + o.rtol * a.abs() {
                continue;
            }
        }
        first.get_or_insert(j);
    }
    *r = json!({"exact":exact,"total":a.len(),"max_abs":abs,"max_relative_nonzero":rel,"nonzero_at_zero":nonzero_at_zero,"first_mismatch":first});
    if let Some(j) = first {
        return Err(format!("compute mismatch at lane {j}"));
    }
    Ok(())
}
/// A single kernel, device and shader prepared for repeated column inputs.
/// Each call validates its own columns and creates a fresh result and report.
pub struct PreparedGpu<'k, 'a> {
    kernel: &'k Kernel<'a>,
    options: Options<'k>,
    pipeline: Pipeline,
}

struct Pipeline {
    #[cfg(feature = "gpu")]
    engine: cerune_gpu::Engine,
    setup_ns: u128,
}

impl Pipeline {
    #[cfg(feature = "gpu")]
    fn dispatch(&self, k: &Kernel<'_>, words: &[u32], n: usize, r: &mut Json) -> Result<Vec<Lane>> {
        if n == 0 {
            return Ok(vec![]);
        }
        let start = Instant::now();
        let bytes: Vec<_> = words.iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut raw = vec![0; n * 2];
        r["pack_ns"] = json!(start.elapsed().as_nanos());
        let t = self
            .engine
            .dispatch(
                &[("columns", &bytes)],
                &mut raw,
                [n.div_ceil(WIDTH) as u32, 1, 1],
            )
            .map_err(|e| format!("GPU dispatch/readback: {e}"))?;
        r["upload_ns"] = json!(t.upload.as_nanos());
        r["compute_ns"] = json!(t.compute.as_nanos());
        r["read_ns"] = json!(t.read.as_nanos());
        decode(&raw, &k.shader.sites, &k.output)
    }
    #[cfg(not(feature = "gpu"))]
    fn dispatch(&self, _: &Kernel<'_>, _: &[u32], _: usize, _: &mut Json) -> Result<Vec<Lane>> {
        unreachable!("opening a GPU pipeline requires the gpu feature")
    }
    #[cfg(feature = "gpu")]
    fn open(k: &Kernel<'_>, d: Device<'_>) -> Result<Self> {
        let t = Instant::now();
        let engine = cerune_gpu::Engine::open(d.api, d.software, k.wgsl(), "compute_main")
            .map_err(|e| format!("GPU setup: {e}"))?;
        Ok(Self {
            engine,
            setup_ns: t.elapsed().as_nanos(),
        })
    }

    #[cfg(not(feature = "gpu"))]
    fn open(_: &Kernel<'_>, _: Device<'_>) -> Result<Self> {
        Err("GPU unavailable: build cerune with --features gpu".into())
    }
}

impl PreparedGpu<'_, '_> {
    /// Cost of opening the device and creating the shader pipeline once.
    pub fn setup_ns(&self) -> u128 {
        self.pipeline.setup_ns
    }

    /// Finish readback before accepting a new input on this device.
    pub fn run(&mut self, columns: &[Vec<Json>]) -> Run {
        self.kernel
            .run_with(columns, &self.options, Some(&self.pipeline))
    }
}

impl<'a> Kernel<'a> {
    /// Fix the GPU choice and comparison policy when preparing the device.
    pub fn prepare_gpu<'k>(&'k self, options: Options<'k>) -> Result<PreparedGpu<'k, 'a>> {
        self.check_options(&options)?;
        let device = options
            .backend
            .device()
            .ok_or("prepare_gpu requires gpu or compare")?;
        Ok(PreparedGpu {
            kernel: self,
            options,
            pipeline: Pipeline::open(self, device)?,
        })
    }

    pub fn run(&self, columns: &[Vec<Json>], o: &Options<'_>) -> Run {
        self.run_with(columns, o, None)
    }

    fn run_with(&self, columns: &[Vec<Json>], o: &Options<'_>, pipeline: Option<&Pipeline>) -> Run {
        let mut report = self.manifest();
        if let Some(pipeline) = pipeline {
            report["prepared_setup_ns"] = json!(pipeline.setup_ns);
            report["setup_ns"] = json!(0);
            #[cfg(feature = "gpu")]
            {
                report["device"] = pipeline.engine.info.clone();
            }
        }
        let output = self.execute(columns, o, &mut report, pipeline);
        if let Err(e) = &output {
            report["error"] = json!(e)
        }
        Run { report, output }
    }

    fn check_options(&self, o: &Options<'_>) -> Result<()> {
        if matches!(o.backend, Backend::Simd | Backend::CompareSimd) && o.workers != 1 {
            return Err("SIMD requires one worker".into());
        }
        if !(1..=64).contains(&o.workers) || (!o.backend.runs_reference() && o.workers != 1) {
            return Err("expected 1..64 CPU workers".into());
        }
        if matches!(o.backend, Backend::Gpu(_))
            && self.original.functions[self.id.0]
                .values
                .iter()
                .any(|v| v.ty == Type::F32)
        {
            return Err("f32 requires cpu or compare to validate intermediates".into());
        }
        if [o.atol, o.rtol].iter().any(|x| !x.is_finite() || *x < 0.)
            || ((o.atol != 0. || o.rtol != 0.)
                && (!matches!(o.backend, Backend::Compare(_)) || self.output != Type::F32))
        {
            return Err("expected finite nonnegative tolerances with f32 comparison".into());
        }
        Ok(())
    }

    fn execute(
        &self,
        columns: &[Vec<Json>],
        o: &Options<'_>,
        r: &mut Json,
        pipeline: Option<&Pipeline>,
    ) -> Result<Vec<Json>> {
        let device = o.backend.device();
        let on_cpu = o.backend.runs_reference();
        r["backend"] = json!(match o.backend {
            Backend::Cpu => "cpu",
            Backend::Simd => "simd",
            Backend::CompareSimd => "compare-simd",
            Backend::Gpu(_) => "gpu",
            Backend::Compare(_) => "compare",
        });
        if let Some(d) = device {
            r["requested"] = json!({"api":d.api,"software":d.software})
        }
        self.check_options(o)?;
        if columns.len() != self.inputs.len() {
            return Err(format!("expected {} input columns", self.inputs.len()));
        }
        let n = columns[0].len();
        if columns.iter().any(|c| c.len() != n) {
            return Err("compute column length mismatch".into());
        }
        if n > MAX_LANES || n * columns.len() > MAX_WORDS {
            return Err("compute input exceeds lane or word limit".into());
        }
        r["lanes"] = json!(n);
        r["columns"] = json!(columns.len());
        r["atol"] = json!(o.atol);
        r["rtol"] = json!(o.rtol);
        let mut words = Vec::with_capacity(n * columns.len());
        for (i, (col, ty)) in columns.iter().zip(&self.inputs).enumerate() {
            for (j, x) in col.iter().enumerate() {
                words.push(input(ty, x).ok_or_else(|| {
                    format!(
                        "invalid {} at column {i} lane {j}",
                        mir::text::type_name(ty)
                    )
                })?);
            }
        }
        let mut results = Vec::new();
        if on_cpu {
            r["workers"] = json!(o.workers);
            let t = Instant::now();
            results = cpu(self, self.original, &words, n, o.workers)?;
            r["cpu_ns"] = json!(t.elapsed().as_nanos());
            if let Some(optimized) = self.optimized() {
                let (duration, check) = match optimized.pass() {
                    crate::mir::ssa::Pass::ConstFold => ("folded_cpu_ns", "fold_check"),
                    crate::mir::ssa::Pass::Sccp => ("simplified_cpu_ns", "sccp_check"),
                    crate::mir::ssa::Pass::Licm => ("hoisted_cpu_ns", "licm_check"),
                    crate::mir::ssa::Pass::CopyElim => ("coalesced_cpu_ns", "copy_check"),
                };
                let t = Instant::now();
                let changed = cpu(self, optimized.program(), &words, n, o.workers)?;
                r[duration] = json!(t.elapsed().as_nanos());
                compare(&results, &changed, false, o, &mut r[check])?;
            }
        }
        let rows = if let Some(d) = device {
            r["groups"] = json!(n.div_ceil(WIDTH));
            r["upload_bytes"] = json!(words.len() * 4);
            r["read_bytes"] = json!(n * 8);

            let single;
            let active = match pipeline {
                Some(active) => active,
                None => {
                    single = Pipeline::open(self, d)?;
                    #[cfg(feature = "gpu")]
                    {
                        r["device"] = single.engine.info.clone();
                    }
                    r["setup_ns"] = json!(single.setup_ns);
                    &single
                }
            };
            Some(active.dispatch(self, &words, n, r)?)
        } else if matches!(o.backend, Backend::Simd | Backend::CompareSimd) {
            #[cfg(not(all(target_arch = "x86_64", target_feature = "sse2")))]
            return Err("SIMD requires an x86-64 build with SSE2".into());
            #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
            {
                let p = self.optimized().map_or(self.original, |s| s.program());
                let t = Instant::now();
                let rows = simd::run(&p.functions[self.id.0], &words, n, r);
                r["simd_ns"] = json!(t.elapsed().as_nanos());
                Some(rows?)
            }
        } else {
            None
        };
        if let Some(rows) = rows {
            if on_cpu {
                let t = Instant::now();
                let comparison = compare(
                    &results,
                    &rows,
                    self.output == Type::F32,
                    o,
                    &mut r["comparison"],
                );
                r["compare_ns"] = json!(t.elapsed().as_nanos());
                comparison?;
            }
            results = rows;
        }
        r["failures_total"] = json!(results.iter().filter(|x| x.is_err()).count());
        results
            .into_iter()
            .enumerate()
            .map(|(j, result)| match result {
                Ok(w) => output(&self.output, w),
                Err(site) => {
                    r["stop"] = json!({"lane":j,"fault":site.report()});
                    Err(format!(
                        "lane {j}: {} at source {} bytes {}..{} node {} instruction {}",
                        site.code.name(),
                        site.source.span.source_id().index(),
                        site.source.span.start(),
                        site.source.span.end(),
                        site.source.node_id.0,
                        site.instruction.0
                    ))
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readback_rejects_missing_lanes_invalid_tags_and_bad_words() {
        for bad in [&[1u32][..], &[0, 0], &[2, 0], &[1, 2], &[1, 0, 0, 0]] {
            assert!(decode(bad, &[], &Type::Bool).is_err());
        }
        assert_eq!(decode(&[1, 1], &[], &Type::Bool).unwrap(), vec![Ok(1)]);
    }
    #[test]
    fn comparison_reports_signed_zero_and_explicit_tolerance() {
        let a = [Ok(0), Ok(1f32.to_bits())];
        let b = [Ok((-0f32).to_bits()), Ok(1.00001f32.to_bits())];
        let mut r = Json::Null;
        let opts = Options::default();
        assert!(compare(&a, &b, true, &opts, &mut r).is_err());
        assert_eq!(r["first_mismatch"], 0);
        let relaxed = Options {
            rtol: 0.0001,
            ..opts
        };
        compare(&a, &b, true, &relaxed, &mut r).unwrap();
        assert_eq!(r["exact"], 0);
        assert!(compare(&a, &b, false, &relaxed, &mut r).is_err());
    }
}
