//! 明示した入口からファイルを読み、公開範囲を解決して共通ASTへ渡します。
use crate::{
    ast::*,
    diagnostic::{Diagnostic, render},
    lexer, parser,
    source::{SourceId, SourceKind, SourceMap, Span},
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn invalid_propagation(operator: Span) -> Diagnostic {
    Diagnostic::new(
        "? requires a function returning Option from std:option or Result from std:result",
        operator,
    )
}

#[cfg(test)]
mod compatibility;
mod declarations;
pub use declarations::{FunctionDeclaration, TypeAliasDeclaration};
mod limits;
mod project;
#[cfg(any(unix, windows))]
pub(crate) use project::ProjectRoot;
pub use project::{ProjectChecker, ProjectInput, ResolvedImport};
mod resolve;
pub use limits::LoadLimits;
use limits::SourceBudget;

pub(crate) fn qualified_name(module: SourceId, name: &str) -> String {
    format!("module_{}_{name}", module.index())
}

#[derive(Debug)]
pub struct Compilation {
    pub sources: SourceMap,
    pub program: Program,
    entry: SourceId,
    declarations: Vec<FunctionDeclaration>,
    type_aliases: Vec<TypeAliasDeclaration>,
    pub modular: bool,
    /// SHA-256 of the dependency lock verified for this project compilation.
    pub dependency_lock_sha256: Option<String>,
}

impl Compilation {
    pub fn function_declarations(&self) -> &[FunctionDeclaration] {
        &self.declarations
    }

    /// Original declarations and direct uses, in source order, before type expansion.
    pub fn type_aliases(&self) -> &[TypeAliasDeclaration] {
        &self.type_aliases
    }

    /// 読み込んだプログラムを検査し、関数の型の診断に標準モジュール名を表示します。
    pub fn check(&self) -> Result<(), Diagnostic> {
        crate::semantic::check_with_sources(&self.program, &self.sources).map(|_| ())
    }

    pub fn to_ir(&self) -> Result<crate::ir::Program, Diagnostic> {
        crate::ir::builder::build_with_sources(&self.program, &self.sources)
    }

    /// Resolve a source span, including the anonymous spans used by single-file programs.
    pub fn source_position(
        &self,
        span: Span,
    ) -> Option<(&crate::source::SourceFile, crate::source::SourceLocation)> {
        let span = if !self.modular && span.source_id() == SourceId::ANONYMOUS {
            span.with_source(self.entry)
        } else {
            span
        };
        self.sources.resolve(span)
    }

    pub fn render(&self, diagnostic: &Diagnostic) -> String {
        render_diagnostic(diagnostic, &self.sources, self.entry)
    }

    pub fn render_execution(&self, error: &crate::ExecutionError) -> String {
        match error.origin() {
            Some(crate::bytecode::InstructionOrigin::Source { span, .. })
                if span.source_id() != SourceId::ANONYMOUS =>
            {
                crate::vm::render::render_compact_with_sources(
                    error.vm_error(),
                    &self.sources,
                    span,
                )
            }
            Some(crate::bytecode::InstructionOrigin::Source { span, .. }) => {
                crate::vm::render::render_compact_with_source(
                    error.vm_error(),
                    self.sources.get(self.entry).unwrap().text(),
                    span,
                )
            }
            _ => crate::vm::render::render_compact(error.vm_error()),
        }
    }

    /// JSONの依存ファイル一覧。呼び出し側が選んだときだけ名前と本文を公開します。
    /// 本文は正確なバイト範囲の照合用であり、生成プログラムの状態ではありません。
    pub fn source_manifest(&self) -> String {
        let files = self
            .sources
            .files()
            .map(|file| {
                format!(
                    "{{\"id\":{},\"name\":{},\"text\":{}{}}}",
                    if self.modular { file.id().index() } else { 0 },
                    json(file.name()),
                    json(file.text()),
                    match file.kind() {
                        SourceKind::User => String::new(),
                        SourceKind::Standard {
                            identifier,
                            version,
                        } => format!(
                            ",\"kind\":\"standard\",\"module\":{},\"version\":{version}",
                            json(identifier)
                        ),
                    }
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let aliases = declarations::alias_manifest(&self.type_aliases);
        format!("{{\"schema\":\"cerune-sources-v1\",\"files\":[{files}]{aliases}}}\n")
    }
}

#[derive(Debug)]
pub struct LoadError {
    pub diagnostic: Diagnostic,
    pub sources: SourceMap,
    entry: Option<SourceId>,
}

impl LoadError {
    pub fn render(&self) -> String {
        match self.entry {
            Some(entry) => render_diagnostic(&self.diagnostic, &self.sources, entry),
            None => render::render_compact(&self.diagnostic, ""),
        }
    }
}

fn render_diagnostic(error: &Diagnostic, sources: &SourceMap, entry: SourceId) -> String {
    if entry == SourceId::ANONYMOUS
        || error
            .primary_span()
            .is_some_and(|span| span.source_id() != SourceId::ANONYMOUS)
    {
        render::render_compact_with_sources(error, sources)
    } else {
        render::render_compact(error, sources.get(entry).unwrap().text())
    }
}

// Keep the fast path and anonymous spans of ordinary single-file programs.
fn resolve_local(module: parser::Module) -> Result<resolve::Resolved, Diagnostic> {
    if !module
        .program
        .items
        .iter()
        .any(|i| matches!(i, Item::TypeAlias(_)))
    {
        return Ok(resolve::Resolved {
            declarations: declarations::private_functions(&module.program),
            program: module.program,
            type_aliases: Vec::new(),
        });
    }
    let unit = Unit {
        id: SourceId::ANONYMOUS,
        path: PathBuf::new(),
        module,
        imports: HashMap::new(),
        complete: true,
    };
    resolve::resolve(&[unit], &SourceMap::new())
}

pub(crate) fn resolve_local_aliases(program: Program) -> Result<Program, Diagnostic> {
    Ok(resolve_local(parser::Module {
        program,
        imports: Vec::new(),
        exports: Vec::new(),
    })?
    .program)
}

struct ImportedModule {
    target: usize,
    public: bool,
}

struct Unit {
    id: SourceId,
    path: PathBuf,
    module: parser::Module,
    imports: HashMap<String, ImportedModule>,
    complete: bool,
}

/// 相対importは宣言元のディレクトリを基準にします。CWDや検索パスへフォールバックしません。
pub fn load(entry: &Path) -> Result<Compilation, LoadError> {
    load_with_limits(entry, LoadLimits::default())
}

/// Load with explicit filesystem-source budgets; path resolution is unchanged.
pub fn load_with_limits(entry: &Path, limits: LoadLimits) -> Result<Compilation, LoadError> {
    load_file(
        entry,
        SourceAccess::Standalone,
        &mut SourceBudget::new(limits),
        None,
    )
}

#[derive(Clone, Copy)]
enum SourceAccess<'a> {
    Standalone,
    Memory,
    Project(&'a dyn ProjectInput, project::ProjectRoot),
}

impl SourceAccess<'_> {
    fn parse_user_file(
        self,
        path: &Path,
        id: SourceId,
        tokens: Vec<lexer::Token>,
        entry: bool,
    ) -> Result<parser::Module, Diagnostic> {
        let (module, syntax) = parser::parse_module_with_syntax(tokens)?;
        if let Self::Project(files, root) = self {
            project::validate_module(
                &module,
                entry && matches!(root, project::ProjectRoot::Executable),
            )?;
            files.syntax_for(path).check(id, &syntax)?;
        }
        Ok(module)
    }

    fn resolve(self, path: &Path) -> std::io::Result<PathBuf> {
        match self {
            Self::Project(files, _) => files.resolve(path),
            _ => fs::canonicalize(path),
        }
    }
    fn reader(self, path: &Path, entry: bool) -> std::io::Result<Box<dyn std::io::Read>> {
        match self {
            Self::Project(files, _) => files.reader(path, entry),
            Self::Standalone => Ok(Box::new(fs::File::open(path)?)),
            Self::Memory => Err(std::io::Error::other("file input unavailable")),
        }
    }
}

fn load_file(
    entry: &Path,
    access: SourceAccess<'_>,
    budget: &mut SourceBudget,
    imports: Option<&mut Vec<ResolvedImport>>,
) -> Result<Compilation, LoadError> {
    let mut sources = SourceMap::new();
    let mut entry_id = None;
    let result = (|| {
        let path = access.resolve(entry).map_err(|e| {
            Diagnostic::without_span(format!("failed to read {}: {e}", entry.display()))
        })?;
        let text = budget.read(|| access.reader(&path, true)).map_err(|e| {
            Diagnostic::without_span(format!("failed to read {}: {e}", entry.display()))
        })?;
        let id = sources.add(entry.to_string_lossy(), text);
        entry_id = Some(id);
        let file = sources.get(id).unwrap();
        // 単一ファイルのCLI成果物と診断は既存の匿名ソースの契約を保ちます。
        let mut tokens = lexer::lex(file.text())?;
        let modular = tokens
            .iter()
            .any(|token| matches!(token.kind, lexer::TokenKind::Import | lexer::TokenKind::Pub));
        if modular {
            for token in &mut tokens {
                token.span = token.span.with_source(id);
            }
        }
        let module = access.parse_user_file(&path, id, tokens, true)?;
        if !modular {
            return Ok((resolve_local(module)?, false));
        }
        let mut units = vec![Unit {
            id,
            path,
            module,
            imports: HashMap::new(),
            complete: false,
        }];
        let mut paths = HashMap::from([(units[0].path.clone(), 0)]);
        visit(0, &mut units, &mut paths, &mut sources, 0, access, budget)?;
        let resolved = resolve::resolve(&units, &sources)?;
        if let Some(imports) = imports {
            // Source order is stable even when several aliases resolve to one file.
            for unit in &units {
                for import in &unit.module.imports {
                    let target = unit.imports[&import.alias].target;
                    imports.push(ResolvedImport {
                        from: unit.id.index(),
                        to: units[target].id.index(),
                        path: import.path.clone(),
                        alias: import.alias.clone(),
                        public: import.public,
                        byte_start: import.span.start(),
                        byte_end: import.span.end(),
                    });
                }
            }
        }
        Ok((resolved, true))
    })();
    match result {
        Ok((
            resolve::Resolved {
                program,
                declarations,
                type_aliases,
            },
            modular,
        )) => Ok(Compilation {
            dependency_lock_sha256: None,
            declarations,
            type_aliases,
            sources,
            program,
            entry: entry_id.unwrap(),
            modular,
        }),
        Err(diagnostic) => Err(LoadError {
            diagnostic,
            sources,
            entry: entry_id,
        }),
    }
}

pub(crate) const RUNTIME_ATTEMPT: &str = "$runtime_attempt";

const STANDARD_SOURCES: &[(&str, &str)] = &[
    ("std:ascii", include_str!("standard/ascii.ceru")),
    ("std:bytes", include_str!("standard/bytes.ceru")),
    (
        "std:bytes::units",
        include_str!("standard/bytes_units.ceru"),
    ),
    ("std:collections", include_str!("standard/collections.ceru")),
    (
        "std:collections::arena",
        include_str!("standard/collections_arena.ceru"),
    ),
    (
        "std:collections::bitset",
        include_str!("standard/collections_bitset.ceru"),
    ),
    (
        "std:collections::deque",
        include_str!("standard/collections_deque.ceru"),
    ),
    (
        "std:collections::fifo",
        include_str!("standard/collections_fifo.ceru"),
    ),
    (
        "std:collections::hash",
        include_str!("standard/collections_hash.ceru"),
    ),
    (
        "std:collections::map",
        include_str!("standard/collections_map.ceru"),
    ),
    (
        "std:collections::ordered",
        include_str!("standard/collections_ordered.ceru"),
    ),
    (
        "std:collections::search",
        include_str!("standard/collections_search.ceru"),
    ),
    (
        "std:collections::select",
        include_str!("standard/collections_select.ceru"),
    ),
    (
        "std:collections::set",
        include_str!("standard/collections_set.ceru"),
    ),
    (
        "std:collections::sort",
        include_str!("standard/collections_sort.ceru"),
    ),
    (
        "std:collections::transform",
        include_str!("standard/collections_transform.ceru"),
    ),
    ("std:db", include_str!("standard/db.ceru")),
    ("std:db::run", include_str!("standard/db_run.ceru")),
    ("std:draw", include_str!("standard/draw.ceru")),
    ("std:draw::batch", include_str!("standard/draw_batch.ceru")),
    ("std:draw::space", include_str!("standard/draw_space.ceru")),
    ("std:env", include_str!("standard/env.ceru")),
    ("std:ffi", include_str!("standard/ffi.ceru")),
    ("std:fs", include_str!("standard/fs.ceru")),
    ("std:fs::bytes", include_str!("standard/fs_bytes.ceru")),
    ("std:gui", include_str!("standard/gui.ceru")),
    ("std:gui::drag", include_str!("standard/gui_drag.ceru")),
    ("std:io", include_str!("standard/io.ceru")),
    ("std:math", include_str!("standard/math.ceru")),
    (
        "std:math::constants",
        include_str!("standard/math_constants.ceru"),
    ),
    ("std:net::https", include_str!("standard/net_https.ceru")),
    ("std:net::tcp", include_str!("standard/net_tcp.ceru")),
    (
        "std:net::tcp::lease",
        include_str!("standard/net_tcp_lease.ceru"),
    ),
    (
        "std:net::tcp::server",
        include_str!("standard/net_tcp_server.ceru"),
    ),
    (
        "std:net::tcp::task",
        include_str!("standard/net_tcp_task.ceru"),
    ),
    ("std:num", include_str!("standard/num.ceru")),
    ("std:num::format", include_str!("standard/num_format.ceru")),
    ("std:num::range", include_str!("standard/num_range.ceru")),
    ("std:num::limits", include_str!("standard/num_limits.ceru")),
    ("std:num::float", include_str!("standard/num_float.ceru")),
    (
        "std:num::float::limits",
        include_str!("standard/num_float_limits.ceru"),
    ),
    ("std:option", include_str!("standard/option.ceru")),
    ("std:path", include_str!("standard/path.ceru")),
    ("std:process", include_str!("standard/process.ceru")),
    (
        "std:process::run",
        include_str!("standard/process_run.ceru"),
    ),
    (
        "std:process::session",
        include_str!("standard/process_session.ceru"),
    ),
    (
        "std:process::task",
        include_str!("standard/process_task.ceru"),
    ),
    ("std:random", include_str!("standard/random.ceru")),
    ("std:result", include_str!("standard/result.ceru")),
    ("std:runtime", include_str!("standard/runtime.ceru")),
    // Keep direct indexing for owned arrays and preserve the call depth of
    // validate_utf8_offset. emit-sources shows both bodies with their own spans.
    (
        "std:string",
        concat!(
            include_str!("standard/string.ceru"),
            "\n// Return -1 for valid UTF-8 or the offset of the first invalid sequence.\n",
            "pub fn validate_utf8_offset(bytes: [u8]) -> i64 ",
            include_str!("standard/utf8_validation.ceru.inc"),
            "\n// Offsets are relative to the first byte of the slice.\n",
            "pub fn validate_utf8_slice(borrow bytes: [u8]) -> i64 ",
            include_str!("standard/utf8_validation.ceru.inc"),
        ),
    ),
    (
        "std:string::edit",
        include_str!("standard/string_edit.ceru"),
    ),
    (
        "std:string::order",
        include_str!("standard/string_order.ceru"),
    ),
    (
        "std:string::scalars",
        include_str!("standard/string_scalars.ceru"),
    ),
    (
        "std:string::split",
        include_str!("standard/string_split.ceru"),
    ),
    ("std:task", include_str!("standard/task.ceru")),
    ("std:test", include_str!("standard/test.ceru")),
    ("std:time", include_str!("standard/time.ceru")),
    ("std:time::units", include_str!("standard/time_units.ceru")),
];

/// Resolve a bundled name to the identifier, version and source used by this compiler.
pub(crate) fn standard_source(name: &str) -> Option<(&'static str, u32, &'static str)> {
    STANDARD_SOURCES
        .iter()
        .find(|(id, _)| *id == name)
        .map(|&(id, text)| (id, 1, text))
}

fn visit(
    index: usize,
    units: &mut Vec<Unit>,
    paths: &mut HashMap<PathBuf, usize>,
    sources: &mut SourceMap,
    depth: usize,
    access: SourceAccess<'_>,
    budget: &mut SourceBudget,
) -> Result<(), Diagnostic> {
    // Keep the existing depth-first registration order without nesting parser
    // calls underneath every ancestor import's Rust stack frame.
    let mut pending = vec![(index, 0usize, depth)];
    while let Some(&(index, next, depth)) = pending.last() {
        let Some(import) = units[index].module.imports.get(next).cloned() else {
            units[index].complete = true;
            pending.pop();
            continue;
        };
        pending.last_mut().unwrap().1 += 1;
        if depth >= 128 {
            return Err(Diagnostic::new(
                "import nesting exceeds 128 files",
                import.span,
            ));
        }
        if units[index].imports.contains_key(&import.alias) {
            return Err(Diagnostic::new(
                format!("duplicate import alias `{}`", import.alias),
                import.span,
            ));
        }
        if Type::from_name(&import.alias).is_some()
            || matches!(
                import.alias.as_str(),
                "infer" | "convert" | "byte_len" | "array_len"
            )
        {
            return Err(Diagnostic::new(
                format!("import alias `{}` is reserved", import.alias),
                import.span,
            ));
        }
        if import.path.starts_with("std:") {
            let Some((identifier, version, text)) = standard_source(&import.path) else {
                return Err(Diagnostic::new(
                    format!("unknown standard module `{}`", import.path),
                    import.span,
                ));
            };
            let mut descend = None;
            let target = if let Some(target) = units.iter().position(|u| {
                matches!(
                    sources.get(u.id).unwrap().kind(),
                    SourceKind::Standard { identifier, .. } if *identifier == import.path
                )
            }) {
                if !units[target].complete {
                    return Err(Diagnostic::new(
                        format!("cyclic import of `{}`", import.path),
                        import.span,
                    ));
                }
                target
            } else {
                let id = sources.add_standard(identifier, version, text);
                let mut tokens = lexer::lex_source(sources.get(id).unwrap())?;
                for token in &mut tokens {
                    if let lexer::TokenKind::Identifier(name) = &mut token.kind {
                        let internal = match (identifier, name.as_str()) {
                            ("std:db::run", "__cerune_db_run") => Some("$db_run"),
                            ("std:process::session", "__cerune_process_session_start") => {
                                Some("$process_session_start")
                            }
                            ("std:process::session", "__cerune_process_session_wait_line") => {
                                Some("$process_session_wait_line")
                            }
                            ("std:process::session", "__cerune_process_session_close_stdin") => {
                                Some("$process_session_close_stdin")
                            }
                            ("std:process::task", "__cerune_process_task_start") => {
                                Some("$process_task_start")
                            }
                            ("std:process::task", "__cerune_process_task_wait") => {
                                Some("$process_task_wait")
                            }
                            ("std:process::task", "__cerune_process_task_status") => {
                                Some("$process_task_status")
                            }
                            ("std:process::task", "__cerune_process_task_cancel") => {
                                Some("$process_task_cancel")
                            }
                            ("std:process::task", "__cerune_process_task_take") => {
                                Some("$process_task_take")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_send") => {
                                Some("$tcp_task_send")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_receive") => {
                                Some("$tcp_task_receive")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_receive_exact") => {
                                Some("$tcp_task_receive_exact")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_wait") => {
                                Some("$tcp_task_wait")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_status") => {
                                Some("$tcp_task_status")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_cancel") => {
                                Some("$tcp_task_cancel")
                            }
                            ("std:net::tcp::task", "__cerune_tcp_task_take") => {
                                Some("$tcp_task_take")
                            }
                            ("std:process::run", "__cerune_process_run") => Some("$process_run"),
                            ("std:net::tcp::lease", "__cerune_tcp_claim") => Some("$tcp_claim"),
                            ("std:net::tcp::lease", "__cerune_tcp_transfer") => {
                                Some("$tcp_transfer")
                            }
                            ("std:net::tcp::lease", "__cerune_tcp_close") => Some("$tcp_close"),
                            ("std:net::tcp::server", "__cerune_tcp_listen") => Some("$tcp_listen"),
                            ("std:net::tcp::server", "__cerune_tcp_accept") => Some("$tcp_accept"),
                            ("std:net::tcp::server", "__cerune_tcp_close_listener") => {
                                Some("$tcp_close_listener")
                            }
                            ("std:ffi", "__cerune_ffi_call_bytes") => Some("$ffi_call_bytes"),
                            ("std:ffi", "__cerune_ffi_call") => Some("$ffi_call"),
                            ("std:net::https", "__cerune_https_get") => Some("$https_get"),
                            ("std:net::tcp", "__cerune_tcp_connect") => Some("$tcp_connect"),
                            ("std:net::tcp", "__cerune_tcp_connect_tls") => {
                                Some("$tcp_connect_tls")
                            }
                            ("std:net::tcp", "__cerune_tcp_send") => Some("$tcp_send"),
                            ("std:net::tcp", "__cerune_tcp_receive") => Some("$tcp_receive"),
                            ("std:net::tcp", "__cerune_tcp_receive_exact") => {
                                Some("$tcp_receive_exact")
                            }
                            ("std:net::tcp", "__cerune_tcp_disconnect") => Some("$tcp_disconnect"),
                            ("std:fs::bytes", "__cerune_file_read_bytes") => {
                                Some("$file_read_bytes")
                            }
                            ("std:fs::bytes", "__cerune_file_write_bytes_new") => {
                                Some("$file_write_bytes_new")
                            }
                            ("std:fs", "__cerune_file_read_text") => Some("$file_read_text"),
                            ("std:fs", "__cerune_file_write_new") => Some("$file_write_new"),
                            ("std:io", "__cerune_read_line_utf8") => Some("$read_line"),
                            ("std:time", "__cerune_monotonic_ns") => Some("$monotonic_ns"),
                            ("std:env", "__cerune_arg_count") => Some("$arg_count"),
                            ("std:env", "__cerune_arg_get") => Some("$arg_get"),
                            ("std:num" | "std:num::float", "__cerune_string_byte_at") => {
                                Some("$string_byte_at")
                            }
                            ("std:string", "__cerune_string_byte_at") => Some("$string_byte_at"),
                            ("std:string", "__cerune_string_from_utf8_bytes") => {
                                Some("$string_from_utf8_bytes")
                            }
                            _ => None,
                        };
                        if let Some(internal) = internal {
                            *name = internal.into();
                        }
                    }
                }
                let module = parser::parse_module(tokens)?;
                let target = units.len();
                units.push(Unit {
                    id,
                    path: PathBuf::new(),
                    module,
                    imports: HashMap::new(),
                    complete: false,
                });
                descend = Some(target);
                target
            };
            units[index].imports.insert(
                import.alias,
                ImportedModule {
                    target,
                    public: import.public,
                },
            );
            if let Some(target) = descend {
                pending.push((target, 0, depth + 1));
            }
            continue;
        }
        if matches!(access, SourceAccess::Memory)
            || matches!(
                sources.get(units[index].id).unwrap().kind(),
                SourceKind::Standard { .. }
            )
        {
            return Err(Diagnostic::new(
                "relative imports require modules::load with an entry file",
                import.span,
            ));
        }
        let package_import = import.path.starts_with("pkg:");
        if package_import && !matches!(access, SourceAccess::Project(..)) {
            return Err(Diagnostic::new(
                "package imports require a project",
                import.span,
            ));
        }
        if !package_import
            && (import.path.is_empty()
                || import.path.starts_with('/')
                || import.path.contains(['\\', ':'])
                || import.path.chars().any(char::is_control)
                || !import.path.ends_with(".ceru"))
        {
            return Err(Diagnostic::new(
                "import path must be a relative .ceru path using forward slashes",
                import.span,
            ));
        }
        let from = &units[index].path;
        let path = match access {
            SourceAccess::Project(files, _) => files.resolve_import(from, &import.path),
            _ => access.resolve(&from.parent().unwrap().join(&import.path)),
        }
        .map_err(|e| {
            Diagnostic::new(format!("cannot import `{}`: {e}", import.path), import.span)
        })?;
        let mut descend = None;
        let target = if let Some(&target) = paths.get(&path) {
            if !units[target].complete {
                return Err(Diagnostic::new(
                    format!("cyclic import of `{}`", import.path),
                    import.span,
                ));
            }
            target
        } else {
            let text = budget.read(|| access.reader(&path, false)).map_err(|e| {
                Diagnostic::new(format!("cannot import `{}`: {e}", import.path), import.span)
            })?;
            // リンク名側の親へ結び付けず、診断も実際に読んだファイルを指します。
            // Keep the OS path for opening the file and resolving its imports.
            // Project records hash the portable name used in the manifest and lock.
            let name = match access {
                SourceAccess::Project(..) if std::path::MAIN_SEPARATOR != '/' => path
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
                _ => path.to_string_lossy().into_owned(),
            };
            let id = sources.add(name, text);
            let tokens = lexer::lex_source(sources.get(id).unwrap())?;
            let module = access.parse_user_file(&path, id, tokens, false)?;
            if let Some(statement) = module.program.items.iter().find_map(|item| {
                if let Item::Statement(s) = item {
                    Some(s)
                } else {
                    None
                }
            }) {
                return Err(Diagnostic::new(
                    "imported files may contain only imports, types, functions, and constants; call initialization explicitly",
                    statement.span,
                ));
            }
            let target = units.len();
            paths.insert(path.clone(), target);
            units.push(Unit {
                id,
                path,
                module,
                imports: HashMap::new(),
                complete: false,
            });
            descend = Some(target);
            target
        };
        units[index].imports.insert(
            import.alias,
            ImportedModule {
                target,
                public: import.public,
            },
        );
        if let Some(target) = descend {
            pending.push((target, 0, depth + 1));
        }
    }
    Ok(())
}

pub(crate) fn json(text: &str) -> String {
    use std::fmt::Write;
    let mut result = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c <= '\u{1f}' => write!(result, "\\u{:04x}", c as u32).unwrap(),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

/// メモリ中の入口と同梱標準モジュールだけを解決し、ファイルI/Oを行いません。
pub fn from_source(text: &str) -> Result<Compilation, LoadError> {
    from_tokens("<memory>", text, lexer::lex(text), None)
}

/// Check one REPL submission against the selected spellings before resolving bundled imports.
pub fn from_repl_source(
    text: &str,
    syntax: crate::project::Syntax,
) -> Result<Compilation, LoadError> {
    from_tokens("<memory>", text, lexer::lex(text), Some(syntax))
}

fn from_tokens(
    name: &str,
    text: &str,
    tokens: Result<Vec<lexer::Token>, Diagnostic>,
    repl_syntax: Option<crate::project::Syntax>,
) -> Result<Compilation, LoadError> {
    let mut sources = SourceMap::new();
    let id = sources.add(name, text);
    let result = (|| {
        let mut tokens = tokens?;
        let modular = tokens
            .iter()
            .any(|t| matches!(t.kind, lexer::TokenKind::Import | lexer::TokenKind::Pub));
        if modular {
            for token in &mut tokens {
                token.span = token.span.with_source(id);
            }
        }
        let module = if let Some(profile) = repl_syntax {
            let (module, syntax) = parser::parse_module_with_syntax(tokens)?;
            profile.check_repl(&syntax)?;
            module
        } else {
            parser::parse_module(tokens)?
        };
        if !modular {
            return Ok((resolve_local(module)?, false));
        }
        let mut units = vec![Unit {
            id,
            path: PathBuf::new(),
            module,
            imports: HashMap::new(),
            complete: false,
        }];
        visit(
            0,
            &mut units,
            &mut HashMap::new(),
            &mut sources,
            0,
            SourceAccess::Memory,
            &mut SourceBudget::new(LoadLimits::default()),
        )?;
        let resolved = resolve::resolve(&units, &sources)?;
        Ok((resolved, true))
    })();
    match result {
        Ok((
            resolve::Resolved {
                program,
                declarations,
                type_aliases,
            },
            modular,
        )) => Ok(Compilation {
            dependency_lock_sha256: None,
            declarations,
            type_aliases,
            sources,
            program,
            entry: id,
            modular,
        }),
        Err(diagnostic) => Err(LoadError {
            diagnostic,
            sources,
            entry: Some(id),
        }),
    }
}

pub(crate) fn parse_inline(text: &str) -> Result<(Program, SourceMap), Diagnostic> {
    parse_inline_at("<memory>", text)
        .map(|(program, sources)| (program, sources.unwrap_or_default()))
        .map_err(|e| e.diagnostic)
}

/// Parse one in-memory entry and its bundled imports. The name is for display only.
/// Plain input keeps anonymous spans. An import assigns file 1 to the entry.
pub fn parse_inline_with_sources(
    name: &str,
    text: &str,
) -> Result<(Program, SourceMap), LoadError> {
    let (program, sources) = parse_inline_at(name, text)?;
    Ok((
        program,
        sources.unwrap_or_else(|| SourceMap::with_anonymous(name, text)),
    ))
}

// With no imports, compile() can skip copying the source text.
fn parse_inline_at(name: &str, text: &str) -> Result<(Program, Option<SourceMap>), LoadError> {
    let error = |diagnostic| LoadError {
        diagnostic,
        sources: SourceMap::with_anonymous(name, text),
        entry: Some(SourceId::ANONYMOUS),
    };
    let tokens = lexer::lex(text).map_err(error)?;
    if tokens
        .iter()
        .any(|t| matches!(t.kind, lexer::TokenKind::Import))
    {
        let app = from_tokens(name, text, Ok(tokens), None)?;
        Ok((app.program, Some(app.sources)))
    } else {
        Ok((parser::parse(tokens).map_err(error)?, None))
    }
}

// The first table in each guide lists the bundled imports in column two.
#[test]
fn documented_imports_match_the_compiler_registry() {
    let mut expected: Vec<_> = STANDARD_SOURCES.iter().map(|&(name, _)| name).collect();
    expected.sort_unstable();
    for lang in ["ja", "en"] {
        for guide in ["standard-modules", "runtime-roadmap"] {
            let path = format!("docs/design/{guide}.{lang}.md");
            let text = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&path),
            )
            .unwrap();
            let mut names = Vec::new();
            let rows = text
                .lines()
                .skip_while(|s| !s.starts_with('|'))
                .take_while(|s| s.starts_with('|'))
                .skip(2);
            for row in rows {
                let cell = row.split('|').nth(2).expect("module column");
                for name in cell.split('`').skip(1).step_by(2) {
                    names.push(if guide == "runtime-roadmap" {
                        format!("std:{name}")
                    } else {
                        name.to_owned()
                    });
                }
            }
            names.sort_unstable();
            assert_eq!(names, expected, "{path}");
        }
    }
}
