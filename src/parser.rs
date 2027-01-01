mod bindings;
mod limits;
mod receiver;
mod selection;
mod tuples;
pub use limits::{MAX_EXPRESSION_DEPTH, MAX_SYNTAX_NESTING};

use crate::ast::{
    AssignmentProjection, AssignmentTarget, BinaryOp, Expr, ExprKind, FieldDefinition, FieldValue,
    FunctionDefinition, Item, IterationBinding, Parameter, Program, ReturnTypeRef, Stmt, StmtKind,
    Type, TypeDefinition, TypeRef, TypeRefKind, TypeSpec, UnaryOp,
};
use crate::ast::{GenericArgument, GenericCall, GenericParameter, TypeConstraint};
use crate::diagnostic::Diagnostic;
use crate::lexer::{Token, TokenKind};
use crate::source::{ConversionSyntax, SourceId, Span};
use crate::types::ConversionMode;

type ParseResult<T> = Result<T, Diagnostic>;

/// ファイル単位の宣言。名前解決後にだけ従来の共通ASTへ渡します。
#[derive(Debug, Clone)]
pub struct Module {
    pub program: Program,
    pub imports: Vec<Import>,
    pub exports: Vec<(String, Span)>,
}

#[derive(Debug, Clone)]
pub struct Import {
    pub public: bool,
    pub path: String,
    pub alias: String,
    pub span: Span,
}

pub fn parse(tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    let module = parse_module(tokens)?;
    if let Some(import) = module.imports.first() {
        return Err(Diagnostic::new(
            "imports require modules::load with an entry file",
            import.span,
        ));
    }
    if let Some((_, span)) = module.exports.first() {
        return Err(Diagnostic::new(
            "public declarations require modules::load with an entry file",
            *span,
        ));
    }
    Ok(module.program)
}

/// Source spelling of a binding; not part of its execution semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingSyntax {
    /// Starts at the optional let, mut, binding name, tuple pattern or variant path.
    pub start: Span,
    pub let_span: Option<Span>,
    /// Present only where the source selects type inference.
    pub inference: Option<InferenceSyntax>,
}

/// In `x: = 1` only the colon is present. In `x: infer = 1` both spans are present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InferenceSyntax {
    pub colon: Span,
    pub keyword: Option<Span>,
}

/// A nonempty function or control-flow body with a choice of delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSyntax {
    pub open: Span,
    pub close: Span,
    pub indented: bool,
    /// A binding-else fallback needs a trailing semicolon only in braces.
    pub binding_else: bool,
}

/// For `point.shift(dx)`, record the full call, `point`, and `shift`
/// before passing the first argument to the ordinary function call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiverSyntax {
    pub call: Span,
    pub receiver: Span,
    pub name: Span,
}

/// Only parentheses around an entire if/while condition are style choices.
/// A constructor can need the innermost pair to distinguish it from the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionSyntax {
    pub span: Span,
    pub optional: Vec<(Span, Span)>,
    pub required: bool,
}

impl ConditionSyntax {
    pub fn parenthesized(&self) -> bool {
        self.required || !self.optional.is_empty()
    }
}

/// A named function whose body is exactly one value-returning statement.
/// The opening token is `{`, `:` or `=>`. Both forms end the value with `;`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionBodySyntax {
    pub open: Span,
    pub semicolon: Span,
    pub expression: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SourceSyntax {
    pub function_bodies: Vec<FunctionBodySyntax>,
    pub receiver_calls: Vec<ReceiverSyntax>,
    pub conditions: Vec<ConditionSyntax>,
    /// Closing order, including nested blocks that end at the same byte.
    pub blocks: Vec<BlockSyntax>,
    pub bindings: Vec<BindingSyntax>,
    /// Opening brackets of array literals, excluding indices, types and captures.
    pub array_literals: Vec<Span>,
    /// Opening braces belonging to values, match patterns, or enum payloads.
    pub inline_braces: Vec<Span>,
    /// Generic/conversion angle delimiters, distinguished from comparisons.
    pub type_angles: Vec<Span>,
    /// The prefix in `fn(borrow [T])` needs a space even though `borrow[i]` is an index.
    pub function_type_borrows: Vec<Span>,
}

/// Parse one source without resolving imports, retaining formatting information.
pub fn parse_module_with_syntax(tokens: Vec<Token>) -> Result<(Module, SourceSyntax), Diagnostic> {
    parse_module_inner(tokens)
}

pub fn parse_module(tokens: Vec<Token>) -> Result<Module, Diagnostic> {
    parse_module_inner(tokens).map(|(module, _)| module)
}

fn parse_module_inner(tokens: Vec<Token>) -> Result<(Module, SourceSyntax), Diagnostic> {
    let mut parser = parser_for(tokens)?;
    let module = parser.parse_program()?;
    Ok((module, parser.syntax))
}

/// Parse the source range recorded for a named function value in a saved image.
/// Type arguments use the ordinary parser, including nested `>>` and tuple spans.
pub(crate) fn parse_function_reference(tokens: &[Token]) -> ParseResult<Expr> {
    let Some(last) = tokens.last() else {
        return Err(Diagnostic::new(
            "missing function reference",
            Span::new(0, 0),
        ));
    };
    let end = last.span.end();
    let mut input = tokens.to_vec();
    input.push(Token {
        kind: TokenKind::Eof,
        span: Span::in_source(last.span.source_id(), end, end),
    });
    let mut parser = parser_for(input)?;
    let start = parser.peek().span.start();
    while parser.peek().kind == TokenKind::LeftParen {
        parser.advance();
    }
    let groups = parser.current;
    if parser.peek().kind != TokenKind::Fn
        || !matches!(parser.peek_next().kind, TokenKind::Identifier(_))
    {
        return Err(parser.error("expected a named function reference".into()));
    }
    let mut reference = parser.parse_primary()?;
    for _ in 0..groups {
        parser.expect_simple(TokenKind::RightParen)?;
    }
    if parser.current != tokens.len() {
        return Err(parser.error("unexpected tokens after function reference".into()));
    }
    reference.span = parser.span(start, end);
    Ok(reference)
}

fn parser_for(tokens: Vec<Token>) -> ParseResult<Parser> {
    let source_id = tokens
        .first()
        .map_or(SourceId::ANONYMOUS, |token| token.span.source_id());
    if let Some(token) = tokens
        .iter()
        .find(|token| token.span.source_id() != source_id)
    {
        return Err(Diagnostic::new(
            "cannot parse tokens from different source files together",
            token.span,
        ));
    }
    limits::delimiters(&tokens)?;
    Ok(Parser {
        source_id,
        tokens,
        current: 0,
        expression_nesting: 0,
        type_nesting: 0,
        lookahead_splits: None,
        block_nesting: 0,
        allow_construct: true,
        used_constructor: false,
        last_group: None,
        closures: Vec::new(),
        syntax: SourceSyntax::default(),
    })
}

#[derive(Clone, Copy)]
enum Body {
    Statements,
    BindingElse,
    Braced,
}

struct Parser {
    source_id: SourceId,
    tokens: Vec<Token>,
    current: usize,
    expression_nesting: usize,
    type_nesting: usize,
    lookahead_splits: Option<Vec<(usize, Token)>>,
    block_nesting: usize,
    allow_construct: bool,
    used_constructor: bool,
    last_group: Option<ConditionSyntax>,
    closures: Vec<FunctionDefinition>,
    syntax: SourceSyntax,
}

impl Parser {
    fn span(&self, start: usize, end: usize) -> Span {
        Span::in_source(self.source_id, start, end)
    }
    fn parse_program(&mut self) -> ParseResult<Module> {
        let mut items = Vec::new();
        let mut imports = Vec::new();
        let mut exports = Vec::new();

        while !matches!(&self.peek().kind, TokenKind::Eof) {
            let start = self.peek().span.start();
            let public = matches!(self.peek().kind, TokenKind::Pub);
            if public {
                self.advance();
            }
            if matches!(self.peek().kind, TokenKind::Import) {
                if !items.is_empty() {
                    return Err(
                        self.error("imports must precede definitions and statements".into())
                    );
                }
                self.advance();
                let token = self.advance().clone();
                let TokenKind::String(path) = token.kind else {
                    return Err(Diagnostic::new(
                        "expected a quoted relative import path",
                        token.span,
                    ));
                };
                self.expect_simple(TokenKind::As)?;
                let (alias, _) = self.expect_identifier()?;
                let end = self.expect_simple(TokenKind::Semicolon)?.end();
                imports.push(Import {
                    public,
                    path,
                    alias,
                    span: self.span(start, end),
                });
                continue;
            }
            if self.peek().kind == TokenKind::Const && self.starts_extern(1) {
                return Err(self.error("external functions cannot be declared const fn".into()));
            }
            let external = if self.starts_extern(0) {
                self.advance();
                let abi = self.advance().clone();
                if !matches!(&abi.kind, TokenKind::String(name) if name == "C") {
                    return Err(Diagnostic::new(
                        "expected the C calling convention",
                        abi.span,
                    ));
                }
                if matches!(&self.peek().kind, TokenKind::Identifier(word) if word == "from") {
                    if public {
                        return Err(self.error(
                            "use pub on individual functions inside an extern group".into(),
                        ));
                    }
                    self.advance();
                    self.parse_external_group(&mut items, &mut exports)?;
                    continue;
                }
                if !self.starts_function() {
                    return Err(self.error("expected fn or from after extern ABI".into()));
                }
                Some(start)
            } else {
                None
            };
            if self.starts_function() {
                let function = self.parse_function_definition(external)?;
                if public {
                    exports.push((function.name.clone(), function.name_span));
                }
                items.push(Item::FunctionDefinition(function));
                continue;
            }
            if public {
                if !matches!(
                    self.peek().kind,
                    TokenKind::Type | TokenKind::Const | TokenKind::Enum
                ) {
                    return Err(self.error(
                        "pub is only supported on imports, functions, types, enums, and constants"
                            .into(),
                    ));
                }
                let token = self.peek_next().clone();
                if let TokenKind::Identifier(name) = token.kind {
                    exports.push((name, token.span));
                }
            }
            if matches!(&self.peek().kind, TokenKind::Enum) {
                items.push(Item::TypeDefinition(self.parse_enum_definition()?));
            } else if matches!(&self.peek().kind, TokenKind::Const) {
                items.push(Item::ConstantDefinition(self.parse_constant_definition()?));
            } else if matches!(&self.peek().kind, TokenKind::Type) {
                items.push(self.parse_type_definition()?);
            } else {
                items.push(Item::Statement(self.parse_statement()?));
            }
        }

        items.extend(self.closures.drain(..).map(Item::FunctionDefinition));
        Ok(Module {
            program: Program { items },
            imports,
            exports,
        })
    }

    fn starts_function(&self) -> bool {
        self.peek().kind == TokenKind::Fn
            || (self.peek().kind == TokenKind::Const && self.peek_next().kind == TokenKind::Fn)
    }

    // `extern` is also a valid identifier, as in `const extern: i64 = 1;`.
    fn starts_extern(&self, offset: usize) -> bool {
        matches!(&self.peek_n(offset).kind, TokenKind::Identifier(word) if word == "extern")
            && matches!(self.peek_n(offset + 1).kind, TokenKind::String(_))
    }

