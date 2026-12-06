use super::*;
use crate::runtime::db::{self, language_values::Connection, sqlite::Database};

/// Run with an explicitly opened database and retain the last transaction report.
pub fn run_with_database(
    program: &ir::Program,
    database: &mut Database,
    call_limit: NonZeroU32,
) -> (
    std::result::Result<String, ExecutionError>,
    Option<db::Report>,
) {
    let mut capture = Capture::default();
    let mut input = input::unconfigured();
    let mut files = files::unconfigured();
    let args = Arguments::unconfigured();
    let mut report = None;
    let mut executor = executor_for_resources(
        program,
        &mut capture,
        &mut input,
        &args,
        &mut files,
        None,
        Some(call_limit),
    );
    executor.database = Some(Connection {
        db: database,
        last_report: &mut report,
    });
    (executor.run(None), report)
}
