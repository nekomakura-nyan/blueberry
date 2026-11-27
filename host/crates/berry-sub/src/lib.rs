//! A clean-room Rust implementation of a Berry-compatible scripting subset.
//!
//! The v0.1 language supports `var`, assignment, `if`/`elif`/`else`,
//! `while`, `for x : iterable`, `break`, `continue`, `return`, top-level
//! and nested `def` functions, lists, maps, strings, integers, reals,
//! booleans, and native functions/modules.
//!
//! Deliberately out of scope for v0.1: classes, exceptions, anonymous
//! functions, and user module imports.

pub mod ast;
pub mod env;
pub mod error;
pub mod eval;
pub mod lexer;
pub mod parser;
pub mod value;

pub use error::Error;
pub use eval::Vm;
pub use value::Value;