    // Keep source names local to the module. Only the host registration
    // includes the group, so an import alias cannot redirect a call.
    fn parse_external_group(
        &mut self,
        items: &mut Vec<Item>,
        exports: &mut Vec<(String, Span)>,
    ) -> ParseResult<()> {
        let group = self.advance().clone();
        let TokenKind::String(prefix) = group.kind else {
            return Err(Diagnostic::new(
                "expected a quoted FFI group name",
                group.span,
            ));
        };
        let mut bytes = prefix.bytes();
        if !matches!(bytes.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
            || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Diagnostic::new(
                "expected an FFI group name like \"kernel32\" or \"posix\"",
                group.span,
            ));
        }
        self.expect_simple(TokenKind::LeftBrace)?;
        if matches!(self.peek().kind, TokenKind::RightBrace) {
            return Err(self.error("expected at least one function in an extern group".into()));
        }
        while !matches!(self.peek().kind, TokenKind::RightBrace) {
            let start = self.peek().span.start();
            let public = matches!(self.peek().kind, TokenKind::Pub);
            if public {
                self.advance();
            }
            if !self.starts_function() {
                return Err(self.error("expected an external function declaration".into()));
            }
            let mut function = self.parse_function_definition(Some(start))?;
            let limit = crate::runtime::ffi::MAX_NAME_BYTES;
            if prefix.len() + 2 + function.name.len() > limit {
                return Err(Diagnostic::new(
                    format!("FFI group::function name exceeds {limit} bytes"),
                    function.name_span,
                ));
            }
            function.external = Some(format!("{prefix}::{}", function.name));
            if public {
                exports.push((function.name.clone(), function.name_span));
            }
            items.push(Item::FunctionDefinition(function));
        }
        self.advance();
        Ok(())
    }

    fn parse_enum_definition(&mut self) -> ParseResult<TypeDefinition> {
        let start = self.advance().span.start();
        let (name, name_span) = self.expect_identifier()?;
        let generic_parameters = self.parse_type_parameters("enum")?;
        self.expect_simple(TokenKind::LeftBrace)?;
        let mut variants = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RightBrace) {
            let (variant, variant_span) = self.expect_identifier()?;
            let mut fields = Vec::new();
            let mut end = variant_span.end();
            if matches!(self.peek().kind, TokenKind::LeftBrace) {
                let opening = self.advance().span;
                self.syntax.inline_braces.push(opening);
                while !matches!(self.peek().kind, TokenKind::RightBrace) {
                    let (field, span) = self.expect_identifier()?;
                    self.expect_simple(TokenKind::Colon)?;
                    let type_ref = self.parse_type_ref()?;
                    if type_ref.is_named("infer") {
                        return Err(Diagnostic::new(
                            "variant fields require an explicit type",
                            type_ref.span,
                        ));
                    }
                    fields.push(FieldDefinition {
                        name: field,
                        name_span: span,
                        span: self.span(span.start(), type_ref.span.end()),
                        type_ref,
                        default: None,
                    });
                    if !matches!(self.peek().kind, TokenKind::Comma) {
                        break;
                    }
                    self.advance();
                }
                end = self.expect_simple(TokenKind::RightBrace)?.end();
            }
            variants.push(crate::ast::VariantDefinition {
                name: variant,
                name_span: variant_span,
                fields,
                span: self.span(variant_span.start(), end),
            });
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        let end = self.expect_simple(TokenKind::RightBrace)?.end();
        if variants.is_empty() {
            return Err(Diagnostic::new(
                "enum must have at least one variant",
                self.span(start, end),
            ));
        }
        Ok(TypeDefinition {
            name,
            name_span,
            fields: Vec::new(),
            generic_parameters,
            variants: Some(variants),
            span: self.span(start, end),
        })
    }

    fn parse_match(&mut self) -> ParseResult<Stmt> {
        let (start, value, arms, end) = self.parse_match_parts(false)?;
        Ok(Stmt {
            kind: StmtKind::Match { value, arms },
            span: self.span(start, end),
        })
    }
    fn parse_variant_path(&mut self) -> ParseResult<(String, Span, Vec<TypeRef>)> {
        let (mut variant, mut variant_span) = self.expect_path()?;
        let mut type_arguments = Vec::new();
        if matches!(self.peek().kind, TokenKind::ColonColon) {
            self.advance();
            type_arguments = self.parse_type_arguments()?;
            (variant, variant_span) = self.variant_suffix(variant, variant_span)?;
        }
        Ok((variant, variant_span, type_arguments))
    }

    fn parse_pattern(&mut self) -> ParseResult<crate::ast::MatchArm> {
        let (variant, variant_span, type_arguments) = self.parse_variant_path()?;
        let opening = self.expect_simple(TokenKind::LeftBrace)?;
        self.syntax.inline_braces.push(opening);
        let mut fields = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RightBrace) {
            let (name, name_span) = self.expect_identifier()?;
            self.expect_simple(TokenKind::Colon)?;
            let binding = self.tuple_pattern_item()?;
            fields.push(crate::ast::PatternField {
                name,
                name_span,
                binding,
            });
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        let closing = self.expect_simple(TokenKind::RightBrace)?;

        Ok(crate::ast::MatchArm {
            variant,
            variant_span,
            fields,
            type_arguments,
            guard: None,
            result: None,
            body: Vec::new(),
            span: self.span(variant_span.start(), closing.end()),
        })
    }

    fn parse_binding_else(&mut self) -> ParseResult<Stmt> {
        let start = self.binding_start();
        if self.block_nesting == 0 {
            return Err(Diagnostic::new(
                "binding-else requires an enclosing block",
                self.peek().span,
            ));
        }
        let arm = Box::new(self.parse_pattern()?);
        self.expect_simple(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        let else_span = self.expect_simple(TokenKind::Else)?;
        let indented = self.peek().kind == TokenKind::Indent;
        let (otherwise, close) = self.parse_block_with(Body::BindingElse, std::iter::empty())?;
        let end = if indented {
            close
        } else {
            self.expect_simple(TokenKind::Semicolon)?.end()
        };
        Ok(Stmt {
            kind: StmtKind::BindingElse {
                value,
                arm,
                otherwise,
                else_span,
            },
            span: self.span(start, end),
        })
    }

    fn parse_match_parts(
        &mut self,
        expression: bool,
    ) -> ParseResult<(usize, Expr, Vec<crate::ast::MatchArm>, usize)> {
        let start = self.advance().span.start();
        let (value, _) = self.parse_expression_with_constructors(false)?;
        self.expect_simple(TokenKind::LeftBrace)?;
        let mut arms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RightBrace) {
            let mut arm = self.parse_pattern()?;
            let guard = if matches!(self.peek().kind, TokenKind::If) {
                self.advance();
                Some(self.parse_expression()?)
            } else {
                None
            };
            self.expect_simple(TokenKind::FatArrow)?;
            let (body, result, end) = if expression {
                let value = self.parse_expression()?;
                let end = value.span.end();
                (Vec::new(), Some(Box::new(value)), end)
            } else {
                let (body, end) = self.parse_block_with(
                    Body::Braced,
                    arm.bindings().into_iter().map(|(name, _)| name),
                )?;
                (body, None, end)
            };
            arm.guard = guard;
            arm.result = result;
            arm.body = body;
            arm.span = self.span(arm.variant_span.start(), end);
            arms.push(arm);
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        let end = self.expect_simple(TokenKind::RightBrace)?.end();
        Ok((start, value, arms, end))
    }

    fn parse_constant_definition(&mut self) -> ParseResult<crate::ast::ConstantDefinition> {
        let start = self.advance().span.start();
        let (name, name_span) = self.expect_identifier()?;
        self.expect_simple(TokenKind::Colon)?;
        let type_ref = self.parse_type_ref()?;
        if type_ref.is_named("infer") {
            return Err(Diagnostic::new(
                "constants require an explicit type",
                type_ref.span,
            ));
        }
        self.expect_simple(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        let end = self.expect_simple(TokenKind::Semicolon)?.end();
        Ok(crate::ast::ConstantDefinition {
            name,
            name_span,
            type_ref,
            value,
            span: self.span(start, end),
        })
    }

    fn parse_type_parameters(&mut self, kind: &str) -> ParseResult<Vec<GenericParameter>> {
        let params = self.parse_generic_parameters()?;
        if let Some(p) = params.iter().find(|p| p.length) {
            return Err(Diagnostic::new(
                format!("{kind} parameters must be types"),
                p.span,
            ));
        }
        Ok(params)
    }

    fn parse_type_definition(&mut self) -> ParseResult<Item> {
        let start = self.advance().span.start();
        let (name, name_span) = self.expect_identifier()?;
        let generic_parameters = self.parse_type_parameters("type")?;
        if self.peek().kind == TokenKind::Equal {
            self.advance();
            let target = self.parse_type_ref()?;
            let end = self.expect_simple(TokenKind::Semicolon)?.end();
            return Ok(Item::TypeAlias(crate::ast::TypeAlias {
                name,
                name_span,
                generic_parameters,
                target,
                span: self.span(start, end),
            }));
        }
        let opening = self.expect_simple(TokenKind::LeftBrace)?;

        if matches!(&self.peek().kind, TokenKind::RightBrace) {
            let closing = self.advance().span;
            return Err(Diagnostic::new(
                "product type must have at least one field",
                self.span(opening.start(), closing.end()),
            ));
        }

        let mut fields = Vec::new();

        loop {
            let (field_name, field_name_span) = self.expect_identifier()?;
            self.expect_simple(TokenKind::Colon)?;
            let type_ref = self.parse_type_ref()?;

            if type_ref.is_named("infer") {
                return Err(Diagnostic::new(
                    "product type fields require an explicit type",
                    type_ref.span,
                ));
            }

            let default = if matches!(&self.peek().kind, TokenKind::Equal) {
                self.advance();
                Some(self.parse_expression()?)
            } else {
                None
            };
            let end = default
                .as_ref()
                .map_or(type_ref.span.end(), |value| value.span.end());

            fields.push(FieldDefinition {
                name: field_name,
                name_span: field_name_span,
                type_ref,
                default,
                span: self.span(field_name_span.start(), end),
            });

            if matches!(&self.peek().kind, TokenKind::Comma) {
                self.advance();
                if matches!(&self.peek().kind, TokenKind::RightBrace) {
                    break;
                }
            } else {
                break;
            }
        }

        let closing = self.expect_simple(TokenKind::RightBrace)?;

        Ok(Item::TypeDefinition(TypeDefinition {
            generic_parameters,
            variants: None,
            name,
            name_span,
            fields,
            span: self.span(start, closing.end()),
        }))
    }

    // Lift the body into its own source function. Its only access to
    // surrounding locals is through the parameters explicitly listed in [].
    fn parse_closure(&mut self, keyword: Span) -> ParseResult<Expr> {
        self.expect_simple(TokenKind::LeftBracket)?;
        let mut parameters = self.parse_parameters(TokenKind::RightBracket)?;
        let captured = parameters.len();
        self.expect_simple(TokenKind::LeftParen)?;
        parameters.extend(self.parse_parameters(TokenKind::RightParen)?);
        self.expect_simple(TokenKind::Arrow)?;
        let return_type = self.parse_result_type()?;
        let (body, end) =
            self.parse_block_with(Body::Braced, parameters.iter().map(|p| p.name.as_str()))?;
        let span = self.span(keyword.start(), end);
        // The dollar sign cannot occur in a source identifier. Number within the module
        // so that whitespace changes preserve the generated names.
        let name = format!("$closure_{}", self.closures.len());
        self.closures.push(FunctionDefinition {
            is_const: false,
            name: name.clone(),
            name_span: keyword,
            external: None,
            generic_parameters: vec![],
            parameters,
            return_type,
            body,
            span,
        });
        Ok(Expr {
            kind: ExprKind::FunctionRef {
                name,
                name_span: keyword,
                generic_arguments: Vec::new(),
                captured,
            },
            span,
        })
    }

    fn parse_parameters(&mut self, closing: TokenKind) -> ParseResult<Vec<Parameter>> {
        let mut parameters = Vec::new();

        while self.peek().kind != closing {
            let borrow = self.starts_borrow().then(|| self.advance().span);
            let (parameter_name, parameter_name_span) = self.expect_identifier()?;
            self.expect_simple(TokenKind::Colon)?;
            let type_ref = self.parse_type_ref()?;
            if type_ref.is_named("infer") {
                return Err(Diagnostic::new(
                    "function parameters require an explicit type",
                    type_ref.span,
                ));
            }
            parameters.push(Parameter {
                borrow,
                name: parameter_name,
                name_span: parameter_name_span,
                span: self.span(
                    borrow.unwrap_or(parameter_name_span).start(),
                    type_ref.span.end(),
                ),
                type_ref,
            });

            if matches!(&self.peek().kind, TokenKind::Comma) {
                self.advance();
                if self.peek().kind == closing {
                    break;
                }
            } else {
                break;
            }
        }

        self.expect_simple(closing)?;
        Ok(parameters)
    }

    fn parse_function_definition(
        &mut self,
        external: Option<usize>,
    ) -> ParseResult<FunctionDefinition> {
        let start = external.unwrap_or(self.peek().span.start());
        let is_const = self.peek().kind == TokenKind::Const;
        if is_const {
            if external.is_some() {
                return Err(self.error("external functions cannot be declared const fn".into()));
            }
            self.advance();
        }
        self.expect_simple(TokenKind::Fn)?;
        let (name, name_span) = self.expect_identifier()?;
        if is_const && self.peek().kind == TokenKind::Less {
            return Err(
                self.error("const fn requires a signature without generic parameters".into())
            );
        }
        let generic_parameters = self.parse_generic_parameters()?;
        self.expect_simple(TokenKind::LeftParen)?;
        let parameters = self.parse_parameters(TokenKind::RightParen)?;
        self.expect_simple(TokenKind::Arrow)?;
        let return_type = self.parse_result_type()?;
        let open = self.peek().span;
        let expression = self.peek().kind == TokenKind::FatArrow;
        let (body, end) = if external.is_some() {
            if !generic_parameters.is_empty() || name == "main" {
                return Err(Diagnostic::new(
                    "external functions require a concrete signature and a name other than main",
                    name_span,
                ));
            }
            (vec![], self.expect_simple(TokenKind::Semicolon)?.end())
        } else if expression {
            if matches!(return_type, ReturnTypeRef::Void(_)) {
                return Err(Diagnostic::new(
                    "an expression body requires a value return type",
                    open,
                ));
            }
            self.advance();
            // Count the same function body depth as the explicit return form.
            self.block_nesting += 1;
            let value = self.parse_expression()?;
            self.block_nesting -= 1;
            let end = self.expect_simple(TokenKind::Semicolon)?.end();
            (
                vec![Stmt {
                    kind: StmtKind::Return { value: Some(value) },
                    span: self.span(open.start(), end),
                }],
                end,
            )
        } else {
            self.parse_block_with(Body::Statements, parameters.iter().map(|p| p.name.as_str()))?
        };
        if matches!(return_type, ReturnTypeRef::Value(_))
            && let [
                Stmt {
                    kind: StmtKind::Return { value: Some(_) },
                    span,
                },
            ] = body.as_slice()
        {
            self.syntax.function_bodies.push(FunctionBodySyntax {
                open,
                semicolon: self.span(span.end() - 1, span.end()),
                expression,
            });
        }

        Ok(FunctionDefinition {
            is_const,
            external: external.map(|_| name.clone()),
            generic_parameters,
            name,
            name_span,
            parameters,
            return_type,
            body,
            span: self.span(start, end),
        })
    }

    fn type_angle(&mut self, kind: TokenKind) -> ParseResult<Span> {
        let span = if kind == TokenKind::Greater
            && matches!(
                self.peek().kind,
                TokenKind::ShiftRight | TokenKind::GreaterEqual
            ) {
            let whole = self.peek().span;
            let rest = if self.peek().kind == TokenKind::ShiftRight {
                TokenKind::Greater
            } else {
                TokenKind::Equal
            };
            if let Some(saved) = &mut self.lookahead_splits {
                saved.push((self.current, self.tokens[self.current].clone()));
            }
            self.tokens[self.current] = Token {
                kind: rest,
                span: self.span(whole.start() + 1, whole.end()),
            };
            self.span(whole.start(), whole.start() + 1)
        } else {
            self.expect_simple(kind)?
        };
        self.syntax.type_angles.push(span);
        Ok(span)
    }

    fn parse_generic_parameters(&mut self) -> ParseResult<Vec<GenericParameter>> {
        let mut parameters = Vec::new();
        if !matches!(self.peek().kind, TokenKind::Less) {
            return Ok(parameters);
        }
        self.type_angle(TokenKind::Less)?;
        loop {
            let length = matches!(self.peek().kind, TokenKind::Const);
            if length {
                self.advance();
            }
            let (name, span) = self.expect_identifier()?;
            if length {
                self.expect_simple(TokenKind::Colon)?;
                let ty = self.parse_type_ref()?;
                if !ty.is_named("i64") {
                    return Err(Diagnostic::new(
                        "generic lengths require const N: i64",
                        ty.span,
                    ));
                }
            }
            let constraint = if !length && matches!(self.peek().kind, TokenKind::Colon) {
                self.advance();
                let (text, at) = self.expect_identifier()?;
                let kind = match text.as_str() {
                    "Integer" => TypeConstraint::Integer,
                    "Float" => TypeConstraint::Float,
                    "Number" => TypeConstraint::Number,
                    "Record" => TypeConstraint::Record,
                    _ => {
                        return Err(Diagnostic::new(
                            format!(
                                "unknown type constraint {text}, expected Integer, Float, Number or Record"
                            ),
                            at,
                        ));
                    }
                };
                Some((kind, at))
            } else {
                None
            };
            parameters.push(GenericParameter {
                name,
                span,
                length,
                constraint,
            });
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
            if matches!(self.peek().kind, TokenKind::Greater) {
                break;
            }
        }
        self.type_angle(TokenKind::Greater)?;
        Ok(parameters)
    }
    fn parse_generic_arguments(&mut self) -> ParseResult<(Vec<GenericArgument>, Span)> {
        self.expect_simple(TokenKind::ColonColon)?;
        self.type_angle(TokenKind::Less)?;
        let mut generic_arguments = Vec::new();
        loop {
            let argument = if let TokenKind::Integer(digits) = &self.peek().kind {
                let value = parse_array_length(digits, self.peek().span)?;
                GenericArgument::Length {
                    value,
                    span: self.advance().span,
                }
            } else {
                GenericArgument::Type(self.parse_type_ref()?)
            };
            generic_arguments.push(argument);
            if !matches!(self.peek().kind, TokenKind::Comma) {
                break;
            }
            self.advance();
            if matches!(self.peek().kind, TokenKind::Greater) {
                break;
            }
        }
        let end = self.type_angle(TokenKind::Greater)?;
        Ok((generic_arguments, end))
    }

    fn parse_generic_call(
        &mut self,
        name: String,
        name_span: Span,
        receiver: Option<Expr>,
    ) -> ParseResult<Expr> {
        let (generic_arguments, _) = self.parse_generic_arguments()?;
        let product = self.starts_construct();
        if receiver.is_none() && (product || matches!(self.peek().kind, TokenKind::ColonColon)) {
            let type_arguments = generic_arguments
                .into_iter()
                .map(|arg| match arg {
                    GenericArgument::Type(ty) => Ok(ty),
                    GenericArgument::Length { span, .. } => Err(Diagnostic::new(
                        if product {
                            "product arguments must be types"
                        } else {
                            "enum arguments must be types"
                        },
                        span,
                    )),
                })
                .collect::<ParseResult<Vec<_>>>()?;
            if product {
                return self.parse_construct(name, name_span, type_arguments);
            }
            let (variant, span) = self.variant_suffix(name, name_span)?;
            return self.parse_construct(variant, span, type_arguments);
        }
        self.parse_call(name, name_span, receiver, generic_arguments)
    }

    fn parse_statement(&mut self) -> ParseResult<Stmt> {
        if self.has_let_prefix() {
            if matches!(self.peek_n(2).kind, TokenKind::ColonColon) {
                return self.parse_binding_else();
            }
            return self.parse_binding();
        }
        match &self.peek().kind {
            TokenKind::Match => self.parse_match(),
            kind if (matches!(kind, TokenKind::LeftParen | TokenKind::LeftBracket)
                || receiver::literal(kind))
                && self.receiver_statement() =>
            {
                self.parse_call_statement(false)
            }
            TokenKind::Mut | TokenKind::LeftParen => self.parse_binding(),
            TokenKind::Identifier(name) => match &self.peek_next().kind {
                // Keep defer(x) and defer[i] available when 'defer' is a user name.
                next if name == "defer"
                    && (matches!(next, TokenKind::Identifier(_)) || receiver::literal(next)) =>
                {
                    self.parse_call_statement(true)
                }
                TokenKind::Dot
                | TokenKind::LeftBracket
                | TokenKind::LeftBrace
                | TokenKind::ColonColon
                    if self.receiver_statement() =>
                {
                    self.parse_call_statement(false)
                }
                TokenKind::Colon => self.parse_binding(),
                TokenKind::ColonColon => {
                    // A qualified name may introduce a call or a variant pattern.
                    if self.type_lookahead(|p| {
                        p.parse_variant_path().is_ok() && p.peek().kind == TokenKind::LeftBrace
                    }) {
                        self.parse_binding_else()
                    } else {
                        self.parse_call_statement(false)
                    }
                }
                TokenKind::Equal | TokenKind::LeftBracket => self.parse_assignment(),
                TokenKind::LeftParen => self.parse_call_statement(false),
                TokenKind::Dot => Err(Diagnostic::new(
                    "fields cannot be assigned directly; construct a new value and reassign the whole mutable binding",
                    self.peek_next().span,
                )),
                other => Err(Diagnostic::new(
                    format!("expected `:` or `=` after identifier, found {other:?}"),
                    self.peek_next().span,
                )),
            },
            TokenKind::Flush => {
                let start = self.advance().span.start();
                self.expect_simple(TokenKind::LeftParen)?;
                self.expect_simple(TokenKind::RightParen)?;
                let end = self.expect_simple(TokenKind::Semicolon)?.end();
                Ok(Stmt {
                    kind: StmtKind::Flush,
                    span: self.span(start, end),
                })
            }
            TokenKind::Print => self.parse_print(),
            TokenKind::Return => self.parse_return(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Break => self.parse_loop_control(StmtKind::Break),
            TokenKind::Continue => self.parse_loop_control(StmtKind::Continue),
            other => Err(self.error(format!("expected statement, found {other:?}"))),
        }
    }

    fn has_let_prefix(&self) -> bool {
        matches!(&self.peek().kind, TokenKind::Identifier(name) if name == "let")
            && match self.peek_next().kind {
                TokenKind::Identifier(_) | TokenKind::Mut => true,
                TokenKind::LeftParen => self.let_before_tuple(),
                _ => false,
            }
    }

    fn binding_start(&mut self) -> usize {
        let start = self.peek().span;
        let let_span = if self.has_let_prefix() {
            Some(self.advance().span)
        } else {
            None
        };
        self.syntax.bindings.push(BindingSyntax {
            start,
            let_span,
            inference: None,
        });
        start.start()
    }

    fn propagation_operator(&mut self, ty: &TypeSpec) -> ParseResult<Option<Span>> {
        if self.peek().kind != TokenKind::Question {
            return Ok(None);
        }
        let operator = self.advance().span;
        if matches!(ty, TypeSpec::Infer) {
            return Err(Diagnostic::new(
                "a binding with ? requires the explicit success type",
                operator,
            ));
        }
        Ok(Some(operator))
    }

    fn parse_binding(&mut self) -> ParseResult<Stmt> {
        let start = self.binding_start();
        let mutable = matches!(&self.peek().kind, TokenKind::Mut);
        if mutable {
            self.advance();
        }

        if self.peek().kind == TokenKind::LeftParen {
            return self.parse_tuple_binding(start, mutable);
        }
        let token = self.advance().clone();

        let name = match token.kind {
            TokenKind::Identifier(name) => name,
            other => {
                return Err(Diagnostic::new(
                    format!("expected identifier, found {other:?}"),
                    token.span,
                ));
            }
        };

        let type_spec = self.parse_type_spec(&[TokenKind::Equal])?;
        self.expect_simple(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        let kind = if let Some(operator) = self.propagation_operator(&type_spec)? {
            let TypeSpec::Explicit(ty) = type_spec else {
                unreachable!("the operator requires an explicit type");
            };
            StmtKind::Propagate {
                mutable,
                name,
                ty,
                value,
                operator,
            }
        } else {
            StmtKind::Binding {
                mutable,
                name,
                type_spec,
                value,
            }
        };
        let semicolon = self.expect_simple(TokenKind::Semicolon)?;

        Ok(Stmt {
            kind,
            span: self.span(start, semicolon.end()),
        })
    }

    fn parse_assignment(&mut self) -> ParseResult<Stmt> {
        let mut statement = self.parse_assignment_clause()?;
        let semicolon = self.expect_simple(TokenKind::Semicolon)?;
        statement.span = self.span(statement.span.start(), semicolon.end());
        Ok(statement)
    }

    fn parse_assignment_clause(&mut self) -> ParseResult<Stmt> {
        let token = self.advance().clone();
        let start = token.span.start();
        let name_span = token.span;

        let name = match token.kind {
            TokenKind::Identifier(name) => name,
            other => {
                return Err(Diagnostic::new(
                    format!("expected identifier, found {other:?}"),
                    token.span,
                ));
            }
        };

        let mut projections = Vec::new();
        let mut target_end = name_span.end();
        while matches!(&self.peek().kind, TokenKind::LeftBracket) {
            let projection_start = self.advance().span.start();
            let index = self.parse_expression()?;
            let end = self.expect_simple(TokenKind::RightBracket)?.end();
            projections.push(AssignmentProjection::Index {
                index,
                span: self.span(projection_start, end),
            });
            target_end = end;
        }

        if matches!(&self.peek().kind, TokenKind::Dot) {
            return Err(Diagnostic::new(
                "fields cannot be assigned directly; construct a new value and reassign the whole mutable binding",
                self.peek().span,
            ));
        }

        self.expect_simple(TokenKind::Equal)?;
        let value = self.parse_expression()?;
        let end = value.span.end();

        Ok(Stmt {
            kind: StmtKind::Assignment {
                target: AssignmentTarget {
                    name,
                    name_span,
                    projections,
                    span: self.span(start, target_end),
                },
                value,
            },
            span: self.span(start, end),
        })
    }

    fn parse_type_spec(&mut self, delimiters: &[TokenKind]) -> ParseResult<TypeSpec> {
        let colon = self.expect_simple(TokenKind::Colon)?;
        let keyword = if delimiters.contains(&self.peek().kind) {
            None
        } else {
            let ty = self.parse_type_ref()?;
            if !ty.is_named("infer") {
                return Ok(TypeSpec::Explicit(ty));
            }
            Some(ty.span)
        };
        // Record this spelling before an initializer can introduce nested bindings.
        let binding = self
            .syntax
            .bindings
            .last_mut()
            .expect("binding_start recorded the declaration");
        binding.inference = Some(InferenceSyntax { colon, keyword });
        Ok(TypeSpec::Infer)
    }

    fn variant_suffix(&mut self, name: String, span: Span) -> ParseResult<(String, Span)> {
        self.expect_simple(TokenKind::ColonColon)?;
        let (variant, end) = self.expect_identifier()?;
        Ok((
            format!("{name}::{variant}"),
            self.span(span.start(), end.end()),
        ))
    }
    fn parse_type_arguments(&mut self) -> ParseResult<Vec<TypeRef>> {
        self.type_angle(TokenKind::Less)?;
        let mut args = vec![self.parse_type_ref()?];
        while matches!(self.peek().kind, TokenKind::Comma) {
            self.advance();
            if matches!(
                self.peek().kind,
                TokenKind::Greater | TokenKind::ShiftRight | TokenKind::GreaterEqual
            ) {
                break;
            }
            args.push(self.parse_type_ref()?);
        }
        self.type_angle(TokenKind::Greater)?;
        Ok(args)
    }
    fn parse_type_ref(&mut self) -> ParseResult<TypeRef> {
        if self.type_nesting == MAX_SYNTAX_NESTING + 1 {
            return Err(Diagnostic::new(
                "type nesting exceeds syntax limit",
                self.peek().span,
            ));
        }
        self.type_nesting += 1;
        let result = self.parse_type_inner();
        self.type_nesting -= 1;
        result
    }
    fn parse_result_type(&mut self) -> ParseResult<ReturnTypeRef> {
        Ok(if matches!(&self.peek().kind, TokenKind::Void) {
            ReturnTypeRef::Void(self.advance().span)
        } else {
            let type_ref = self.parse_type_ref()?;
            if type_ref.is_named("infer") {
                return Err(Diagnostic::new(
                    "function return types require an explicit type",
                    type_ref.span,
                ));
            }
            ReturnTypeRef::Value(type_ref)
        })
    }

    fn parse_type_inner(&mut self) -> ParseResult<TypeRef> {
        if self.peek().kind == TokenKind::LeftParen {
            return self.parse_tuple_type();
        }
        if matches!(self.peek().kind, TokenKind::Fn) {
            let start = self.advance().span.start();
            self.expect_simple(TokenKind::LeftParen)?;
            let mut parameters = Vec::new();
            while !matches!(self.peek().kind, TokenKind::RightParen) {
                let borrow =
                    (matches!(&self.peek().kind, TokenKind::Identifier(name) if name == "borrow")
                        && matches!(
                            self.peek_next().kind,
                            TokenKind::Identifier(_) | TokenKind::LeftBracket
                        ))
                    .then(|| self.advance().span);
                if let Some(marker) = borrow {
                    self.syntax.function_type_borrows.push(marker);
                }
                parameters.push(crate::ast::FunctionTypeParameter {
                    borrow,
                    type_ref: self.parse_type_ref()?,
                });
                if !matches!(self.peek().kind, TokenKind::Comma) {
                    break;
                }
                self.advance();
            }
            self.expect_simple(TokenKind::RightParen)?;
            self.expect_simple(TokenKind::Arrow)?;
            let result = self.parse_result_type()?;
            let end = match &result {
                ReturnTypeRef::Value(ty) => ty.span.end(),
                ReturnTypeRef::Void(span) => span.end(),
            };
            return Ok(TypeRef {
                kind: TypeRefKind::Function {
                    parameters,
                    result: Box::new(result),
                },
                span: self.span(start, end),
            });
        }
        if matches!(&self.peek().kind, TokenKind::LeftBracket) {
            let start = self.advance().span.start();
            let element = self.parse_type_ref()?;
            if element.is_named("infer") {
                return Err(Diagnostic::new(
                    "array element type must be written explicitly",
                    element.span,
                ));
            }
            if matches!(self.peek().kind, TokenKind::RightBracket) {
                let end = self.advance().span.end();
                return Ok(TypeRef {
                    kind: TypeRefKind::DynamicArray {
                        element: Box::new(element),
                    },
                    span: self.span(start, end),
                });
            }
            self.expect_simple(TokenKind::Semicolon)?;
            if matches!(self.peek().kind, TokenKind::Identifier(_)) {
                let (name, name_span) = self.expect_path()?;
                let end = self.expect_simple(TokenKind::RightBracket)?.end();
                return Ok(TypeRef {
                    kind: TypeRefKind::ArrayConstant {
                        element: Box::new(element),
                        constant: Box::new(crate::ast::ArrayLengthRef {
                            name,
                            span: name_span,
                        }),
                    },
                    span: self.span(start, end),
                });
            }
            let length_token = self.advance().clone();
            let length = match length_token.kind {
                TokenKind::Integer(digits) => parse_array_length(&digits, length_token.span)?,
                other => {
                    return Err(Diagnostic::new(
                        format!("expected positive integer array length, found {other:?}"),
                        length_token.span,
                    ));
                }
            };
            let end = self.expect_simple(TokenKind::RightBracket)?.end();
            Ok(TypeRef {
                kind: TypeRefKind::Array {
                    element: Box::new(element),
                    length,
                },
                span: self.span(start, end),
            })
        } else {
            let (name, span) = self.expect_path()?;
            if matches!(self.peek().kind, TokenKind::Less) {
                let arguments = self.parse_type_arguments()?;
                let end = self.syntax.type_angles.last().unwrap().end();
                return Ok(TypeRef {
                    kind: TypeRefKind::Applied(Box::new(crate::ast::AppliedType {
                        name,
                        arguments,
                        tuple_span: None,
                    })),
                    span: self.span(span.start(), end),
                });
            }
            Ok(TypeRef {
                kind: TypeRefKind::Named(name),
                span,
            })
        }
    }

    fn parse_print(&mut self) -> ParseResult<Stmt> {
        let start = self.advance().span.start();

        self.expect_simple(TokenKind::LeftParen)?;
        let value = self.parse_expression()?;
        self.expect_simple(TokenKind::RightParen)?;
        let semicolon = self.expect_simple(TokenKind::Semicolon)?;

        Ok(Stmt {
            kind: StmtKind::Print { value },
            span: self.span(start, semicolon.end()),
        })
    }

    fn parse_call_statement(&mut self, deferred: bool) -> ParseResult<Stmt> {
        let start = self.peek().span.start();
        if deferred {
            self.advance();
        }
        let value = self.parse_expression()?;
        let semicolon = self.expect_simple(TokenKind::Semicolon)?;
        if !matches!(value.kind, ExprKind::Call { .. } | ExprKind::GenericCall(_)) {
            return Err(Diagnostic::new(
                "only a function call can be used as an expression statement",
                value.span,
            ));
        }
        let kind = if deferred {
            StmtKind::Defer { value }
        } else {
            StmtKind::Call { value }
        };
        Ok(Stmt {
            kind,
            span: self.span(start, semicolon.end()),
        })
    }

    fn parse_return(&mut self) -> ParseResult<Stmt> {
        let start = self.advance().span.start();
        let value = if matches!(&self.peek().kind, TokenKind::Semicolon) {
            None
        } else {
            Some(self.parse_expression()?)
        };
        let end = self.expect_simple(TokenKind::Semicolon)?.end();
        Ok(Stmt {
            kind: StmtKind::Return { value },
            span: self.span(start, end),
        })
    }

    fn parse_expression(&mut self) -> ParseResult<Expr> {
        self.parse_expression_with_constructors(true)
            .map(|(expr, _)| expr)
    }

    fn parse_block_condition(&mut self) -> ParseResult<Expr> {
        let (expr, _) = self.parse_expression_with_constructors(false)?;
        let condition = self.group_at(expr.span);
        self.syntax.conditions.push(condition);
        Ok(expr)
    }

    // A completed group can wrap the next outer expression only if the
    // spans coincide. This excludes both pairs in `if (a) && (b)`.
    fn group_at(&mut self, span: Span) -> ConditionSyntax {
        self.last_group
            .take()
            .filter(|g| g.span == span)
            .unwrap_or(ConditionSyntax {
                span,
                optional: Vec::new(),
                required: false,
            })
    }

    // Only the outer expression can consume the brace that starts the block.
    // Track constructs at this level: calls, indices and grouped operands
    // already have delimiters of their own.
    fn parse_expression_with_constructors(
        &mut self,
        allow_construct: bool,
    ) -> ParseResult<(Expr, bool)> {
        if self.expression_nesting + self.block_nesting == MAX_SYNTAX_NESTING {
            return Err(self.error(format!("expression nesting exceeds {MAX_SYNTAX_NESTING}")));
        }
        self.expression_nesting += 1;
        let previous = std::mem::replace(&mut self.allow_construct, allow_construct);
        let outer = std::mem::take(&mut self.used_constructor);
        let result = self.parse_logical_or();
        let required = std::mem::replace(&mut self.used_constructor, outer);
        self.allow_construct = previous;
        self.expression_nesting -= 1;
        let expr = result?;
        limits::expression(&expr, self.block_nesting)?;
        Ok((expr, required))
    }

    fn parse_logical_or(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_logical_and()?;
        while matches!(self.peek().kind, TokenKind::OrOr) {
            self.advance();
            let right = self.parse_logical_and()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Logical {
                    op: crate::ast::LogicalOp::Or,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_logical_and(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_bit_or()?;
        while matches!(self.peek().kind, TokenKind::AndAnd) {
            self.advance();
            let right = self.parse_bit_or()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Logical {
                    op: crate::ast::LogicalOp::And,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_if(&mut self) -> ParseResult<Stmt> {
        let start = self.advance().span.start();
        let condition = self.parse_block_condition()?;
        let (then_body, then_end) = self.parse_block()?;

        let (else_body, end) = if matches!(&self.peek().kind, TokenKind::Else) {
            self.advance();
            if matches!(&self.peek().kind, TokenKind::If) {
                // Desugar an `else if` to an if statement inside the else body.
                // The existing AST, scope rules, and all backends stay unchanged.
                // An else-if chain creates nested If nodes without nested
                // braces. Count those nodes toward the usual syntax budget so
                // delimiter-free chains cannot recurse without bound.
                if self.block_nesting + 1 >= MAX_SYNTAX_NESTING {
                    return Err(self.error(format!("else-if nesting exceeds {MAX_SYNTAX_NESTING}")));
                }
                self.block_nesting += 1;
                let nested = self.parse_if();
                self.block_nesting -= 1;
                let nested = nested?;
                let end = nested.span.end();
                (vec![nested], end)
            } else {
                self.parse_block()?
            }
        } else {
            (Vec::new(), then_end)
        };

        Ok(Stmt {
            kind: StmtKind::If {
                condition,
                then_body,
                else_body,
            },
            span: self.span(start, end),
        })
    }

    fn parse_while(&mut self) -> ParseResult<Stmt> {
        let start = self.advance().span.start();
        let condition = self.parse_block_condition()?;
        let (body, end) = self.parse_block()?;

        Ok(Stmt {
            kind: StmtKind::While { condition, body },
            span: self.span(start, end),
        })
    }

    fn parse_for(&mut self) -> ParseResult<Stmt> {
        let start = self.advance().span.start();
        if !matches!(&self.peek().kind, TokenKind::LeftParen) {
            return Err(Diagnostic::new(
                "expected `(` after `for`",
                self.peek().span,
            ));
        }
        self.advance();

        let has_let = self.has_let_prefix();
        let initializer = match (&self.peek().kind, &self.peek_next().kind) {
            (first, second)
                if has_let
                    || matches!(first, TokenKind::Mut)
                    || matches!(
                        (first, second),
                        (TokenKind::Identifier(_), TokenKind::Colon)
                    ) =>
            {
                let header = self.parse_iteration_binding()?;
                if matches!(self.peek().kind, TokenKind::In | TokenKind::Comma) {
                    return self.parse_for_each(start, header);
                }
                self.expect_simple(TokenKind::Equal)?;
                let value = self.parse_expression()?;
                let end = self.expect_simple(TokenKind::Semicolon)?.end();
                Stmt {
                    kind: StmtKind::Binding {
                        mutable: header.mutable,
                        name: header.name,
                        type_spec: header.type_spec,
                        value,
                    },
                    span: self.span(header.span.start(), end),
                }
            }
            (TokenKind::Identifier(_), TokenKind::Equal) => self.parse_assignment()?,
            _ => {
                return Err(Diagnostic::new(
                    "expected a binding or assignment at the start of `for`",
                    self.peek().span,
                ));
            }
        };

        let condition = self.parse_expression()?;
        self.expect_simple(TokenKind::Semicolon)?;

        let update = match (&self.peek().kind, &self.peek_next().kind) {
            (TokenKind::Identifier(_), TokenKind::Equal) => self.parse_assignment_clause()?,
            _ => {
                return Err(Diagnostic::new(
                    "for update must be an assignment",
                    self.peek().span,
                ));
            }
        };
        if !matches!(&self.peek().kind, TokenKind::RightParen) {
            return Err(Diagnostic::new(
                "expected `)` after the `for` update",
                self.peek().span,
            ));
        }
        self.advance();

        let (body, end) = self.parse_block()?;

        Ok(Stmt {
            kind: StmtKind::For {
                initializer: Box::new(initializer),
                condition,
                update: Box::new(update),
                body,
            },
            span: self.span(start, end),
        })
    }

    fn parse_iteration_binding(&mut self) -> ParseResult<IterationBinding> {
        let start = self.binding_start();
        let mutable = matches!(self.peek().kind, TokenKind::Mut);
        if mutable {
            self.advance();
        }
        let (name, _) = self.expect_identifier()?;
        // The initializer, index and element each leave their delimiter for the loop.
        let type_spec =
            self.parse_type_spec(&[TokenKind::Equal, TokenKind::Comma, TokenKind::In])?;
        let span = self.span(start, self.tokens[self.current - 1].span.end());
        Ok(IterationBinding {
            mutable,
            name,
            type_spec,
            span,
        })
    }

    fn parse_for_each(&mut self, start: usize, first: IterationBinding) -> ParseResult<Stmt> {
        let (index, element) = if matches!(self.peek().kind, TokenKind::Comma) {
            self.advance();
            (Some(first), self.parse_iteration_binding()?)
        } else {
            (None, first)
        };
        self.expect_simple(TokenKind::In)?;
        let (value, mode) = if self.starts_borrow() {
            let (slice, _) = self.parse_borrow()?;
            (
                slice.source,
                slice.bounds.map_or(
                    crate::ast::IterationMode::Borrow,
                    crate::ast::IterationMode::BorrowRange,
                ),
            )
        } else {
            (
                self.parse_expression()?,
                crate::ast::IterationMode::Snapshot,
            )
        };
        let close = self.expect_simple(TokenKind::RightParen)?;
        let header_span = self.span(start, close.end());
        let (body, end) = self.parse_block_with(
            Body::Statements,
            index
                .iter()
                .chain(std::iter::once(&element))
                .map(|b| b.name.as_str()),
        )?;
        Ok(Stmt {
            kind: StmtKind::ForEach {
                index,
                element,
                value: Box::new(value),
                mode,
                body,
                header_span,
            },
            span: self.span(start, end),
        })
    }

    fn parse_loop_control(&mut self, kind: StmtKind) -> ParseResult<Stmt> {
        let start = self.advance().span.start();
        let end = self.expect_simple(TokenKind::Semicolon)?.end();

        Ok(Stmt {
            kind,
            span: self.span(start, end),
        })
    }

    fn parse_block(&mut self) -> ParseResult<(Vec<Stmt>, usize)> {
        self.parse_block_with(Body::Statements, std::iter::empty())
    }

    fn parse_block_with<'b>(
        &mut self,
        body_kind: Body,
        bound: impl Iterator<Item = &'b str>,
    ) -> ParseResult<(Vec<Stmt>, usize)> {
        self.block_nesting += 1;
        let result = self.parse_block_inner(body_kind);
        self.block_nesting -= 1;
        let (mut body, end) = result?;
        bindings::prepare(&mut body, bound)?;
        Ok((body, end))
    }

    fn parse_block_inner(&mut self, body_kind: Body) -> ParseResult<(Vec<Stmt>, usize)> {
        let flexible = !matches!(body_kind, Body::Braced);
        let indented = flexible && self.peek().kind == TokenKind::Indent;
        let (open, close) = if indented {
            (self.advance().span, TokenKind::Dedent)
        } else {
            (
                self.expect_simple(TokenKind::LeftBrace)?,
                TokenKind::RightBrace,
            )
        };
        let mut statements = Vec::new();
        while self.peek().kind != close && self.peek().kind != TokenKind::Eof {
            statements.push(self.parse_statement()?);
        }

        let close = self.expect_simple(close)?;
        if flexible && !statements.is_empty() {
            self.syntax.blocks.push(BlockSyntax {
                open,
                close,
                indented,
                binding_else: matches!(body_kind, Body::BindingElse),
            });
        }
        Ok((statements, close.end()))
    }

    fn parse_bit_or(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_bit_xor()?;
        while matches!(&self.peek().kind, TokenKind::Pipe) {
            let op = BinaryOp::BitOr;
            self.advance();
            let right = self.parse_bit_xor()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_bit_xor(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_bit_and()?;
        while matches!(&self.peek().kind, TokenKind::Caret) {
            let op = BinaryOp::BitXor;
            self.advance();
            let right = self.parse_bit_and()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_bit_and(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_equality()?;
        while matches!(&self.peek().kind, TokenKind::Ampersand) {
            let op = BinaryOp::BitAnd;
            self.advance();
            let right = self.parse_equality()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_shift(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_additive()?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::ShiftLeft => BinaryOp::ShiftLeft,
                TokenKind::ShiftRight => BinaryOp::ShiftRight,
                _ => break,
            };
            self.advance();
            let right = self.parse_additive()?;
            let span = self.span(expr.span.start(), right.span.end());
            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_equality(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_comparison()?;

        loop {
            let op = match &self.peek().kind {
                TokenKind::EqualEqual => BinaryOp::Equal,
                TokenKind::BangEqual => BinaryOp::NotEqual,
                _ => break,
            };

            self.advance();

            let right = self.parse_comparison()?;
            let span = self.span(expr.span.start(), right.span.end());

            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }

        Ok(expr)
    }

    fn parse_comparison(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_shift()?;

        loop {
            let op = match &self.peek().kind {
                TokenKind::Less => BinaryOp::Less,
                TokenKind::LessEqual => BinaryOp::LessEqual,
                TokenKind::Greater => BinaryOp::Greater,
                TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
                _ => break,
            };

            self.advance();

            let right = self.parse_shift()?;
            let span = self.span(expr.span.start(), right.span.end());

            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }

        Ok(expr)
    }

    fn parse_additive(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_multiplicative()?;

        loop {
            let op = match &self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                _ => break,
            };

            self.advance();

            let right = self.parse_multiplicative()?;

            let span = self.span(expr.span.start(), right.span.end());

            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }

        Ok(expr)
    }

    fn parse_multiplicative(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_unary()?;

        loop {
            let op = match &self.peek().kind {
                TokenKind::Star => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                TokenKind::Percent => BinaryOp::Remainder,
                _ => break,
            };

            self.advance();

            let right = self.parse_unary()?;
            let span = self.span(expr.span.start(), right.span.end());

            expr = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(expr),
                    right: Box::new(right),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }

        Ok(expr)
    }

    fn parse_unary(&mut self) -> ParseResult<Expr> {
        let mut operators = Vec::new();
        loop {
            let op = match self.peek().kind {
                TokenKind::Minus => UnaryOp::Negate,
                TokenKind::Bang => UnaryOp::Not,
                TokenKind::Tilde => UnaryOp::BitNot,
                _ => break,
            };
            if operators.len() == MAX_EXPRESSION_DEPTH - 1 {
                return Err(self.error(format!(
                    "expression tree depth exceeds {MAX_EXPRESSION_DEPTH} nodes"
                )));
            }
            operators.push((op, self.advance().span));
        }
        let mut expr = self.parse_postfix()?;
        for (op, operator_span) in operators.into_iter().rev() {
            let span = self.span(operator_span.start(), expr.span.end());
            expr = Expr {
                kind: ExprKind::Unary {
                    op,
                    value: Box::new(expr),
                },
                span,
            };
            limits::expression(&expr, self.block_nesting)?;
        }
        Ok(expr)
    }

    fn parse_field_access(&mut self, base: Expr) -> ParseResult<Expr> {
        self.expect_simple(TokenKind::Dot)?;
        let (field_name, field_name_span) = self.expect_identifier()?;
        let span = self.span(base.span.start(), field_name_span.end());
        let expr = Expr {
            kind: ExprKind::FieldAccess {
                base: Box::new(base),
                field_name,
                field_name_span,
            },
            span,
        };
        limits::expression(&expr, self.block_nesting)?;
        Ok(expr)
    }

    fn finish_index(&mut self, base: Expr, index: Expr) -> ParseResult<Expr> {
        let end = self.expect_simple(TokenKind::RightBracket)?.end();
        let expr = Expr {
            span: self.span(base.span.start(), end),
            kind: ExprKind::Index {
                base: Box::new(base),
                index: Box::new(index),
            },
        };
        limits::expression(&expr, self.block_nesting)?;
        Ok(expr)
    }

    fn parse_postfix(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_primary()?;

        loop {
            if matches!(&self.peek().kind, TokenKind::Dot) {
                expr = self.parse_member(expr)?;
            } else if matches!(&self.peek().kind, TokenKind::LeftBracket) {
                self.advance();
                let index = self.parse_expression()?;
                expr = self.finish_index(expr, index)?;
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> ParseResult<Expr> {
        if matches!(self.peek().kind, TokenKind::If) {
            return self.parse_if_expression();
        }
        if matches!(self.peek().kind, TokenKind::Match) {
            let (start, value, arms, end) = self.parse_match_parts(true)?;
            return Ok(Expr {
                kind: ExprKind::Match {
                    value: Box::new(value),
                    arms,
                },
                span: self.span(start, end),
            });
        }
        let token = self.advance().clone();
        let span = token.span;

        match token.kind {
            TokenKind::Fn if self.peek().kind == TokenKind::LeftBracket => self.parse_closure(span),
            TokenKind::Fn => {
                let (name, name_span) = self.expect_path()?;
                let (generic_arguments, end) = if self.peek().kind == TokenKind::ColonColon {
                    self.parse_generic_arguments()?
                } else {
                    (Vec::new(), name_span)
                };
                Ok(Expr {
                    kind: ExprKind::FunctionRef {
                        name,
                        name_span,
                        generic_arguments,
                        captured: 0,
                    },
                    span: self.span(span.start(), end.end()),
                })
            }
            TokenKind::True => Ok(Expr {
                kind: ExprKind::Boolean(true),
                span,
            }),

            TokenKind::False => Ok(Expr {
                kind: ExprKind::Boolean(false),
                span,
            }),

            TokenKind::Integer(text) => {
                let literal = crate::types::IntegerType::ALL
                    .into_iter()
                    .find_map(|ty| {
                        text.strip_suffix(ty.name())
                            .map(|digits| crate::ast::IntegerLiteral::with_type(digits, ty))
                    })
                    .unwrap_or_else(|| crate::ast::IntegerLiteral::decimal(text));
                Ok(Expr {
                    kind: ExprKind::Integer(literal),
                    span,
                })
            }

            TokenKind::Float(text) => Ok(parse_float_literal(text, span)),

            TokenKind::String(value) => Ok(Expr {
                kind: ExprKind::String(value),
                span,
            }),

            TokenKind::Identifier(name) => {
                let (name, span) = self.finish_path(name, span)?;
                if matches!(&self.peek().kind, TokenKind::ColonColon) {
                    self.parse_generic_call(name, span, None)
                } else if ConversionMode::from_name(&name).is_some()
                    && self.starts_explicit_conversion()
                {
                    self.type_angle(TokenKind::Less)?;
                    let target = self.parse_type_ref()?;
                    self.type_angle(TokenKind::Greater)?;
                    self.parse_conversion(
                        target,
                        ConversionSyntax::Explicit,
                        ConversionMode::from_name(&name).unwrap(),
                        span.start(),
                    )
                } else if Type::from_name(&name).is_some()
                    && matches!(&self.peek().kind, TokenKind::LeftParen)
                {
                    let target = TypeRef {
                        kind: TypeRefKind::Named(name),
                        span,
                    };
                    self.parse_conversion(
                        target,
                        ConversionSyntax::Compact,
                        ConversionMode::Exact,
                        span.start(),
                    )
                } else if matches!(&self.peek().kind, TokenKind::LeftParen) {
                    self.parse_call(name, span, None, Vec::new())
                } else if self.starts_construct() {
                    self.parse_construct(name, span, Vec::new())
                } else {
                    Ok(Expr {
                        kind: ExprKind::Variable(name),
                        span,
                    })
                }
            }

            TokenKind::LeftParen => {
                let (expr, required) = self.parse_expression_with_constructors(true)?;
                if self.peek().kind == TokenKind::Comma {
                    return self.parse_tuple_value(span.start(), expr);
                }
                let close = self.expect_simple(TokenKind::RightParen)?;
                let mut group = self.group_at(expr.span);
                if required {
                    group.required = true;
                } else {
                    group.optional.push((span, close));
                }
                let span = self.span(span.start(), close.end());
                group.span = span;
                self.last_group = Some(group);
                Ok(Expr { span, ..expr })
            }

            TokenKind::LeftBracket => self.parse_array(span),

            other => Err(Diagnostic::new(
                format!("expected expression, found {other:?}"),
                token.span,
            )),
        }
    }

    fn starts_explicit_conversion(&mut self) -> bool {
        if !matches!(&self.peek().kind, TokenKind::Less) {
            return false;
        }
        self.type_lookahead(|p| {
            p.advance();
            p.parse_type_ref().is_ok()
                && p.peek().kind == TokenKind::Greater
                && p.peek_next().kind == TokenKind::LeftParen
        })
    }

    // Reading a nested type may split >> or >= into two tokens. Restore the
    // input and angle metadata before parsing the chosen form for real.
    fn type_lookahead(&mut self, check: impl FnOnce(&mut Self) -> bool) -> bool {
        let saved = self.current;
        let angles = self.syntax.type_angles.len();
        let borrows = self.syntax.function_type_borrows.len();
        self.lookahead_splits = Some(Vec::new());
        let matched = check(self);
        for (index, token) in self.lookahead_splits.take().unwrap() {
            self.tokens[index] = token;
        }
        self.syntax.type_angles.truncate(angles);
        self.syntax.function_type_borrows.truncate(borrows);
        self.current = saved;
        matched
    }

    fn parse_conversion(
        &mut self,
        target: TypeRef,
        syntax: ConversionSyntax,
        mode: ConversionMode,
        start: usize,
    ) -> ParseResult<Expr> {
        self.expect_simple(TokenKind::LeftParen)?;
        if matches!(&self.peek().kind, TokenKind::RightParen) {
            return Err(Diagnostic::new(
                "conversion requires exactly one value",
                self.peek().span,
            ));
        }
        let value = self.parse_expression()?;
        if matches!(&self.peek().kind, TokenKind::Comma) {
            self.advance();
            if !matches!(&self.peek().kind, TokenKind::RightParen) {
                return Err(Diagnostic::new(
                    "conversion requires exactly one value",
                    self.peek().span,
                ));
            }
        }
        let end = self.expect_simple(TokenKind::RightParen)?.end();
        Ok(Expr {
            kind: ExprKind::Convert {
                mode,
                target,
                value: Box::new(value),
                syntax,
            },
            span: self.span(start, end),
        })
    }

    fn starts_borrow(&self) -> bool {
        matches!(&self.peek().kind, TokenKind::Identifier(name) if name == "borrow")
            && matches!(self.peek_next().kind, TokenKind::Identifier(_))
    }

    fn parse_borrow(&mut self) -> ParseResult<(crate::ast::BorrowedSlice, Span)> {
        let marker = self.advance().span;
        let (name, span) = self.expect_identifier()?;
        let mut source = Expr {
            kind: ExprKind::Variable(name),
            span,
        };
        let (bounds, end) = loop {
            if matches!(self.peek().kind, TokenKind::Dot) {
                source = self.parse_field_access(source)?;
            } else if matches!(self.peek().kind, TokenKind::LeftBracket) {
                self.advance();
                let first = self.parse_expression()?;
                if matches!(self.peek().kind, TokenKind::DotDot) {
                    self.advance();
                    let last = self.parse_expression()?;
                    let end = self.expect_simple(TokenKind::RightBracket)?.end();
                    break (Some(Box::new([first, last])), end);
                }
                source = self.finish_index(source, first)?;
            } else {
                break (None, source.span.end());
            }
        };
        Ok((
            crate::ast::BorrowedSlice { source, bounds },
            self.span(marker.start(), end),
        ))
    }

    fn parse_call(
        &mut self,
        name: String,
        name_span: Span,
        receiver: Option<Expr>,
        generic_arguments: Vec<GenericArgument>,
    ) -> ParseResult<Expr> {
        self.expect_simple(TokenKind::LeftParen)?;
        let receiver_span = receiver.as_ref().map(|r| r.span);
        let mut arguments = Vec::new();
        if let Some(receiver) = receiver {
            arguments.push(receiver);
        }
        while !matches!(&self.peek().kind, TokenKind::RightParen) {
            let argument = if self.starts_borrow() {
                let (slice, span) = self.parse_borrow()?;
                Expr {
                    kind: ExprKind::BorrowSlice(Box::new(slice)),
                    span,
                }
            } else {
                self.parse_expression()?
            };
            arguments.push(argument);
            if matches!(&self.peek().kind, TokenKind::Comma) {
                self.advance();
                if matches!(&self.peek().kind, TokenKind::RightParen) {
                    break;
                }
            } else {
                break;
            }
        }
        let closing = self.expect_simple(TokenKind::RightParen)?;
        let span = self.span(receiver_span.unwrap_or(name_span).start(), closing.end());
        if let Some(receiver) = receiver_span {
            self.syntax.receiver_calls.push(ReceiverSyntax {
                call: span,
                receiver,
                name: name_span,
            });
        }
        let kind = if generic_arguments.is_empty() {
            ExprKind::Call {
                name,
                name_span,
                arguments,
            }
        } else {
            ExprKind::GenericCall(Box::new(GenericCall {
                name,
                name_span,
                generic_arguments,
                arguments,
            }))
        };
        Ok(Expr { kind, span })
    }

    fn parse_array(&mut self, opening_span: Span) -> ParseResult<Expr> {
        self.syntax.array_literals.push(opening_span);
        if matches!(&self.peek().kind, TokenKind::RightBracket) {
            let closing = self.advance().span;
            return Err(Diagnostic::new(
                "array literal must contain at least one value",
                self.span(opening_span.start(), closing.end()),
            ));
        }

        let mut values = Vec::new();
        loop {
            values.push(self.parse_expression()?);
            if matches!(&self.peek().kind, TokenKind::Comma) {
                self.advance();
                if matches!(&self.peek().kind, TokenKind::RightBracket) {
                    break;
                }
            } else {
                break;
            }
        }
        let closing = self.expect_simple(TokenKind::RightBracket)?;
        Ok(Expr {
            kind: ExprKind::Array(values),
            span: self.span(opening_span.start(), closing.end()),
        })
    }

    fn parse_construct(
        &mut self,
        type_name: String,
        type_name_span: Span,
        type_arguments: Vec<TypeRef>,
    ) -> ParseResult<Expr> {
        let opening = self.expect_simple(TokenKind::LeftBrace)?;
        self.syntax.inline_braces.push(opening);

        if matches!(&self.peek().kind, TokenKind::RightBrace) && !type_name.contains("::") {
            let closing = self.advance().span;
            return Err(Diagnostic::new(
                "aggregate literal must have at least one field",
                self.span(opening.start(), closing.end()),
            ));
        }

        // 元の値を先頭に限定し、表記順と評価順を一致させます。
        let base = if matches!(&self.peek().kind, TokenKind::DotDot) {
            self.advance();
            let value = self.parse_expression()?;
            if !matches!(&self.peek().kind, TokenKind::RightBrace) {
                self.expect_simple(TokenKind::Comma)?;
            }
            Some(Box::new(value))
        } else {
            None
        };
        let mut fields = Vec::new();

        while !matches!(&self.peek().kind, TokenKind::RightBrace) {
            if matches!(&self.peek().kind, TokenKind::DotDot) {
                return Err(Diagnostic::new(
                    "update base must appear once, before all fields",
                    self.peek().span,
                ));
            }
            let (name, name_span) = self.expect_identifier()?;
            self.expect_simple(TokenKind::Colon)?;
            let value = self.parse_expression()?;
            let span = self.span(name_span.start(), value.span.end());
            fields.push(FieldValue {
                generated: false,
                name,
                name_span,
                value,
                span,
            });

            if matches!(&self.peek().kind, TokenKind::Comma) {
                self.advance();
                if matches!(&self.peek().kind, TokenKind::RightBrace) {
                    break;
                }
            } else {
                break;
            }
        }

        let closing = self.expect_simple(TokenKind::RightBrace)?;

        Ok(Expr {
            kind: ExprKind::Construct {
                type_name,
                type_name_span,
                type_arguments,
                base,
                fields,
            },
            span: self.span(type_name_span.start(), closing.end()),
        })
    }

    fn expect_simple(&mut self, expected: TokenKind) -> ParseResult<Span> {
        let token = self.advance().clone();

        if std::mem::discriminant(&token.kind) == std::mem::discriminant(&expected) {
            Ok(token.span)
        } else {
            Err(Diagnostic::new(
                format!("expected {expected:?}, found {:?}", token.kind),
                token.span,
            ))
        }
    }

    fn expect_identifier(&mut self) -> ParseResult<(String, Span)> {
        let token = self.advance().clone();

        match token.kind {
            TokenKind::Identifier(name) => Ok((name, token.span)),
            other => Err(Diagnostic::new(
                format!("expected identifier, found {other:?}"),
                token.span,
            )),
        }
    }

    fn expect_path(&mut self) -> ParseResult<(String, Span)> {
        let (name, span) = self.expect_identifier()?;
        self.finish_path(name, span)
    }

    fn finish_path(&mut self, mut name: String, mut span: Span) -> ParseResult<(String, Span)> {
        while matches!(self.peek().kind, TokenKind::ColonColon)
            && matches!(self.peek_next().kind, TokenKind::Identifier(_))
        {
            self.advance();
            let (member, end) = self.expect_identifier()?;
            name.push_str("::");
            name.push_str(&member);
            span = self.span(span.start(), end.end());
        }
        Ok((name, span))
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.current]
    }

    fn peek_next(&self) -> &Token {
        self.peek_n(1)
    }

    fn peek_n(&self, distance: usize) -> &Token {
        self.tokens
            .get(self.current + distance)
            .unwrap_or_else(|| self.peek())
    }

    fn starts_construct(&mut self) -> bool {
        let starts = self.allow_construct
            && matches!(&self.peek().kind, TokenKind::LeftBrace)
            && (matches!(
                &self.peek_n(1).kind,
                TokenKind::DotDot | TokenKind::RightBrace
            ) || (matches!(&self.peek_n(1).kind, TokenKind::Identifier(_))
                && matches!(&self.peek_n(2).kind, TokenKind::Colon)));
        self.used_constructor |= starts;
        starts
    }

    fn advance(&mut self) -> &Token {
        let index = self.current;

        if !matches!(&self.tokens[self.current].kind, TokenKind::Eof) {
            self.current += 1;
        }

        &self.tokens[index]
    }

    fn error(&self, message: String) -> Diagnostic {
        Diagnostic::new(message, self.peek().span)
    }
}

fn parse_float_literal(text: String, span: Span) -> Expr {
    let kind = if let Some(value) = text.strip_suffix("f32") {
        ExprKind::Float {
            text: value.to_owned(),
            explicit_type: Some(Type::F32),
        }
    } else if let Some(value) = text.strip_suffix("f64") {
        ExprKind::Float {
            text: value.to_owned(),
            explicit_type: Some(Type::F64),
        }
    } else {
        ExprKind::Float {
            text,
            explicit_type: None,
        }
    };

    Expr { kind, span }
}

fn parse_array_length(digits: &str, span: Span) -> ParseResult<usize> {
    let value = digits
        .parse::<u64>()
        .map_err(|_| Diagnostic::new("array length is too large", span))?;

    if value == 0 {
        return Err(Diagnostic::new(
            "array length must be greater than zero",
            span,
        ));
    }

    if value > i64::MAX as u64 {
        return Err(Diagnostic::new("array length is too large", span));
    }

    usize::try_from(value).map_err(|_| Diagnostic::new("array length is too large", span))
}

#[cfg(test)]
mod tests {
    use crate::ast::{
        BinaryOp, ExprKind, IntegerLiteral, Item, ReturnTypeRef, StmtKind, TypeRef, TypeRefKind,
        TypeSpec, UnaryOp,
    };
    use crate::lexer::lex;
    use crate::source::Span;

    use super::{MAX_SYNTAX_NESTING, parse};

    #[test]
    fn defer_prefix_is_contextual_and_keeps_the_call_span() {
        let source = "defer jobs::finish(1);";
        let program = parse(lex(source).unwrap()).unwrap();
        let statement = program.statement(0);
        let StmtKind::Defer { value } = &statement.kind else {
            panic!("expected deferred call");
        };
        assert_eq!(statement.span, Span::new(0, source.len()));
        assert_eq!(value.span, Span::new(6, source.len() - 1));

        let ordinary = "mut defer:i64=0; defer=1; defer(2); defer::finish(3);";
        let program = parse(lex(ordinary).unwrap()).unwrap();
        assert!(matches!(
            program.statement(0).kind,
            StmtKind::Binding { .. }
        ));
        assert!(matches!(
            program.statement(1).kind,
            StmtKind::Assignment { .. }
        ));
        for index in [2, 3] {
            assert!(matches!(
                program.statement(index).kind,
                StmtKind::Call { .. }
            ));
        }
        for invalid in ["defer value;", "defer f() + 1;", "defer f()"] {
            assert!(parse(lex(invalid).unwrap()).is_err(), "{invalid}");
        }
    }

    #[test]
    fn inference_spans_only_mark_the_outer_binding_type() {
        let source = "fn f(infer: i64) -> void {
            let x: /* before */ infer = infer;
            (a, _): = (x, 2);
            y: i64 = read()?;
            for (i:, v: infer in borrow values) {}
            T::Some { value: item } = opt else { return; };
            done: = fn [](n: i64) -> i64 { k: infer = n; return k; };
        }";
        let (_, syntax) = super::parse_module_with_syntax(lex(source).unwrap()).unwrap();
        let text = |span: Span| &source[span.start()..span.end()];
        let sites: Vec<_> = syntax
            .bindings
            .iter()
            .map(|b| {
                (
                    text(b.start),
                    b.inference.map(|s| {
                        assert_eq!(text(s.colon), ":");
                        s.keyword.map(text).unwrap_or("")
                    }),
                )
            })
            .collect();
        assert_eq!(
            sites,
            [
                ("let", Some("infer")),
                ("(", Some("")),
                ("y", None),
                ("i", Some("")),
                ("v", Some("infer")),
                ("T", None),
                ("done", Some("")),
                ("k", Some("infer")),
            ]
        );
    }

    #[test]
    fn binding_else_keeps_the_value_else_and_closes_before_the_success_arm() {
        let source = "fn read(e: E, c: bool) -> i64:
    let E::Some { value: x }
        = if c { e } else { E::None {} }
    else: // fallback
        if c { return 0; }
        else:
            return 1; // two blocks end here
    E::Some { value: y } = e else { return 2; };
    return x + y;";
        let (module, syntax) = super::parse_module_with_syntax(lex(source).unwrap()).unwrap();
        let Item::FunctionDefinition(f) = &module.program.items[0] else {
            panic!("expected read")
        };
        let StmtKind::BindingElse { arm, else_span, .. } = &f.body[0].kind else {
            panic!("expected binding-else")
        };
        assert_eq!(else_span.start(), source.find("else:").unwrap());
        let end = source.find(" // two").unwrap();
        assert_eq!(f.body[0].span.end(), end);
        assert_eq!(arm.body[0].span.end(), source.find("};").unwrap() + 2);

        let [yes, no, first, second, function] = syntax.blocks.as_slice() else {
            panic!("expected two branches, two fallbacks and a function")
        };
        assert!(!yes.binding_else && !no.binding_else && !function.binding_else);
        assert!(first.binding_else && first.indented);
        assert!(second.binding_else && !second.indented);
        assert_eq!(no.close, Span::empty(end));
        assert_eq!(first.close, no.close);
    }

    #[test]
    fn binding_else_indents_from_the_start_of_the_statement() {
        for prefix in [
            "",
            "print(1); ",
            "if c {} ",
            "if c:\n        print(1);\n    ",
        ] {
            for keyword in ["", "let ", "let\n        "] {
                let source = format!(
                    "fn f(e: E) -> i64:
    {prefix}{keyword}E::Some {{ value: x }}
        = if c {{ e }}
        else {{ e }} else:
        return 0;
    return x;"
                );
                parse(lex(&source).unwrap()).unwrap();
                let bad = source.replace("        return 0;", "    return 0;");
                let err = lex(&bad).unwrap_err();
                assert_eq!(err.primary_span().unwrap().start(), bad.rfind(':').unwrap());
            }
        }
    }

    #[test]
    fn binding_else_reports_the_unexpected_delimiter() {
        for (body, at) in [
            ("E::A{} = e else { return; } print(1);", "print"),
            ("E::A{} = e else:\n    return;\n;", "; }"),
            ("E::A{} = e else:\nreturn;", ":\n"),
            ("E::A{}: = e else:\n    return;", ": ="),
            ("x: = if c { e } else:\n    e;", ":\n"),
        ] {
            let source = format!("fn f() -> void {{ {body} }}");
            let err = lex(&source).and_then(parse).unwrap_err();
            assert_eq!(
                err.primary_span().unwrap().start(),
                source.find(at).unwrap(),
                "{source}"
            );
        }
    }

    #[test]
    fn indented_binding_else_counts_the_implicit_success_arms() {
        let binding = "    E::A {} = e else:\n        return;\n";
        let mut source = format!("fn f(e: E) -> void:\n{}", binding.repeat(7));
        parse(lex(&source).unwrap()).unwrap();
        source.push_str(binding);
        let err = parse(lex(&source).unwrap()).unwrap_err();
        assert!(err.message().contains("after expanding binding-else"));
        assert_eq!(
            err.primary_span().unwrap().start(),
            source.rfind('=').unwrap()
        );
    }

    #[test]
    fn parses_binding() {
        let program = parse(lex("x: i64 = 42;").unwrap()).unwrap();

        let StmtKind::Binding {
            mutable,
            name,
            type_spec,
            value,
        } = &program.statement(0).kind
        else {
            panic!("expected binding");
        };

        assert!(!mutable);
        assert_eq!(name, "x");
        assert_eq!(
            *type_spec,
            TypeSpec::Explicit(TypeRef {
                kind: TypeRefKind::Named("i64".into()),
                span: Span::new(3, 6),
            })
        );
        assert_eq!(value.kind, ExprKind::Integer(IntegerLiteral::decimal("42")));
        assert_eq!(value.span, Span::new(9, 11));
        assert_eq!(program.statement(0).span, Span::new(0, 12));
    }

    #[test]
    fn parses_product_type_construction_and_field_access() {
        let source = "type Point { x: f64, y: f64 = 0.0, } point: Point = Point { x: 1.0, }; print(point.y);";
        let program = parse(lex(source).unwrap()).unwrap();

        let Item::TypeDefinition(definition) = &program.items[0] else {
            panic!("expected type definition");
        };
        assert_eq!(definition.name, "Point");
        assert_eq!(definition.fields.len(), 2);
        assert!(definition.fields[0].default.is_none());
        assert!(definition.fields[1].default.is_some());

        let StmtKind::Binding {
            type_spec, value, ..
        } = &program.statement(0).kind
        else {
            panic!("expected binding");
        };
        assert!(matches!(
            type_spec,
            TypeSpec::Explicit(TypeRef {
                kind: TypeRefKind::Named(name),
                ..
            }) if name == "Point"
        ));
        assert!(matches!(value.kind, ExprKind::Construct { .. }));

        let StmtKind::Print { value } = &program.statement(1).kind else {
            panic!("expected print");
        };
        assert!(matches!(value.kind, ExprKind::FieldAccess { .. }));
    }

    #[test]
    fn parses_fixed_array_type_literal_and_index() {
        let program =
            parse(lex("values: [i64; 2] = [10, 20]; print(values[1]);").unwrap()).unwrap();

        let StmtKind::Binding {
            type_spec, value, ..
        } = &program.statement(0).kind
        else {
            panic!("expected binding");
        };
        assert!(matches!(
            type_spec,
            TypeSpec::Explicit(TypeRef {
                kind: TypeRefKind::Array { element, length: 2 },
                ..
            }) if element.is_named("i64")
        ));
        assert!(matches!(&value.kind, ExprKind::Array(values) if values.len() == 2));

        let StmtKind::Print { value } = &program.statement(1).kind else {
            panic!("expected print");
        };
        assert!(matches!(value.kind, ExprKind::Index { .. }));
    }

    #[test]
    fn rejects_empty_array_literal() {
        let error = parse(lex("values: [i64; 1] = [];").unwrap()).unwrap_err();

        assert_eq!(
            error.message(),
            "array literal must contain at least one value"
        );
    }

    #[test]
    fn rejects_zero_length_array_type() {
        let error = parse(lex("values: [i64; 0] = [1];").unwrap()).unwrap_err();

        assert_eq!(error.message(), "array length must be greater than zero");
    }

    #[test]
    fn rejects_array_length_beyond_the_language_limit() {
        let error = parse(lex("values: [i64; 9223372036854775808] = [1];").unwrap()).unwrap_err();

        assert_eq!(error.message(), "array length is too large");
        assert_eq!(error.primary_span(), Some(Span::new(14, 33)));
    }

    #[test]
    fn rejects_inferred_array_element_type() {
        let error = parse(lex("values: [infer; 1] = [1];").unwrap()).unwrap_err();

        assert_eq!(
            error.message(),
            "array element type must be written explicitly"
        );
    }

    #[test]
    fn preserves_nested_array_type_structure() {
        let program =
            parse(lex("values: [[i64; 2]; 3] = [[1, 2], [3, 4], [5, 6]];").unwrap()).unwrap();

        let StmtKind::Binding { type_spec, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };
        let TypeSpec::Explicit(TypeRef {
            kind: TypeRefKind::Array { element, length: 3 },
            ..
        }) = type_spec
        else {
            panic!("expected outer array type");
        };
        assert!(matches!(
            &element.kind,
            TypeRefKind::Array {
                element: inner,
                length: 2,
            } if inner.is_named("i64")
        ));
    }

    #[test]
    fn parses_function_definition_call_and_return() {
        let program = parse(
            lex("fn identity(value: i64) -> i64 { return value; }
                 answer: i64 = identity(42);")
            .unwrap(),
        )
        .unwrap();

        let Item::FunctionDefinition(function) = &program.items[0] else {
            panic!("expected function definition");
        };
        assert_eq!(function.name, "identity");
        assert!(!function.is_const);
        assert_eq!(function.parameters.len(), 1);
        assert_eq!(function.parameters[0].name, "value");
        assert!(matches!(function.return_type, ReturnTypeRef::Value(ref ty) if ty.is_named("i64")));
        assert!(matches!(function.body[0].kind, StmtKind::Return { .. }));

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };
        assert!(matches!(value.kind, ExprKind::Call { ref name, .. } if name == "identity"));
    }

    #[test]
    fn const_fn_preserves_declaration_spans_and_contextual_identifiers() {
        let source = r#"pub const extern: i64 = 2;
            const fn from(x: i64) -> i64 { return x + extern; }
            pub const fn let(x: i64) -> i64 { return from(x); }
            extern "C" fn host() -> i64;
            callback: = fn []() -> i64 { return 0; };"#;
        let module = super::parse_module(lex(source).unwrap()).unwrap();
        let [
            Item::ConstantDefinition(value),
            Item::FunctionDefinition(private),
            Item::FunctionDefinition(public),
            Item::FunctionDefinition(host),
            Item::Statement(_),
            Item::FunctionDefinition(closure),
        ] = module.program.items.as_slice()
        else {
            panic!("expected a constant, three named functions, a binding and a closure");
        };
        assert_eq!(value.name, "extern");
        assert_eq!(private.name, "from");
        assert_eq!(public.name, "let");
        assert!(private.is_const && public.is_const);
        assert!(!host.is_const && !closure.is_const);
        assert_eq!(private.span.start(), source.find("const fn from").unwrap());
        assert_eq!(
            &source[public.span.start()..public.span.end()],
            "const fn let(x: i64) -> i64 { return from(x); }"
        );
        assert_eq!(
            module.exports,
            [
                ("extern".into(), value.name_span),
                ("let".into(), public.name_span)
            ]
        );
    }

    #[test]
    fn const_fn_diagnoses_generics_and_external_declarations() {
        for source in [
            "const fn id<T>(x: T) -> T { return x; }",
            "pub const fn count<const N: i64>() -> i64 { return N; }",
        ] {
            let err = super::parse_module(lex(source).unwrap()).unwrap_err();
            let start = source.find('<').unwrap();
            assert_eq!(err.primary_span(), Some(Span::new(start, start + 1)));
            assert!(err.message().contains("without generic parameters"));
        }
        for source in [
            r#"const extern "C" fn host() -> i64;"#,
            r#"pub extern "C" const fn host() -> i64;"#,
            r#"extern "C" from "api" { pub const fn host() -> i64; }"#,
        ] {
            let err = super::parse_module(lex(source).unwrap()).unwrap_err();
            let start = source.find("const").unwrap();
            assert_eq!(err.primary_span(), Some(Span::new(start, start + 5)));
            assert_eq!(
                err.message(),
                "external functions cannot be declared const fn"
            );
        }
    }

    #[test]
    fn rejects_empty_product_type() {
        let error = parse(lex("type Empty {}").unwrap()).unwrap_err();

        assert_eq!(error.message(), "product type must have at least one field");
        assert_eq!(error.primary_span(), Some(Span::new(11, 13)));
    }

    #[test]
    fn parses_mutable_binding() {
        let program = parse(lex("mut x: i64 = 1;").unwrap()).unwrap();

        let StmtKind::Binding { mutable, name, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert!(*mutable);
        assert_eq!(name, "x");
        assert_eq!(program.statement(0).span, Span::new(0, 15));
    }

    #[test]
    fn parses_assignment() {
        let program = parse(lex("x = x + 1;").unwrap()).unwrap();

        let StmtKind::Assignment { target, value } = &program.statement(0).kind else {
            panic!("expected assignment");
        };

        assert_eq!(target.name, "x");
        assert_eq!(target.name_span, Span::new(0, 1));
        assert!(target.projections.is_empty());
        assert_eq!(value.span, Span::new(4, 9));
        assert_eq!(program.statement(0).span, Span::new(0, 10));
    }

    #[test]
    fn parses_nested_array_element_assignment() {
        let program = parse(lex("matrix[row][column] = 42;").unwrap()).unwrap();
        let StmtKind::Assignment { target, value } = &program.statement(0).kind else {
            panic!("expected assignment");
        };

        assert_eq!(target.name, "matrix");
        assert_eq!(target.projections.len(), 2);
        assert_eq!(target.span, Span::new(0, 19));
        assert_eq!(value.span, Span::new(22, 24));
    }

    #[test]
    fn explains_that_fields_cannot_be_assigned_directly() {
        let tokens = lex("type Point { x: f64, }
             point: Point = Point { x: 1.0, };
             point.x = 2.0;")
        .unwrap();
        let error = parse(tokens).unwrap_err();

        assert_eq!(
            error.message(),
            "fields cannot be assigned directly; construct a new value and reassign the whole mutable binding"
        );
    }

    #[test]
    fn parses_infer() {
        let program = parse(lex("x: infer = 1 + 2;").unwrap()).unwrap();

        let StmtKind::Binding { type_spec, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert_eq!(*type_spec, TypeSpec::Infer);
    }

    #[test]
    fn parses_float_without_explicit_type() {
        let program = parse(lex("x: f32 = 0.1;").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert_eq!(
            value.kind,
            ExprKind::Float {
                text: "0.1".into(),
                explicit_type: None
            }
        );
    }

    #[test]
    fn multiplication_has_higher_precedence() {
        let program = parse(lex("x: i64 = 1 + 2 * 3;").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        let ExprKind::Binary { op, right, .. } = &value.kind else {
            panic!("expected binary expression");
        };

        assert_eq!(*op, BinaryOp::Add);
        assert_eq!(value.span, Span::new(9, 18));

        assert!(matches!(
            &right.kind,
            ExprKind::Binary {
                op: BinaryOp::Multiply,
                ..
            }
        ));
        assert_eq!(right.span, Span::new(13, 18));
    }

    #[test]
    fn comparison_has_lower_precedence_than_arithmetic() {
        let program = parse(lex("x: bool = 1 + 2 < 4;").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        let ExprKind::Binary { op, left, .. } = &value.kind else {
            panic!("expected comparison");
        };

        assert_eq!(*op, BinaryOp::Less);
        assert!(matches!(
            &left.kind,
            ExprKind::Binary {
                op: BinaryOp::Add,
                ..
            }
        ));
    }

    #[test]
    fn parses_boolean_literal_and_not() {
        let program = parse(lex("x: bool = !false;").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert!(matches!(
            &value.kind,
            ExprKind::Unary {
                op: UnaryOp::Not,
                ..
            }
        ));
    }

    #[test]
    fn block_conditions_resume_after_nested_constructors() {
        let source = "if ok(Flag { value: true }) && ready { answer: = 7; }";
        let program = parse(lex(source).unwrap()).unwrap();
        let StmtKind::If {
            condition,
            then_body,
            ..
        } = &program.statement(0).kind
        else {
            panic!("expected if");
        };
        assert_eq!(
            &source[condition.span.start()..condition.span.end()],
            "ok(Flag { value: true }) && ready"
        );
        assert!(matches!(then_body[0].kind, StmtKind::Binding { .. }));
        let ExprKind::Logical { left, .. } = &condition.kind else {
            panic!("expected conjunction");
        };
        let ExprKind::Call { arguments, .. } = &left.kind else {
            panic!("expected call");
        };
        let arg = &arguments[0];
        assert_eq!(
            &source[arg.span.start()..arg.span.end()],
            "Flag { value: true }"
        );
        assert!(matches!(arg.kind, ExprKind::Construct { .. }));
    }

    #[test]
    fn block_conditions_still_require_grouping_for_direct_constructors() {
        for source in [
            "if ready {}",
            "if (Flag { value: true }).value {}",
            "while check(Option::<i64>::None {}) && ready {}",
            "if check(Box::<bool> { value: true }) {}",
        ] {
            parse(lex(source).unwrap()).unwrap();
        }
        for source in [
            "if Flag { value: true }.value {}",
            "if check(Flag { value: true } {}",
            "while [Flag { value: true }[0].value {}",
        ] {
            assert!(parse(lex(source).unwrap()).is_err(), "{source}");
        }
    }

    #[test]
    fn parses_if_else_blocks() {
        let program = parse(lex("if true { print(1); } else { print(2); }").unwrap()).unwrap();

        let StmtKind::If {
            condition,
            then_body,
            else_body,
        } = &program.statement(0).kind
        else {
            panic!("expected if statement");
        };

        assert_eq!(condition.kind, ExprKind::Boolean(true));
        assert_eq!(then_body.len(), 1);
        assert_eq!(else_body.len(), 1);
        assert_eq!(program.statement(0).span, Span::new(0, 40));
    }

    #[test]
    fn parses_else_if_chain_as_nested_else_branch() {
        let source = "if false { print(1); } else if true { print(2); } else if false { print(3); } else { print(4); }";
        let program = parse(lex(source).unwrap()).unwrap();

        let StmtKind::If { else_body, .. } = &program.statement(0).kind else {
            panic!("expected outer if");
        };
        let StmtKind::If {
            condition,
            then_body,
            else_body,
        } = &else_body[0].kind
        else {
            panic!("expected nested if in else branch");
        };
        assert_eq!(condition.kind, ExprKind::Boolean(true));
        assert_eq!(then_body.len(), 1);
        assert_eq!(else_body.len(), 1);
        let StmtKind::If { else_body, .. } = &else_body[0].kind else {
            panic!("expected third if");
        };
        assert_eq!(else_body.len(), 1);
        assert_eq!(program.statement(0).span, Span::new(0, source.len()));
    }

    #[test]
    fn else_if_requires_a_condition_and_block() {
        for source in [
            "if true {} else if {}",
            "if false {} else if true",
            "if false {} else if true print(1);",
            "if false {} else print(1);",
        ] {
            assert!(parse(lex(source).unwrap()).is_err(), "{source}");
        }
    }

    #[test]
    fn rejects_unbounded_else_if_chains_without_stack_overflow() {
        // Sequential braces do not increase delimiter nesting. The implicit
        // nested If AST still needs to obey the parser's nesting budget.
        let allowed = format!(
            "{}{}",
            "if false {} else ".repeat(8),
            "if true { print(1); }"
        );
        assert!(parse(lex(&allowed).unwrap()).is_ok());

        let excessive = format!(
            "{}{}",
            "if false {} else ".repeat(MAX_SYNTAX_NESTING + 50),
            "if true {}"
        );
        let error = parse(lex(&excessive).unwrap()).unwrap_err();
        assert!(error.message().contains("exceeds"), "{error:?}");
        let span = error.primary_span().unwrap();
        assert!(span.start() < span.end());
        assert!(span.end() <= excessive.len());
    }

    #[test]
    fn parses_while_block() {
        let program = parse(lex("while true { print(1); }").unwrap()).unwrap();

        let StmtKind::While { condition, body } = &program.statement(0).kind else {
            panic!("expected while statement");
        };

        assert_eq!(condition.kind, ExprKind::Boolean(true));
        assert_eq!(body.len(), 1);
        assert_eq!(program.statement(0).span, Span::new(0, 24));
    }

    #[test]
    fn parses_break_and_continue() {
        let program = parse(lex("while true { continue; break; }").unwrap()).unwrap();

        let StmtKind::While { body, .. } = &program.statement(0).kind else {
            panic!("expected while statement");
        };

        assert_eq!(body[0].kind, StmtKind::Continue);
        assert_eq!(body[1].kind, StmtKind::Break);
        assert_eq!(body[0].span, Span::new(13, 22));
        assert_eq!(body[1].span, Span::new(23, 29));
    }

    #[test]
    fn parses_for_block() {
        let source = "for (mut i: i64 = 0; i < 3; i = i + 1) { print(i); }";
        let program = parse(lex(source).unwrap()).unwrap();

        let StmtKind::For {
            initializer,
            condition,
            update,
            body,
        } = &program.statement(0).kind
        else {
            panic!("expected for statement");
        };

        assert!(matches!(initializer.kind, StmtKind::Binding { .. }));
        assert!(matches!(condition.kind, ExprKind::Binary { .. }));
        assert!(matches!(update.kind, StmtKind::Assignment { .. }));
        assert_eq!(body.len(), 1);
        assert_eq!(program.statement(0).span, Span::new(0, source.len()));
    }

    #[test]
    fn parses_for_block_with_assignment_as_start() {
        let source = "mut i: i64 = 3; for (i = 0; i < 3; i = i + 1) { print(i); }";
        let program = parse(lex(source).unwrap()).unwrap();

        let StmtKind::For { initializer, .. } = &program.statement(1).kind else {
            panic!("expected for statement");
        };

        assert!(matches!(initializer.kind, StmtKind::Assignment { .. }));
    }

    #[test]
    fn requires_parentheses_around_for_header() {
        let error =
            parse(lex("for mut i: i64 = 0; i < 3; i = i + 1 { print(i); }").unwrap()).unwrap_err();

        assert_eq!(error.message(), "expected `(` after `for`");
    }

    #[test]
    fn reports_missing_closing_parenthesis_in_for_header() {
        let error =
            parse(lex("for (mut i: i64 = 0; i < 3; i = i + 1 { print(i); }").unwrap()).unwrap_err();

        assert_eq!(error.message(), "expected `)` after the `for` update");
    }

    #[test]
    fn unary_span_includes_operator() {
        let program = parse(lex("x: i64 = -1;").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert_eq!(value.span, Span::new(9, 11));
    }

    #[test]
    fn parenthesized_span_includes_parentheses() {
        let program = parse(lex("x: i64 = (1 + 2);").unwrap()).unwrap();

        let StmtKind::Binding { value, .. } = &program.statement(0).kind else {
            panic!("expected binding");
        };

        assert_eq!(value.span, Span::new(9, 16));
    }

    #[test]
    fn reports_missing_semicolon_at_end_of_input() {
        let error = parse(lex("x: i64 = 1").unwrap()).unwrap_err();

        assert_eq!(error.message(), "expected Semicolon, found Eof");
        assert_eq!(error.primary_span(), Some(Span::empty(10)));
    }

    #[test]
    fn print_span_covers_keyword_through_semicolon() {
        let program = parse(lex("  print(1);").unwrap()).unwrap();
        let statement = program.statement(0);

        let StmtKind::Print { value } = &statement.kind else {
            panic!("expected print");
        };

        assert_eq!(statement.span, Span::new(2, 11));
        assert_eq!(value.span, Span::new(8, 9));
    }
}
