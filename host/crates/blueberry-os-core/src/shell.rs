//! Line parsing and command dispatch for the debug shell.
//!
//! The grammar is deliberately small: whitespace-separated words, double
//! quotes (with `\` escapes), single quotes (literal), and `#` comments at the
//! start of a line. There are no pipes, redirections or variables; every
//! token is passed to the handler verbatim.
//!
//! # Example
//!
//! ```
//! use blueberry_os_core::shell::{parse_line, Shell};
//!
//! let mut shell = Shell::new();
//! shell.register("echo", "print the arguments", Box::new(|args| Ok(args.join(" "))));
//!
//! let cmd = parse_line(r#"echo "hello world""#).unwrap().unwrap();
//! assert_eq!(shell.execute(&cmd).unwrap(), "hello world");
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The command word (first token).
    pub name: String,
    /// Remaining tokens, unquoted and unescaped.
    pub args: Vec<String>,
}

impl Command {
    /// Builds a command from a name and already-split arguments.
    pub fn new(name: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            name: name.into(),
            args,
        }
    }
}

/// Failure modes of [`parse_line`] and [`Shell::execute_line`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellError {
    /// A quoted section was opened but never closed.
    UnterminatedQuote {
        /// The quote character that was left open (`'"'` or `'\''`).
        quote: char,
    },
    /// A command was parsed but its handler rejected it.
    Command {
        /// Name of the command that failed.
        name: String,
        /// Message returned by the handler.
        message: String,
    },
}

impl ShellError {
    fn quote_name(quote: char) -> &'static str {
        match quote {
            '"' => "double",
            '\'' => "single",
            _ => "quoted",
        }
    }
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::UnterminatedQuote { quote } => {
                write!(f, "unterminated {} quote", Self::quote_name(*quote))
            }
            ShellError::Command { name, message } => write!(f, "{name}: {message}"),
        }
    }
}

impl Error for ShellError {}

/// Parses one shell line.
///
/// Returns `Ok(None)` for blank lines and for lines whose first non-whitespace
/// character is `#`. Returns `Err` for unbalanced quotes. Backslash escapes
/// the following character only inside double quotes; elsewhere it is a
/// literal character.
pub fn parse_line(line: &str) -> Result<Option<Command>, ShellError> {
    let mut chars = line.chars().peekable();

    // Blank line or comment: nothing to do.
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
    match chars.peek() {
        None => return Ok(None),
        Some('#') => return Ok(None),
        Some(_) => {}
    }

    let mut tokens: Vec<String> = Vec::new();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }

        let mut token = String::new();
        loop {
            match chars.next() {
                None => break,
                Some(c) if c.is_whitespace() => break,
                Some('"') => loop {
                    match chars.next() {
                        None => {
                            return Err(ShellError::UnterminatedQuote { quote: '"' });
                        }
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(escaped) => token.push(escaped),
                            None => {
                                return Err(ShellError::UnterminatedQuote { quote: '"' });
                            }
                        },
                        Some(c) => token.push(c),
                    }
                },
                Some('\'') => loop {
                    match chars.next() {
                        None => {
                            return Err(ShellError::UnterminatedQuote { quote: '\'' });
                        }
                        Some('\'') => break,
                        Some(c) => token.push(c),
                    }
                },
                Some(c) => token.push(c),
            }
        }
        tokens.push(token);
    }

    // A line consisting only of whitespace was handled above, so a token
    // always exists here.
    let name = tokens.remove(0);
    Ok(Some(Command { name, args: tokens }))
}

/// Handler invoked by [`Shell::execute`].
///
/// `Ok` becomes the command output shown to the user; `Err` is a message
/// describing why the command failed. Handlers must be `Send + Sync` so the
/// shell can live in a task.
pub type CommandHandler = Box<dyn Fn(&[String]) -> Result<String, String> + Send + Sync>;

struct RegisteredCommand {
    description: String,
    handler: CommandHandler,
}

/// A registry of named commands.
///
/// Commands are kept in a [`BTreeMap`] so [`Shell::help`] is deterministic.
/// The shell never blocks and never panics on bad input; handler errors are
/// returned as strings.
#[derive(Default)]
pub struct Shell {
    commands: BTreeMap<String, RegisteredCommand>,
}

impl Shell {
    /// Creates an empty shell.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers (or replaces) a command.
    ///
    /// Returns `&mut Self` so registrations can be chained.
    pub fn register(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        handler: CommandHandler,
    ) -> &mut Self {
        self.commands.insert(
            name.into(),
            RegisteredCommand {
                description: description.into(),
                handler,
            },
        );
        self
    }

