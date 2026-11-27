use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::ast::*;
use crate::env::Env;
use crate::error::Error;
use crate::lexer;
use crate::parser::Parser;
use crate::value::{Function, NativeFunction, Value};

enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
}

#[derive(Clone, Copy)]
enum Arith {
    Sub,
    Mul,
}

pub struct Vm {
    globals: Rc<RefCell<Env>>,
    ops: u64,
    max_ops: u64,
    call_depth: usize,
    max_call_depth: usize,
    max_string_len: usize,
    max_collection_len: usize,
    max_output_lines: usize,
    output: Vec<String>,
    start: Instant,
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}

impl Vm {
    pub fn new() -> Self {
        let mut vm = Vm {
            globals: Env::new(),
            ops: 0,
            max_ops: 1_000_000,
            call_depth: 0,
            max_call_depth: 64,
            max_string_len: 64 * 1024,
            max_collection_len: 4096,
            max_output_lines: 256,
            output: Vec::new(),
            start: Instant::now(),
        };
        vm.install_builtins();
        vm
    }

    pub fn set_max_operations(&mut self, max_ops: u64) {
        self.max_ops = max_ops;
    }

    pub fn set_max_call_depth(&mut self, max_depth: usize) {
        self.max_call_depth = max_depth;
    }

    pub fn set_max_string_len(&mut self, max_len: usize) {
        self.max_string_len = max_len;
    }

    pub fn set_max_collection_len(&mut self, max_len: usize) {
        self.max_collection_len = max_len;
    }

    pub fn set_max_output_lines(&mut self, max_lines: usize) {
        self.max_output_lines = max_lines;
    }

    pub fn output(&self) -> &[String] {
        &self.output
    }

    pub fn take_output(&mut self) -> Vec<String> {
        std::mem::take(&mut self.output)
    }

    pub fn globals(&self) -> Rc<RefCell<Env>> {
        self.globals.clone()
    }

    pub fn set_global(&mut self, name: impl Into<String>, value: Value) {
        Env::define(&self.globals, name, value);
    }

    pub fn register_native<F>(&mut self, name: &str, function: F)
    where
        F: Fn(&mut Vm, Vec<Value>) -> Result<Value, Error> + 'static,
    {
        let native = Value::Native(Rc::new(NativeFunction {
            name: name.to_string(),
            func: Rc::new(function),
        }));
        Env::define(&self.globals, name, native);
    }

    pub fn register_module_fn<F>(&mut self, module: &str, name: &str, function: F)
    where
        F: Fn(&mut Vm, Vec<Value>) -> Result<Value, Error> + 'static,
    {
        let native = Value::Native(Rc::new(NativeFunction {
            name: format!("{}.{}", module, name),
            func: Rc::new(function),
        }));
        let existing = Env::get_local(&self.globals, module);
        let map = match existing {
            Some(Value::Map(map)) => map,
            _ => {
                let map = Rc::new(RefCell::new(BTreeMap::new()));
                Env::define(&self.globals, module, Value::Map(map.clone()));
                map
            }
        };
        map.borrow_mut().insert(name.to_string(), native);
    }

    pub fn eval_source(&mut self, source: &str) -> Result<Value, Error> {
        let tokens = lexer::tokenize(source)?;
        let program = Parser::new(tokens).parse_program()?;
        let globals = self.globals.clone();
        match self.exec_block(&program, &globals)? {
            Flow::Normal => Ok(Value::Nil),
            Flow::Return(value) => Ok(value),
            Flow::Break => Err(Error::runtime("'break' outside loop", 0, 0)),
            Flow::Continue => Err(Error::runtime("'continue' outside loop", 0, 0)),
        }
    }

    pub fn eval_file(&mut self, path: impl AsRef<std::path::Path>) -> Result<Value, Error> {
        let source = std::fs::read_to_string(path)
            .map_err(|error| Error::runtime(format!("cannot read file: {}", error), 0, 0))?;
        self.eval_source(&source)
    }

