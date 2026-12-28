//! Expand each deferred call on the paths that leave its lexical scope.
//! There is no runtime registry. Argument expressions are ordinary immutable
//! bindings, so the same type, copy and ownership rules apply on every route.
use super::*;
use crate::source::Span;

pub(super) struct Deferred {
    function: FunctionId,
    name: String,
    arguments: Vec<Parameter>,
    span: Span,
}

// Branches ending in return can otherwise multiply a short list of calls
// into a quadratic number of HIR nodes, even for very small source files.
const MAX_EXIT_NODES: usize = 65_536;

impl Builder<'_> {
    pub(super) fn sequence<'s>(
        &mut self,
        statements: impl Iterator<Item = &'s ast::Stmt>,
    ) -> Result<Vec<Statement>, Diagnostic> {
        let start = self.deferred.len();
        let mut body = Vec::new();
        let mut exits = false;
        for statement in statements {
            use ast::StmtKind as S;
            match &statement.kind {
                S::Block(items) => {
                    body.extend(self.with_scope(|b| b.build_statements(items))?);
                }
                S::ForEach {
                    mode, header_span, ..
                } => {
                    body.extend(
                        self.with_scope(|b| b.build_iteration(statement, mode, *header_span))?,
                    );
                }
                S::Defer { value } => self.register(value, statement.span, &mut body)?,
                S::Return { .. } if !self.deferred.is_empty() => {
                    self.return_after_calls(statement, &mut body)?;
                }
                S::Break | S::Continue => {
                    self.emit_calls(self.loop_base, &mut body)?;
                    body.push(self.build_statement(statement)?);
                }
                _ => body.push(self.build_statement(statement)?),
            }
            if self.deferred.len() > start && !exits {
                exits = semantic::statements_exit(std::slice::from_ref(statement));
            }
        }
        if !exits {
            self.emit_calls(start, &mut body)?;
        }
        self.deferred.truncate(start);
        Ok(body)
    }

    pub(super) fn loop_body(
        &mut self,
        statements: &[ast::Stmt],
    ) -> Result<Vec<Statement>, Diagnostic> {
        let outer = std::mem::replace(&mut self.loop_base, self.deferred.len());
        let result = self.with_scope(|b| b.build_statements(statements));
        self.loop_base = outer;
        result
    }

    fn register(
        &mut self,
        value: &ast::Expr,
        span: Span,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let ast::ExprKind::Call {
            name,
            name_span,
            arguments,
        } = &value.kind
        else {
            return Err(Diagnostic::new("defer expects a void function call", span));
        };
        let (function, values) = self.build_call(name, *name_span, arguments, &self.scopes)?;
        let arguments = values
            .into_iter()
            .map(|v| self.capture(v, "arg", body))
            .collect();
        self.deferred.push(Deferred {
            function,
            name: name.clone(),
            arguments,
            span,
        });
        Ok(())
    }

    fn capture(&mut self, value: Expr, role: &str, body: &mut Vec<Statement>) -> Parameter {
        let id = self.allocate_binding_id();
        // Every non-stopping path hands this binding to exactly one call
        // or return. Carry its ID through lowering, never infer this from a name.
        self.transfers.insert(id);
        let name = format!("$defer_{role}_{}", id.0);
        let span = value.span;
        let ty = value.ty.clone();
        body.push(Statement {
            id: self.allocate_node_id(),
            span,
            kind: StatementKind::Binding {
                borrowed: false,
                mutable: false,
                id,
                name: name.clone(),
                ty: ty.clone(),
                value,
            },
        });
        Parameter {
            borrow: None,
            id,
            name,
            ty,
            span,
        }
    }

    fn read_saved(&self, p: &Parameter) -> Expr {
        Expr {
            id: self.allocate_node_id(),
            ty: p.ty.clone(),
            span: p.span,
            kind: ExprKind::Variable {
                id: p.id,
                name: p.name.clone(),
            },
        }
    }

    fn return_after_calls(
        &mut self,
        statement: &ast::Stmt,
        body: &mut Vec<Statement>,
    ) -> Result<(), Diagnostic> {
        let mut ret = self.build_statement(statement)?;
        if let StatementKind::Return { value } = &mut ret.kind
            && let Some(expr) = value.take()
        {
            // Evaluate before cleanup, including any output or runtime stop.
            let saved = self.capture(expr, "result", body);
            *value = Some(self.read_saved(&saved));
        }
        self.emit_calls(0, body)?;
        body.push(ret);
        Ok(())
    }

    fn emit_calls(&mut self, start: usize, body: &mut Vec<Statement>) -> Result<(), Diagnostic> {
        for call in self.deferred[start..].iter().rev() {
            self.exit_nodes += 1 + call.arguments.len();
            if self.exit_nodes > MAX_EXIT_NODES {
                return Err(Diagnostic::new(
                    "defer expansion exceeds 65536 calls and argument reads",
                    call.span,
                ));
            }
            body.push(Statement {
                id: self.allocate_node_id(),
                span: call.span,
                kind: StatementKind::Call {
                    function_id: call.function,
                    function_name: call.name.clone(),
                    arguments: call.arguments.iter().map(|p| self.read_saved(p)).collect(),
                },
            });
        }
        Ok(())
    }
}

#[test]
fn expansion_budget_counts_calls_and_reads_across_exits() {
    let src = "fn done(n:i64)->void {print(n);} defer done(3);";
    let ast = crate::parser::parse(crate::lexer::lex(src).unwrap()).unwrap();
    let model = semantic::analyze(&ast).unwrap();
    let Some(ast::Item::Statement(stmt)) = ast.items.last() else {
        panic!("expected a top-level registration");
    };
    let mut builder = Builder::new(&ast, &model);
    builder.exit_nodes = MAX_EXIT_NODES - 2;
    builder.sequence(std::iter::once(stmt)).unwrap();
    assert_eq!(builder.exit_nodes, MAX_EXIT_NODES);
    assert!(builder.deferred.is_empty());

    builder.exit_nodes = MAX_EXIT_NODES - 1;
    let error = builder.sequence(std::iter::once(stmt)).unwrap_err();
    assert!(error.message().contains("defer expansion"));
    assert_eq!(error.primary_span(), Some(stmt.span));
}