    /// Number of registered commands.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// `true` when no command is registered.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// `true` when `name` is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.commands.contains_key(name)
    }

    /// Registered command names, sorted.
    pub fn names(&self) -> Vec<&str> {
        self.commands.keys().map(String::as_str).collect()
    }

    /// Runs a parsed command, returning its output.
    pub fn execute(&self, command: &Command) -> Result<String, String> {
        let Some(registered) = self.commands.get(&command.name) else {
            return Err(format!("unknown command: {}", command.name));
        };
        (registered.handler)(&command.args)
    }

    /// Parses and runs one line.
    ///
    /// Blank lines and comments produce `Ok(None)`.
    pub fn execute_line(&self, line: &str) -> Result<Option<String>, ShellError> {
        match parse_line(line)? {
            None => Ok(None),
            Some(command) => {
                self.execute(&command)
                    .map(Some)
                    .map_err(|message| ShellError::Command {
                        name: command.name,
                        message,
                    })
            }
        }
    }

    /// Renders the command list, one aligned `name  description` per line.
    pub fn help(&self) -> String {
        if self.commands.is_empty() {
            return String::from("commands: (none registered)");
        }
        let width = self
            .commands
            .keys()
            .map(|name| name.chars().count())
            .max()
            .unwrap_or(0);
        let mut out = String::from("commands:\n");
        for (name, command) in &self.commands {
            out.push_str("  ");
            out.push_str(name);
            for _ in name.chars().count()..width {
                out.push(' ');
            }
            out.push_str("  ");
            out.push_str(&command.description);
            out.push('\n');
        }
        out.pop(); // Drop the final newline.
        out
    }
}

