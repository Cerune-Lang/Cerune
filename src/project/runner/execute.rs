use super::{Outcome, Status, StopOrigin};
use crate::{
    call_depth_cli,
    project::testing::{Case, Family, Route, Stop, Termination},
};
use cerune_lang::{ir::NodeId, source::Span};
use cerune_lang::{
    modules::Compilation,
    runtime::{
        arguments::{Arguments, Limits},
        files::{Directory, Files},
        input::Input,
        output::Output,
    },
};
use std::io::{self, Write};

struct Comparison<'a> {
    expected: &'a [u8],
    bytes: u64,
    difference: Option<u64>,
}

impl Write for Comparison<'_> {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        if self.difference.is_none() {
            let start = self.bytes as usize;
            let rest = &self.expected[start..];
            let matched = rest.iter().zip(chunk).take_while(|(a, b)| a == b).count();
            if matched < chunk.len() {
                self.difference = Some(self.bytes + matched as u64);
            }
        }
        self.bytes += chunk.len() as u64;
        Ok(chunk.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Failure {
    family: Family,
    code: &'static str,
    origin: Option<(NodeId, Span)>,
    record: String,
}

impl Failure {
    fn new(
        family: Family,
        code: &'static str,
        origin: Option<(NodeId, Span)>,
        record: String,
    ) -> Self {
        Self {
            family,
            code,
            origin,
            record,
        }
    }

    fn resolve(self, compilation: &Compilation) -> (String, Option<Stop>, Option<StopOrigin>) {
        let stop = self
            .origin
            .and_then(|(_, span)| compilation.source_position(span))
            .map(|(file, position)| Stop {
                family: self.family,
                code: self.code.to_owned(),
                source: file.name().replace(std::path::MAIN_SEPARATOR, "/"),
                line: position.line().try_into().expect("one-based line"),
                column: position.column().try_into().expect("one-based column"),
            });
        (
            self.record,
            stop,
            self.origin.map(|(node, span)| StopOrigin::new(node, span)),
        )
    }
}

// Each executor exposes the same runtime records through its own error type.
macro_rules! stop_record {
    ($error:expr, $kind:path, $runtime:expr, $diagnostic:expr) => {{
        use $kind as K;
        match $error.kind() {
            K::Arguments(f) => Ok(Failure::new(
                Family::Arguments,
                f.code.name(),
                Some((f.origin.node_id, f.origin.span)),
                f.record(),
            )),
            K::CallDepth(f) => Ok(Failure::new(
                Family::Call,
                "depth-limit",
                f.attempted().origin.map(|o| (o.node_id, o.span)),
                f.record(),
            )),
            K::Files(f) => Ok(Failure::new(
                Family::File,
                f.code.name(),
                Some((f.details.origin.node_id, f.details.origin.span)),
                f.record(),
            )),
            K::Input(f) => Ok(Failure::new(
                Family::Io,
                f.code.name(),
                Some((f.origin.node_id, f.origin.span)),
                f.record(),
            )),
            K::Output(f) => {
                use cerune_lang::runtime::output::Operation;
                let code = match f.operation {
                    Operation::Write => "write-failed",
                    Operation::Flush => "flush-failed",
                };
                Ok(Failure::new(
                    Family::Io,
                    code,
                    f.origin.map(|o| (o.node_id, o.span)),
                    f.record(),
                ))
            }
            _ => $runtime
                .map(|f| {
                    Failure::new(
                        Family::Runtime,
                        f.code.name(),
                        Some((f.node_id, f.span)),
                        f.record(),
                    )
                })
                .ok_or_else(|| $diagnostic),
        }
    }};
}

pub(super) fn run(source: &Compilation, case: &Case, route: Route) -> Result<Outcome, String> {
    let mut ir = source.to_ir().map_err(|e| source.render(&e))?;
    if let Some(limit) = case.array_heap_limit {
        ir.array_heap_limit = limit;
    }
    if let Some(limit) = case.string_heap_limit {
        ir.string_heap_limit = limit;
    }
    let args: Vec<_> = case.args.iter().map(String::as_bytes).collect();
    let args = Arguments::capture(&args, Limits::default()).map_err(|e| e.to_string())?;
    let mut input = Input::new(case.stdin.as_bytes());
    let mut cmp = Comparison {
        expected: case.expect.stdout.as_bytes(),
        bytes: 0,
        difference: None,
    };
    let mut output = Output::new(&mut cmp);
    let mut files = Files::<Directory>::unconfigured();
    let resources = cerune_lang::runtime::RunResources::<_, crate::process_cli::OsBackend>::new(
        &mut files, &args, None,
    );
    #[cfg(feature = "sqlite")]
    let scratch = case
        .sqlite
        .as_ref()
        .filter(|f| f.has_tables())
        .map(|f| f.prepare())
        .transpose()?;
    #[cfg(feature = "sqlite")]
    let mut db = case
        .sqlite
        .as_ref()
        .map(|fixture| {
            use cerune_lang::runtime::db::sqlite::Database;
            match &scratch {
                Some(db) => Database::open_existing(
                    &db.database_path(),
                    fixture.permissions,
                    fixture.limits,
                ),
                None => Database::memory(fixture.permissions, fixture.limits),
            }
            .map_err(|e| format!("SQLite test fixture: {e}"))
        })
        .transpose()?;
    #[cfg(feature = "sqlite")]
    let mut report = None;
    #[cfg(feature = "sqlite")]
    let resources = cerune_lang::runtime::RunResources {
        database: db.as_mut().map(|db| (db, &mut report)),
        ..resources
    };
    #[cfg(not(feature = "sqlite"))]
    if case.sqlite.is_some() {
        return Err("SQLite test fixtures require a compiler built with SQLite support".into());
    }
    let peer = case.tcp.as_ref().map(|tcp| tcp.start()).transpose()?;
    let mut network = case
        .tcp
        .as_ref()
        .zip(peer.as_ref())
        .map(|(tcp, peer)| tcp.network(peer))
        .transpose()?;
    let resources = cerune_lang::runtime::RunResources {
        clock: case
            .clock_samples_ns
            .as_deref()
            .map(cerune_lang::runtime::clock::Clock::parse_replay)
            .transpose()?
            .unwrap_or_default(),
        network: network.as_mut(),
        ..resources
    };
    let options = cerune_lang::runtime::RunOptions {
        call_depth_limit: call_depth_cli::DEFAULT,
        trace_event_limit: None,
    };
    let result = match route {
        Route::Hir => cerune_lang::ir_executor::run_with_resources(
            &ir,
            &mut input,
            &mut output,
            resources,
            options,
        )
        .0
        .err()
        .map(|e| {
            stop_record!(
                e,
                cerune_lang::ir_executor::ErrorKind,
                e.runtime_failure(),
                source.render(&e.diagnostic())
            )
        }),
        Route::Mir(mode) => {
            let mir = cerune_lang::mir::lower(&ir).map_err(|e| source.render(&e.diagnostic()))?;
            if mode.enabled() {
                let ssa = mode.select(crate::ssa_for(&mir, source)?, source)?;
                cerune_lang::ssa_executor::run_with_resources(
                    &ssa,
                    &mut input,
                    &mut output,
                    resources,
                    options,
                )
                .0
                .err()
                .map(|e| {
                    stop_record!(
                        e,
                        cerune_lang::mir_executor::ErrorKind,
                        e.runtime_failure(),
                        source.render(&e.diagnostic())
                    )
                })
            } else {
                cerune_lang::mir_executor::run_with_resources(
                    &mir,
                    &mut input,
                    &mut output,
                    resources,
                    options,
                )
                .0
                .err()
                .map(|e| {
                    stop_record!(
                        e,
                        cerune_lang::mir_executor::ErrorKind,
                        e.runtime_failure(),
                        source.render(&e.diagnostic())
                    )
                })
            }
        }
        Route::Vm => {
            let bytecode = cerune_lang::bytecode::lower(&ir).map_err(|e| source.render(&e))?;
            cerune_lang::run_bytecode_with_resources(
                &bytecode,
                &mut input,
                &mut output,
                resources,
                options,
            )
            .0
            .err()
            .map(|e| {
                stop_record!(
                    e.vm_error(),
                    cerune_lang::vm::VmErrorKind,
                    e.runtime_failure(),
                    source.render_execution(&e)
                )
            })
        }
    }
    .transpose()?;
    drop(network);
    let peer_failure = peer.and_then(|peer| peer.finish().err());
    #[cfg(feature = "sqlite")]
    let database_check = {
        drop(db);
        match (&case.sqlite, &scratch) {
            (Some(fixture), Some(db)) => fixture.check_rows(db),
            _ => Ok(None),
        }
    };
    #[cfg(not(feature = "sqlite"))]
    let database_check: Result<Option<String>, String> = Ok(None);
    if cmp.difference.is_none() && cmp.bytes < cmp.expected.len() as u64 {
        cmp.difference = Some(cmp.bytes);
    }
    let (diagnostic, stop, stop_origin) = match result {
        Some(failure) => {
            let (record, stop, origin) = failure.resolve(source);
            (Some(record), stop, origin)
        }
        None => (None, None, None),
    };
    let termination_matches = match case.expect.termination {
        Termination::Normal => diagnostic.is_none(),
        Termination::RuntimeStop => stop.is_some() && case.expect.stop == stop,
    };
    let stopped = diagnostic.is_some();
    let passed = termination_matches
        && cmp.difference.is_none()
        && peer_failure.is_none()
        && database_check.is_ok();
    let (sqlite_rows_sha256, database_failure) = match database_check {
        Ok(hash) => (hash, None),
        Err(error) => (None, Some(error)),
    };
    let diagnostic = [diagnostic, peer_failure, database_failure]
        .into_iter()
        .flatten()
        .reduce(|first, next| format!("{first}\n{next}"));
    Ok(Outcome {
        status: if passed { Status::Pass } else { Status::Fail },
        termination: Some(if !stopped { "normal" } else { "runtime-stop" }.into()),
        sqlite_rows_sha256,
        stdout_bytes: Some(cmp.bytes),
        first_difference: cmp.difference,
        diagnostic,
        stop,
        stop_origin,
        source_sha256: None,
        dependency_lock_sha256: None,
    })
}