    fn install_builtins(&mut self) {
        self.register_native("print", |vm, args| {
            let line = args
                .iter()
                .map(|value| value.display_string())
                .collect::<Vec<_>>()
                .join(" ");
            vm.push_output(line);
            Ok(Value::Nil)
        });

        self.register_native("str", |_, args| {
            Ok(Value::str(
                args.first()
                    .map(|value| value.display_string())
                    .unwrap_or_default(),
            ))
        });

        self.register_native("int", |_, args| {
            let value = args.first().cloned().unwrap_or(Value::Nil);
            let result = match value {
                Value::Int(value) => value,
                Value::Real(value) => value as i64,
                Value::Bool(value) => value as i64,
                Value::Str(value) => value
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| Error::runtime("int() cannot parse string", 0, 0))?,
                _ => return Err(Error::runtime("int() unsupported type", 0, 0)),
            };
            Ok(Value::Int(result))
        });

        self.register_native("real", |_, args| {
            let value = args.first().cloned().unwrap_or(Value::Nil);
            let result = match value {
                Value::Int(value) => value as f64,
                Value::Real(value) => value,
                Value::Bool(value) => {
                    if value {
                        1.0
                    } else {
                        0.0
                    }
                }
                Value::Str(value) => value
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| Error::runtime("real() cannot parse string", 0, 0))?,
                _ => return Err(Error::runtime("real() unsupported type", 0, 0)),
            };
            Ok(Value::Real(result))
        });

        self.register_native("bool", |_, args| {
            Ok(Value::Bool(
                args.first().map(|value| value.is_truthy()).unwrap_or(false),
            ))
        });

        self.register_native("type", |_, args| {
            Ok(Value::str(
                args.first().map(|value| value.type_name()).unwrap_or("nil"),
            ))
        });

        self.register_native("size", |_, args| {
            let value = args.first().cloned().unwrap_or(Value::Nil);
            let len = match value {
                Value::Str(value) => value.chars().count() as i64,
                Value::List(value) => value.borrow().len() as i64,
                Value::Map(value) => value.borrow().len() as i64,
                _ => return Err(Error::runtime("size() unsupported type", 0, 0)),
            };
            Ok(Value::Int(len))
        });

        self.register_native("range", |vm, args| {
            let count = args
                .first()
                .and_then(|value| value.as_int())
                .ok_or_else(|| Error::runtime("range() expects an integer", 0, 0))?;
            if count < 0 {
                return Err(Error::runtime(
                    "range() expects a non-negative integer",
                    0,
                    0,
                ));
            }
            vm.check_collection_len(count as usize, 0, 0)?;
            Ok(Value::list((0..count).map(Value::Int).collect()))
        });

        self.register_native("assert", |_, args| {
            let condition = args.first().map(|value| value.is_truthy()).unwrap_or(false);
            if condition {
                Ok(Value::Nil)
            } else {
                let message = args
                    .get(1)
                    .map(|value| value.display_string())
                    .unwrap_or_else(|| "assertion failed".to_string());
                Err(Error::runtime(message, 0, 0))
            }
        });

        self.register_module_fn("sys", "log", |vm, args| {
            let line = args
                .iter()
                .map(|value| value.display_string())
                .collect::<Vec<_>>()
                .join(" ");
            vm.push_output(line);
            Ok(Value::Nil)
        });

        self.register_module_fn("sys", "millis", |vm, _| {
            Ok(Value::Int(vm.start.elapsed().as_millis() as i64))
        });

        self.register_module_fn("sys", "version", |_, _| {
            Ok(Value::str(env!("CARGO_PKG_VERSION")))
        });

        self.register_module_fn("time", "now", |_, _| {
            let seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(0);
            Ok(Value::Int(seconds))
        });
    }

    fn push_output(&mut self, line: String) {
        if self.max_output_lines > 0 && self.output.len() >= self.max_output_lines {
            self.output.remove(0);
        }
        self.output.push(line);
    }

    fn tick(&mut self, line: usize, column: usize) -> Result<(), Error> {
        self.ops += 1;
        if self.ops > self.max_ops {
            return Err(Error::limit("operation limit exceeded", line, column));
        }
        Ok(())
    }

    fn check_string_len(&self, value: &str, line: usize, column: usize) -> Result<(), Error> {
        if value.len() > self.max_string_len {
            return Err(Error::limit("string length limit exceeded", line, column));
        }
        Ok(())
    }

    fn check_collection_len(&self, len: usize, line: usize, column: usize) -> Result<(), Error> {
        if len > self.max_collection_len {
            return Err(Error::limit(
                "collection length limit exceeded",
                line,
                column,
            ));
        }
        Ok(())
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Rc<RefCell<Env>>) -> Result<Flow, Error> {
        for stmt in stmts {
            match self.exec_stmt(stmt, env)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_stmt(&mut self, stmt: &Stmt, env: &Rc<RefCell<Env>>) -> Result<Flow, Error> {
        self.tick(stmt.line, stmt.column)?;
        match &stmt.kind {
            StmtKind::Var { name, value } => {
                let value = self.eval_expr(value, env)?;
                Env::define(env, name.clone(), value);
                Ok(Flow::Normal)
            }
            StmtKind::Assign { target, value } => {
                let value = self.eval_expr(value, env)?;
                self.assign_target(target, value, env)?;
                Ok(Flow::Normal)
            }
            StmtKind::Expr(expr) => {
                self.eval_expr(expr, env)?;
                Ok(Flow::Normal)
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (condition, body) in branches {
                    let value = self.eval_expr(condition, env)?;
                    if value.is_truthy() {
                        let scope = Env::child(env);
                        return self.exec_block(body, &scope);
                    }
                }
                if let Some(body) = else_body {
                    let scope = Env::child(env);
                    return self.exec_block(body, &scope);
                }
                Ok(Flow::Normal)
            }
            StmtKind::While { cond, body } => {
                loop {
                    self.tick(stmt.line, stmt.column)?;
                    let value = self.eval_expr(cond, env)?;
                    if !value.is_truthy() {
                        break;
                    }
                    let scope = Env::child(env);
                    match self.exec_block(body, &scope)? {
                        Flow::Normal => {}
                        Flow::Break => break,
                        Flow::Continue => continue,
                        other => return Ok(other),
                    }
                }
                Ok(Flow::Normal)
            }
            StmtKind::For { name, iter, body } => {
                let value = self.eval_expr(iter, env)?;
                let items: Vec<Value> = match value {
                    Value::List(items) => items.borrow().clone(),
                    Value::Map(map) => map
                        .borrow()
                        .keys()
                        .cloned()
                        .map(|key| Value::str(key))
                        .collect(),
                    Value::Str(text) => text.chars().map(|ch| Value::str(ch.to_string())).collect(),
                    other => {
                        return Err(Error::runtime(
                            format!("cannot iterate over {}", other.type_name()),
                            stmt.line,
                            stmt.column,
                        ))
                    }
                };
                for item in items {
                    self.tick(stmt.line, stmt.column)?;
                    let scope = Env::child(env);
                    Env::define(&scope, name.clone(), item);
                    match self.exec_block(body, &scope)? {
                        Flow::Normal => {}
                        Flow::Break => break,
                        Flow::Continue => continue,
                        other => return Ok(other),
                    }
                }
                Ok(Flow::Normal)
            }
            StmtKind::Break => Ok(Flow::Break),
            StmtKind::Continue => Ok(Flow::Continue),
            StmtKind::Return(value) => {
                let value = match value {
                    Some(expr) => self.eval_expr(expr, env)?,
                    None => Value::Nil,
                };
                Ok(Flow::Return(value))
            }
            StmtKind::Def { name, params, body } => {
                let function = Function {
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                    env: env.clone(),
                };
                Env::define(env, name.clone(), Value::Function(Rc::new(function)));
                Ok(Flow::Normal)
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr, env: &Rc<RefCell<Env>>) -> Result<Value, Error> {
        self.tick(expr.line, expr.column)?;
        match &expr.kind {
            ExprKind::Nil => Ok(Value::Nil),
            ExprKind::Bool(value) => Ok(Value::Bool(*value)),
            ExprKind::Int(value) => Ok(Value::Int(*value)),
            ExprKind::Real(value) => Ok(Value::Real(*value)),
            ExprKind::Str(value) => {
                self.check_string_len(value, expr.line, expr.column)?;
                Ok(Value::str(value.clone()))
            }
            ExprKind::Var(name) => Env::get(env, name).ok_or_else(|| {
                Error::runtime(
                    format!("undefined variable '{}'", name),
                    expr.line,
                    expr.column,
                )
            }),
            ExprKind::List(items) => {
                self.check_collection_len(items.len(), expr.line, expr.column)?;
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval_expr(item, env)?);
                }
                Ok(Value::list(values))
            }
            ExprKind::Map(entries) => {
                self.check_collection_len(entries.len(), expr.line, expr.column)?;
                let mut map = BTreeMap::new();
                for (key, value) in entries {
                    map.insert(key.clone(), self.eval_expr(value, env)?);
                }
                Ok(Value::map(map))
            }
            ExprKind::Unary(op, inner) => {
                let value = self.eval_expr(inner, env)?;
                match op {
                    UnaryOp::Neg => match value {
                        Value::Int(value) => value.checked_neg().map(Value::Int).ok_or_else(|| {
                            Error::runtime("integer overflow", expr.line, expr.column)
                        }),
                        Value::Real(value) => Ok(Value::Real(-value)),
                        other => Err(Error::runtime(
                            format!("cannot negate {}", other.type_name()),
                            expr.line,
                            expr.column,
                        )),
                    },
                    UnaryOp::Not => Ok(Value::Bool(!value.is_truthy())),
                }
            }
            ExprKind::Binary(op, left, right) => self.eval_binary(*op, left, right, expr, env),
            ExprKind::Call(callee, args) => {
                let callee = self.eval_expr(callee, env)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval_expr(arg, env)?);
                }
                self.call_value(callee, values, expr.line, expr.column)
            }
            ExprKind::Index(base, index) => {
                let base = self.eval_expr(base, env)?;
                let index = self.eval_expr(index, env)?;
                self.index_get(base, index, expr.line, expr.column)
            }
            ExprKind::Member(base, name) => {
                let base = self.eval_expr(base, env)?;
                self.member_get(base, name, expr.line, expr.column)
            }
        }
    }

    fn eval_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        expr: &Expr,
        env: &Rc<RefCell<Env>>,
    ) -> Result<Value, Error> {
        if matches!(op, BinaryOp::And) {
            let left = self.eval_expr(left, env)?;
            if !left.is_truthy() {
                return Ok(left);
            }
            return self.eval_expr(right, env);
        }
        if matches!(op, BinaryOp::Or) {
            let left = self.eval_expr(left, env)?;
            if left.is_truthy() {
                return Ok(left);
            }
            return self.eval_expr(right, env);
        }

        let left = self.eval_expr(left, env)?;
        let right = self.eval_expr(right, env)?;
        match op {
            BinaryOp::Add => self.add(left, right, expr),
            BinaryOp::Sub => self.arith(left, right, expr, Arith::Sub),
            BinaryOp::Mul => self.arith(left, right, expr, Arith::Mul),
            BinaryOp::Div => self.divide(left, right, expr),
            BinaryOp::Rem => self.remainder(left, right, expr),
            BinaryOp::Eq => Ok(Value::Bool(left.eq_value(&right))),
            BinaryOp::Ne => Ok(Value::Bool(!left.eq_value(&right))),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                self.compare(left, right, op, expr)
            }
            BinaryOp::And | BinaryOp::Or => unreachable!(),
        }
    }

    fn add(&mut self, left: Value, right: Value, expr: &Expr) -> Result<Value, Error> {
        match (left, right) {
            (Value::Int(a), Value::Int(b)) => a
                .checked_add(b)
                .map(Value::Int)
                .ok_or_else(|| Error::runtime("integer overflow", expr.line, expr.column)),
            (Value::Int(a), Value::Real(b)) => Ok(Value::Real(a as f64 + b)),
            (Value::Real(a), Value::Int(b)) => Ok(Value::Real(a + b as f64)),
            (Value::Real(a), Value::Real(b)) => Ok(Value::Real(a + b)),
            (Value::Str(a), Value::Str(b)) => {
                let value = format!("{}{}", a, b);
                self.check_string_len(&value, expr.line, expr.column)?;
                Ok(Value::str(value))
            }
            (Value::List(a), Value::List(b)) => {
                let mut items = a.borrow().clone();
                items.extend(b.borrow().iter().cloned());
                self.check_collection_len(items.len(), expr.line, expr.column)?;
                Ok(Value::list(items))
            }
            (a, b) => Err(Error::runtime(
                format!("cannot add {} and {}", a.type_name(), b.type_name()),
                expr.line,
                expr.column,
            )),
        }
    }

    fn arith(&self, left: Value, right: Value, expr: &Expr, op: Arith) -> Result<Value, Error> {
        match (left, right) {
            (Value::Int(a), Value::Int(b)) => {
                let result = match op {
                    Arith::Sub => a.checked_sub(b),
                    Arith::Mul => a.checked_mul(b),
                };
                result
                    .map(Value::Int)
                    .ok_or_else(|| Error::runtime("integer overflow", expr.line, expr.column))
            }
            (Value::Int(a), Value::Real(b)) => Ok(Value::Real(match op {
                Arith::Sub => a as f64 - b,
                Arith::Mul => a as f64 * b,
            })),
            (Value::Real(a), Value::Int(b)) => Ok(Value::Real(match op {
                Arith::Sub => a - b as f64,
                Arith::Mul => a * b as f64,
            })),
            (Value::Real(a), Value::Real(b)) => Ok(Value::Real(match op {
                Arith::Sub => a - b,
                Arith::Mul => a * b,
            })),
            (a, b) => Err(Error::runtime(
                format!(
                    "numeric operator not defined for {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
                expr.line,
                expr.column,
            )),
        }
    }

    fn divide(&self, left: Value, right: Value, expr: &Expr) -> Result<Value, Error> {
        match (left, right) {
            (Value::Int(_), Value::Int(0)) => {
                Err(Error::runtime("division by zero", expr.line, expr.column))
            }
            (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a / b)),
            (Value::Int(a), Value::Real(b)) => {
                if b == 0.0 {
                    Err(Error::runtime("division by zero", expr.line, expr.column))
                } else {
                    Ok(Value::Real(a as f64 / b))
                }
            }
            (Value::Real(a), Value::Int(b)) => {
                if b == 0 {
                    Err(Error::runtime("division by zero", expr.line, expr.column))
                } else {
                    Ok(Value::Real(a / b as f64))
                }
            }
            (Value::Real(a), Value::Real(b)) => {
                if b == 0.0 {
                    Err(Error::runtime("division by zero", expr.line, expr.column))
                } else {
                    Ok(Value::Real(a / b))
                }
            }
            (a, b) => Err(Error::runtime(
                format!(
                    "division not defined for {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
                expr.line,
                expr.column,
            )),
        }
    }

    fn remainder(&self, left: Value, right: Value, expr: &Expr) -> Result<Value, Error> {
        match (left, right) {
            (Value::Int(_), Value::Int(0)) => {
                Err(Error::runtime("division by zero", expr.line, expr.column))
            }
            (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a % b)),
            (a, b) => Err(Error::runtime(
                format!(
                    "remainder not defined for {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
                expr.line,
                expr.column,
            )),
        }
    }

    fn compare(
        &self,
        left: Value,
        right: Value,
        op: BinaryOp,
        expr: &Expr,
    ) -> Result<Value, Error> {
        let ordering = match (&left, &right) {
            (Value::Int(a), Value::Int(b)) => a.partial_cmp(b),
            (Value::Int(a), Value::Real(b)) => (*a as f64).partial_cmp(b),
            (Value::Real(a), Value::Int(b)) => a.partial_cmp(&(*b as f64)),
            (Value::Real(a), Value::Real(b)) => a.partial_cmp(b),
            (Value::Str(a), Value::Str(b)) => Some(a.as_str().cmp(b.as_str())),
            _ => {
                return Err(Error::runtime(
                    format!(
                        "cannot compare {} and {}",
                        left.type_name(),
                        right.type_name()
                    ),
                    expr.line,
                    expr.column,
                ))
            }
        };
        let ordering = ordering.ok_or_else(|| {
            Error::runtime("comparison is not ordered (NaN?)", expr.line, expr.column)
        })?;
        let result = match op {
            BinaryOp::Lt => ordering.is_lt(),
            BinaryOp::Le => ordering.is_le(),
            BinaryOp::Gt => ordering.is_gt(),
            BinaryOp::Ge => ordering.is_ge(),
            _ => unreachable!(),
        };
        Ok(Value::Bool(result))
    }

    fn call_value(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        line: usize,
        column: usize,
    ) -> Result<Value, Error> {
        match callee {
            Value::Function(function) => {
                if args.len() != function.params.len() {
                    return Err(Error::runtime(
                        format!(
                            "function '{}' expects {} arguments, got {}",
                            function.name,
                            function.params.len(),
                            args.len()
                        ),
                        line,
                        column,
                    ));
                }
                self.call_depth += 1;
                if self.call_depth > self.max_call_depth {
                    self.call_depth -= 1;
                    return Err(Error::limit("call depth limit exceeded", line, column));
                }
                let scope = Env::child(&function.env);
                for (param, arg) in function.params.iter().zip(args) {
                    Env::define(&scope, param.clone(), arg);
                }
                let result = self.exec_block(&function.body, &scope);
                self.call_depth -= 1;
                match result? {
                    Flow::Normal => Ok(Value::Nil),
                    Flow::Return(value) => Ok(value),
                    Flow::Break => Err(Error::runtime("'break' outside loop", line, column)),
                    Flow::Continue => Err(Error::runtime("'continue' outside loop", line, column)),
                }
            }
            Value::Native(function) => {
                let func = function.func.clone();
                func(self, args)
            }
            other => Err(Error::runtime(
                format!("{} is not callable", other.type_name()),
                line,
                column,
            )),
        }
    }

    fn index_get(
        &self,
        base: Value,
        index: Value,
        line: usize,
        column: usize,
    ) -> Result<Value, Error> {
        match base {
            Value::List(items) => {
                let index = index
                    .as_int()
                    .ok_or_else(|| Error::runtime("list index must be an integer", line, column))?;
                let items = items.borrow();
                let position = normalize_index(items.len(), index, line, column)?;
                Ok(items[position].clone())
            }
            Value::Map(map) => {
                let key = index
                    .as_str()
                    .ok_or_else(|| Error::runtime("map key must be a string", line, column))?;
                map.borrow()
                    .get(key)
                    .cloned()
                    .ok_or_else(|| Error::runtime(format!("key '{}' not found", key), line, column))
            }
            Value::Str(text) => {
                let index = index.as_int().ok_or_else(|| {
                    Error::runtime("string index must be an integer", line, column)
                })?;
                let chars: Vec<char> = text.chars().collect();
                let position = normalize_index(chars.len(), index, line, column)?;
                Ok(Value::str(chars[position].to_string()))
            }
            other => Err(Error::runtime(
                format!("cannot index {}", other.type_name()),
                line,
                column,
            )),
        }
    }

    fn member_get(
        &self,
        base: Value,
        name: &str,
        line: usize,
        column: usize,
    ) -> Result<Value, Error> {
        match base {
            Value::Map(map) => {
                map.borrow().get(name).cloned().ok_or_else(|| {
                    Error::runtime(format!("key '{}' not found", name), line, column)
                })
            }
            other => Err(Error::runtime(
                format!("cannot access member '{}' on {}", name, other.type_name()),
                line,
                column,
            )),
        }
    }

    fn assign_target(
        &mut self,
        target: &AssignTarget,
        value: Value,
        env: &Rc<RefCell<Env>>,
    ) -> Result<(), Error> {
        match target {
            AssignTarget::Var(name) => {
                if Env::assign(env, name, value) {
                    Ok(())
                } else {
                    Err(Error::runtime(
                        format!("undefined variable '{}'", name),
                        0,
                        0,
                    ))
                }
            }
            AssignTarget::Index(base, index) => {
                let base = self.eval_expr(base, env)?;
                let index = self.eval_expr(index, env)?;
                match base {
                    Value::List(items) => {
                        let index = index
                            .as_int()
                            .ok_or_else(|| Error::runtime("list index must be an integer", 0, 0))?;
                        let mut items = items.borrow_mut();
                        let position = normalize_index(items.len(), index, 0, 0)?;
                        items[position] = value;
                        Ok(())
                    }
                    Value::Map(map) => {
                        let key = index
                            .as_str()
                            .ok_or_else(|| Error::runtime("map key must be a string", 0, 0))?;
                        map.borrow_mut().insert(key.to_string(), value);
                        Ok(())
                    }
                    other => Err(Error::runtime(
                        format!("cannot index-assign {}", other.type_name()),
                        0,
                        0,
                    )),
                }
            }
            AssignTarget::Member(base, name) => {
                let base = self.eval_expr(base, env)?;
                match base {
                    Value::Map(map) => {
                        map.borrow_mut().insert(name.clone(), value);
                        Ok(())
                    }
                    other => Err(Error::runtime(
                        format!("cannot set member '{}' on {}", name, other.type_name()),
                        0,
                        0,
                    )),
                }
            }
        }
    }
}

fn normalize_index(len: usize, index: i64, line: usize, column: usize) -> Result<usize, Error> {
    let position = if index < 0 { len as i64 + index } else { index };
    if position < 0 || position >= len as i64 {
        return Err(Error::runtime(
            format!("index {} out of range (len {})", index, len),
            line,
            column,
        ));
    }
    Ok(position as usize)
}