impl fmt::Debug for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shell")
            .field("commands", &self.names())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn parsed(line: &str) -> Command {
        parse_line(line)
            .expect("line should parse")
            .expect("line should contain a command")
    }

    #[test]
    fn parses_words_and_trims_whitespace() {
        let cmd = parsed("  echo   hello \t world  ");
        assert_eq!(cmd.name, "echo");
        assert_eq!(cmd.args, vec!["hello", "world"]);
    }

    #[test]
    fn double_quotes_keep_spaces() {
        let cmd = parsed(r#"say "hello world" tail"#);
        assert_eq!(cmd.name, "say");
        assert_eq!(cmd.args, vec!["hello world", "tail"]);
    }

    #[test]
    fn single_quotes_are_literal() {
        let cmd = parsed(r#"echo 'a "b" \ c'"#);
        assert_eq!(cmd.args, vec![r#"a "b" \ c"#]);
    }

    #[test]
    fn double_quotes_honour_backslash_escapes() {
        let cmd = parsed(r#"echo "a \"b\" \\ c""#);
        assert_eq!(cmd.args, vec![r#"a "b" \ c"#]);

        // Escapes are literal, not C-style: `\n` becomes `n`.
        let cmd = parsed(r#"echo "a\nb""#);
        assert_eq!(cmd.args, vec!["anb"]);
    }

    #[test]
    fn backslash_is_literal_outside_quotes() {
        let cmd = parsed(r"echo a\b \");
        assert_eq!(cmd.args, vec![r"a\b", r"\"]);
    }

    #[test]
    fn adjacent_segments_join_into_one_token() {
        let cmd = parsed(r#"echo pre"mid dle"post x'y z'z"#);
        assert_eq!(cmd.args, vec!["premid dlepost", "xy zz"]);
    }

    #[test]
    fn empty_quoted_arguments_are_preserved() {
        let cmd = parsed(r#"echo "" '' plain"#);
        assert_eq!(cmd.args, vec!["", "", "plain"]);
    }

    #[test]
    fn keeps_unicode_intact() {
        let cmd = parsed("echo こんにちは \"世界 です\"");
        assert_eq!(cmd.args, vec!["こんにちは", "世界 です"]);
    }

    #[test]
    fn blank_and_comment_lines_are_none() {
        assert_eq!(parse_line(""), Ok(None));
        assert_eq!(parse_line("   \t "), Ok(None));
        assert_eq!(parse_line("   # boot log"), Ok(None));
        assert_eq!(parse_line("#"), Ok(None));
    }

    #[test]
    fn hash_inside_a_token_is_literal() {
        let cmd = parsed("echo a#b # trailing words are arguments");
        assert_eq!(
            cmd.args,
            vec!["a#b", "#", "trailing", "words", "are", "arguments"]
        );
    }

    #[test]
    fn unterminated_quotes_are_errors() {
        assert_eq!(
            parse_line(r#"echo "oops"#),
            Err(ShellError::UnterminatedQuote { quote: '"' })
        );
        assert_eq!(
            parse_line("echo 'oops"),
            Err(ShellError::UnterminatedQuote { quote: '\'' })
        );
        // A trailing backslash escapes the closing quote.
        assert_eq!(
            parse_line(r#"echo "oops\""#),
            Err(ShellError::UnterminatedQuote { quote: '"' })
        );
        assert_eq!(
            ShellError::UnterminatedQuote { quote: '"' }.to_string(),
            "unterminated double quote"
        );
        assert_eq!(
            ShellError::UnterminatedQuote { quote: '\'' }.to_string(),
            "unterminated single quote"
        );
    }

    #[test]
    fn command_constructor_is_public() {
        let cmd = Command::new("ping", vec!["1".to_string()]);
        assert_eq!(cmd.name, "ping");
        assert_eq!(cmd.args, vec!["1"]);
    }

    #[test]
    fn executes_registered_handlers() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&calls);

        let mut shell = Shell::new();
        shell.register(
            "add",
            "add two numbers",
            Box::new(move |args| {
                seen.lock().expect("calls poisoned").push(args.join(","));
                let sum: i32 = args
                    .iter()
                    .map(|arg| arg.parse::<i32>())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| String::from("expected integers"))?
                    .into_iter()
                    .sum();
                Ok(sum.to_string())
            }),
        );

        let out = shell.execute(&Command::new("add", vec!["2".into(), "3".into()]));
        assert_eq!(out, Ok("5".to_string()));
        assert_eq!(
            calls.lock().unwrap().first().map(String::as_str),
            Some("2,3")
        );
        assert_eq!(shell.len(), 1);
        assert!(shell.contains("add"));
        assert!(!shell.contains("sub"));
    }

    #[test]
    fn unknown_command_is_an_error() {
        let shell = Shell::new();
        let err = shell
            .execute(&Command::new("nope", Vec::new()))
            .expect_err("unknown command");
        assert_eq!(err, "unknown command: nope");
        assert!(shell.is_empty());
    }

    #[test]
    fn handler_errors_are_passed_through() {
        let mut shell = Shell::new();
        shell.register(
            "boom",
            "always fails",
            Box::new(|_| Err("kaboom".to_string())),
        );
        assert_eq!(
            shell.execute(&Command::new("boom", Vec::new())),
            Err("kaboom".to_string())
        );
    }

    #[test]
    fn registering_the_same_name_replaces_the_handler() {
        let mut shell = Shell::new();
        shell
            .register("mode", "old", Box::new(|_| Ok("old".to_string())))
            .register("mode", "new", Box::new(|_| Ok("new".to_string())));
        assert_eq!(shell.len(), 1);
        assert_eq!(
            shell.execute(&Command::new("mode", Vec::new())),
            Ok("new".to_string())
        );
    }

    #[test]
    fn help_lists_commands_in_sorted_order() {
        let mut shell = Shell::new();
        shell
            .register("zap", "clear the log", Box::new(|_| Ok(String::new())))
            .register(
                "echo",
                "print the arguments",
                Box::new(|args| Ok(args.join(" "))),
            )
            .register("halt", "stop the system", Box::new(|_| Ok(String::new())));

        let help = shell.help();
        assert!(help.starts_with("commands:\n"));
        assert!(help.contains("echo  print the arguments"));
        assert!(help.contains("halt  stop the system"));
        assert!(!help.ends_with('\n'));

        let echo_at = help.find("echo").expect("echo listed");
        let halt_at = help.find("halt").expect("halt listed");
        let zap_at = help.find("zap").expect("zap listed");
        assert!(echo_at < halt_at && halt_at < zap_at, "help: {help}");
    }

    #[test]
    fn help_of_empty_shell_is_explicit() {
        assert_eq!(Shell::new().help(), "commands: (none registered)");
    }

    #[test]
    fn execute_line_handles_input_and_errors() {
        let mut shell = Shell::new();
        shell.register("echo", "print", Box::new(|args| Ok(args.join(" "))));

        assert_eq!(shell.execute_line("   "), Ok(None));
        assert_eq!(shell.execute_line("# just a comment"), Ok(None));
        assert_eq!(
            shell.execute_line(r#"echo "hi there""#),
            Ok(Some("hi there".to_string()))
        );
        assert_eq!(
            shell.execute_line(r#"echo "unterminated"#),
            Err(ShellError::UnterminatedQuote { quote: '"' })
        );
        assert_eq!(
            shell.execute_line("missing arg"),
            Err(ShellError::Command {
                name: "missing".to_string(),
                message: "unknown command: missing".to_string(),
            })
        );
        assert_eq!(
            shell.execute_line("missing arg").unwrap_err().to_string(),
            "missing: unknown command: missing"
        );
    }

    #[test]
    fn shell_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Shell>();
        assert_send_sync::<Command>();
        assert_send_sync::<ShellError>();
    }
}
