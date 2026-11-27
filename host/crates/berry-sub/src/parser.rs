use crate::ast::*;
use crate::error::Error;
use crate::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse_program(mut self) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn expect(&mut self, kind: &TokenKind) -> Result<Token, Error> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            let token = self.peek();
            Err(Error::parse(
                format!(
                    "expected {}, found {}",
                    describe(kind),
                    describe(&token.kind)
                ),
                token.line,
                token.column,
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Token), Error> {
        let token = self.peek().clone();
        if let TokenKind::Ident(name) = &token.kind {
            let name = name.clone();
            self.advance();
            Ok((name, token))
        } else {
            Err(Error::parse(
                format!("expected identifier, found {}", describe(&token.kind)),
                token.line,
                token.column,
            ))
        }
    }

    fn parse_block_until(&mut self, terminators: &[TokenKind]) -> Result<Vec<Stmt>, Error> {
        let mut stmts = Vec::new();
        loop {
            let token = self.peek();
            if matches!(token.kind, TokenKind::Eof) {
                return Err(Error::parse(
                    "unexpected end of file (missing 'end')",
                    token.line,
                    token.column,
                ));
            }
            if terminators.iter().any(|t| self.check(t)) {
                break;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Error> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Var => {
                self.advance();
                let (name, name_token) = self.expect_ident()?;
                self.expect(&TokenKind::Eq)?;
                let value = self.parse_expr()?;
                Ok(Stmt::new(
                    StmtKind::Var { name, value },
                    name_token.line,
                    name_token.column,
                ))
            }
            TokenKind::Def => {
                self.advance();
                let (name, name_token) = self.expect_ident()?;
                self.expect(&TokenKind::LParen)?;
                let mut params = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        let (param, _) = self.expect_ident()?;
                        params.push(param);
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            if self.check(&TokenKind::RParen) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen)?;
                let body = self.parse_block_until(&[TokenKind::End])?;
                self.expect(&TokenKind::End)?;
                Ok(Stmt::new(
                    StmtKind::Def { name, params, body },
                    name_token.line,
                    name_token.column,
                ))
            }
            TokenKind::If => self.parse_if(),
            TokenKind::While => {
                self.advance();
                let cond = self.parse_expr()?;
                let body = self.parse_block_until(&[TokenKind::End])?;
                self.expect(&TokenKind::End)?;
                Ok(Stmt::new(
                    StmtKind::While { cond, body },
                    token.line,
                    token.column,
                ))
            }
            TokenKind::For => {
                self.advance();
                let (name, _) = self.expect_ident()?;
                self.expect(&TokenKind::Colon)?;
                let iter = self.parse_expr()?;
                let body = self.parse_block_until(&[TokenKind::End])?;
                self.expect(&TokenKind::End)?;
                Ok(Stmt::new(
                    StmtKind::For { name, iter, body },
                    token.line,
                    token.column,
                ))
            }
            TokenKind::Break => {
                self.advance();
                Ok(Stmt::new(StmtKind::Break, token.line, token.column))
            }
            TokenKind::Continue => {
                self.advance();
                Ok(Stmt::new(StmtKind::Continue, token.line, token.column))
            }
            TokenKind::Return => {
                self.advance();
                let value = if self.check(&TokenKind::End)
                    || self.check(&TokenKind::Elif)
                    || self.check(&TokenKind::Else)
                    || self.check(&TokenKind::Eof)
                {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                Ok(Stmt::new(StmtKind::Return(value), token.line, token.column))
            }
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, Error> {
        let start = self.peek().clone();
        self.advance(); // if
        let mut branches = Vec::new();
        let cond = self.parse_expr()?;
        let body = self.parse_block_until(&[TokenKind::Elif, TokenKind::Else, TokenKind::End])?;
        branches.push((cond, body));

        while self.check(&TokenKind::Elif) {
            self.advance();
            let cond = self.parse_expr()?;
            let body =
                self.parse_block_until(&[TokenKind::Elif, TokenKind::Else, TokenKind::End])?;
            branches.push((cond, body));
        }

        let else_body = if self.check(&TokenKind::Else) {
            self.advance();
            Some(self.parse_block_until(&[TokenKind::End])?)
        } else {
            None
        };

        self.expect(&TokenKind::End)?;
        Ok(Stmt::new(
            StmtKind::If {
                branches,
                else_body,
            },
            start.line,
            start.column,
        ))
    }

    fn parse_expr_or_assign(&mut self) -> Result<Stmt, Error> {
        let expr = self.parse_expr()?;
        let token = self.peek().clone();

        if matches!(token.kind, TokenKind::Eq) {
            self.advance();
            let target = expr_to_target(expr)?;
            let value = self.parse_expr()?;
            return Ok(Stmt::new(
                StmtKind::Assign { target, value },
                token.line,
                token.column,
            ));
        }

        let compound = match token.kind {
            TokenKind::PlusEq => Some(BinaryOp::Add),
            TokenKind::MinusEq => Some(BinaryOp::Sub),
            TokenKind::StarEq => Some(BinaryOp::Mul),
            TokenKind::SlashEq => Some(BinaryOp::Div),
            TokenKind::PercentEq => Some(BinaryOp::Rem),
            _ => None,
        };
        if let Some(op) = compound {
            self.advance();
            let target = expr_to_target(expr.clone())?;
            let value = self.parse_expr()?;
            let combined = Expr::new(
                ExprKind::Binary(op, Box::new(expr), Box::new(value)),
                token.line,
                token.column,
            );
            return Ok(Stmt::new(
                StmtKind::Assign {
                    target,
                    value: combined,
                },
                token.line,
                token.column,
            ));
        }

        Ok(Stmt::new(StmtKind::Expr(expr), token.line, token.column))
    }

    pub fn parse_expr(&mut self) -> Result<Expr, Error> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_and()?;
        while self.check(&TokenKind::OrOr) {
            let token = self.advance();
            let right = self.parse_and()?;
            expr = Expr::new(
                ExprKind::Binary(BinaryOp::Or, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_and(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_equality()?;
        while self.check(&TokenKind::AndAnd) {
            let token = self.advance();
            let right = self.parse_equality()?;
            expr = Expr::new(
                ExprKind::Binary(BinaryOp::And, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_equality(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_comparison()?;
        loop {
            let op = if self.check(&TokenKind::EqEq) {
                BinaryOp::Eq
            } else if self.check(&TokenKind::BangEq) {
                BinaryOp::Ne
            } else {
                break;
            };
            let token = self.advance();
            let right = self.parse_comparison()?;
            expr = Expr::new(
                ExprKind::Binary(op, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_comparison(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_additive()?;
        loop {
            let op = if self.check(&TokenKind::Lt) {
                BinaryOp::Lt
            } else if self.check(&TokenKind::LtEq) {
                BinaryOp::Le
            } else if self.check(&TokenKind::Gt) {
                BinaryOp::Gt
            } else if self.check(&TokenKind::GtEq) {
                BinaryOp::Ge
            } else {
                break;
            };
            let token = self.advance();
            let right = self.parse_additive()?;
            expr = Expr::new(
                ExprKind::Binary(op, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_additive(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_multiplicative()?;
        loop {
            let op = if self.check(&TokenKind::Plus) {
                BinaryOp::Add
            } else if self.check(&TokenKind::Minus) {
                BinaryOp::Sub
            } else {
                break;
            };
            let token = self.advance();
            let right = self.parse_multiplicative()?;
            expr = Expr::new(
                ExprKind::Binary(op, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_unary()?;
        loop {
            let op = if self.check(&TokenKind::Star) {
                BinaryOp::Mul
            } else if self.check(&TokenKind::Slash) {
                BinaryOp::Div
            } else if self.check(&TokenKind::Percent) {
                BinaryOp::Rem
            } else {
                break;
            };
            let token = self.advance();
            let right = self.parse_unary()?;
            expr = Expr::new(
                ExprKind::Binary(op, Box::new(expr), Box::new(right)),
                token.line,
                token.column,
            );
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, Error> {
        if self.check(&TokenKind::Bang) {
            let token = self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::new(
                ExprKind::Unary(UnaryOp::Not, Box::new(expr)),
                token.line,
                token.column,
            ));
        }
        if self.check(&TokenKind::Minus) {
            let token = self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr::new(
                ExprKind::Unary(UnaryOp::Neg, Box::new(expr)),
                token.line,
                token.column,
            ));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Error> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.check(&TokenKind::LParen) {
                let token = self.advance();
                let mut args = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            if self.check(&TokenKind::RParen) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen)?;
                expr = Expr::new(
                    ExprKind::Call(Box::new(expr), args),
                    token.line,
                    token.column,
                );
            } else if self.check(&TokenKind::LBracket) {
                let token = self.advance();
                let index = self.parse_expr()?;
                self.expect(&TokenKind::RBracket)?;
                expr = Expr::new(
                    ExprKind::Index(Box::new(expr), Box::new(index)),
                    token.line,
                    token.column,
                );
            } else if self.check(&TokenKind::Dot) {
                let token = self.advance();
                let (name, _) = self.expect_ident()?;
                expr = Expr::new(
                    ExprKind::Member(Box::new(expr), name),
                    token.line,
                    token.column,
                );
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Error> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Int(value) => {
                self.advance();
                Ok(Expr::new(ExprKind::Int(value), token.line, token.column))
            }
            TokenKind::Real(value) => {
                self.advance();
                Ok(Expr::new(ExprKind::Real(value), token.line, token.column))
            }
            TokenKind::Str(value) => {
                self.advance();
                Ok(Expr::new(ExprKind::Str(value), token.line, token.column))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(true), token.line, token.column))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(false), token.line, token.column))
            }
            TokenKind::Nil => {
                self.advance();
                Ok(Expr::new(ExprKind::Nil, token.line, token.column))
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr::new(ExprKind::Var(name), token.line, token.column))
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RParen)?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            if self.check(&TokenKind::RBracket) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RBracket)?;
                Ok(Expr::new(ExprKind::List(items), token.line, token.column))
            }
            TokenKind::LBrace => {
                self.advance();
                let mut entries = Vec::new();
                if !self.check(&TokenKind::RBrace) {
                    loop {
                        let key_token = self.peek().clone();
                        let key = match key_token.kind {
                            TokenKind::Str(key) => {
                                self.advance();
                                key
                            }
                            TokenKind::Ident(key) => {
                                self.advance();
                                key
                            }
                            _ => {
                                return Err(Error::parse(
                                    "expected string or identifier as map key",
                                    key_token.line,
                                    key_token.column,
                                ))
                            }
                        };
                        self.expect(&TokenKind::Colon)?;
                        let value = self.parse_expr()?;
                        entries.push((key, value));
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            if self.check(&TokenKind::RBrace) {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RBrace)?;
                Ok(Expr::new(ExprKind::Map(entries), token.line, token.column))
            }
            _ => Err(Error::parse(
                format!("unexpected token {}", describe(&token.kind)),
                token.line,
                token.column,
            )),
        }
    }
}

fn expr_to_target(expr: Expr) -> Result<AssignTarget, Error> {
    match expr.kind {
        ExprKind::Var(name) => Ok(AssignTarget::Var(name)),
        ExprKind::Index(base, index) => Ok(AssignTarget::Index(base, index)),
        ExprKind::Member(base, name) => Ok(AssignTarget::Member(base, name)),
        _ => Err(Error::parse(
            "invalid assignment target",
            expr.line,
            expr.column,
        )),
    }
}

fn describe(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(name) => format!("identifier '{}'", name),
        TokenKind::Int(value) => format!("integer '{}'", value),
        TokenKind::Real(value) => format!("real '{}'", value),
        TokenKind::Str(_) => "string".to_string(),
        TokenKind::Var => "'var'".to_string(),
        TokenKind::Def => "'def'".to_string(),
        TokenKind::If => "'if'".to_string(),
        TokenKind::Elif => "'elif'".to_string(),
        TokenKind::Else => "'else'".to_string(),
        TokenKind::While => "'while'".to_string(),
        TokenKind::For => "'for'".to_string(),
        TokenKind::Break => "'break'".to_string(),
        TokenKind::Continue => "'continue'".to_string(),
        TokenKind::Return => "'return'".to_string(),
        TokenKind::End => "'end'".to_string(),
        TokenKind::True => "'true'".to_string(),
        TokenKind::False => "'false'".to_string(),
        TokenKind::Nil => "'nil'".to_string(),
        TokenKind::Plus => "'+'".to_string(),
        TokenKind::Minus => "'-'".to_string(),
        TokenKind::Star => "'*'".to_string(),
        TokenKind::Slash => "'/'".to_string(),
        TokenKind::Percent => "'%'".to_string(),
        TokenKind::Eq => "'='".to_string(),
        TokenKind::EqEq => "'=='".to_string(),
        TokenKind::Bang => "'!'".to_string(),
        TokenKind::BangEq => "'!='".to_string(),
        TokenKind::Lt => "'<'".to_string(),
        TokenKind::LtEq => "'<='".to_string(),
        TokenKind::Gt => "'>'".to_string(),
        TokenKind::GtEq => "'>='".to_string(),
        TokenKind::AndAnd => "'&&'".to_string(),
        TokenKind::OrOr => "'||'".to_string(),
        TokenKind::PlusEq => "'+='".to_string(),
        TokenKind::MinusEq => "'-='".to_string(),
        TokenKind::StarEq => "'*='".to_string(),
        TokenKind::SlashEq => "'/='".to_string(),
        TokenKind::PercentEq => "'%='".to_string(),
        TokenKind::LParen => "'('".to_string(),
        TokenKind::RParen => "')'".to_string(),
        TokenKind::LBracket => "'['".to_string(),
        TokenKind::RBracket => "']'".to_string(),
        TokenKind::LBrace => "'{'".to_string(),
        TokenKind::RBrace => "'}'".to_string(),
        TokenKind::Comma => "','".to_string(),
        TokenKind::Colon => "':'".to_string(),
        TokenKind::Dot => "'.'".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
