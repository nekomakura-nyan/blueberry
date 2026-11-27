use std::fmt;

/// A source-located error produced by the lexer, parser, or evaluator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl Error {
    pub fn new(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
        }
    }

    pub fn lex(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self::new(format!("lex error: {}", message.into()), line, column)
    }

    pub fn parse(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self::new(format!("parse error: {}", message.into()), line, column)
    }

    pub fn runtime(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self::new(format!("runtime error: {}", message.into()), line, column)
    }

    pub fn limit(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self::new(format!("limit exceeded: {}", message.into()), line, column)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (line {}, column {})",
            self.message, self.line, self.column
        )
    }
}

impl std::error::Error for Error {}
