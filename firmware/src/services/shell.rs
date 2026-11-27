use std::sync::{Arc, Mutex};

use log::info;
use blueberry_os_core::{
    Command, Health, Service, ServiceError, ServiceSnapshot, Shell,
};

/// Owns the command shell. The transport (USB console, BLE, WiFi) is added in
/// later phases; for now `run_line` can be called by any transport adapter.
pub struct ShellService {
    shell: Shell,
}

impl ShellService {
    pub fn new(snapshots: Arc<Mutex<Vec<ServiceSnapshot>>>) -> Self {
        let mut shell = Shell::new();

        shell.register(
            "help",
            "list available commands",
            Box::new(|_args| {
                Ok("help | version | services | echo <text> | reboot | safe".to_string())
            }),
        );

        shell.register(
            "version",
            "print the OS version",
            Box::new(|_args| Ok(env!("CARGO_PKG_VERSION").to_string())),
        );

        let snapshot_source = snapshots.clone();
        shell.register(
            "services",
            "list supervised services",
            Box::new(move |_args| {
                let guard = snapshot_source
                    .lock()
                    .map_err(|_| "service snapshot lock poisoned".to_string())?;
                if guard.is_empty() {
                    return Ok("(no services)".to_string());
                }
                let mut lines = Vec::with_capacity(guard.len());
                for snapshot in guard.iter() {
                    lines.push(format!(
                        "{:<12} {:<10} {}",
                        snapshot.name,
                        snapshot.state.as_str(),
                        snapshot.health.describe()
                    ));
                }
                Ok(lines.join("\n"))
            }),
        );

        shell.register(
            "echo",
            "echo the arguments",
            Box::new(|args| Ok(args.join(" "))),
        );

        shell.register(
            "reboot",
            "request a reboot (P1)",
            Box::new(|_args| Ok("reboot requested (not wired yet)".to_string())),
        );

        shell.register(
            "safe",
            "request safe mode (P1)",
            Box::new(|_args| Ok("safe mode requested (not wired yet)".to_string())),
        );

        Self { shell }
    }

    /// Execute one shell line. Returns `Ok(None)` for blank/comment lines.
    #[allow(dead_code)]
    pub fn run_line(&self, line: &str) -> Result<Option<String>, String> {
        self.shell
            .execute_line(line)
            .map_err(|error| error.to_string())
    }

    /// Execute an already parsed command.
    #[allow(dead_code)]
    pub fn execute(&self, command: &Command) -> Result<String, String> {
        self.shell.execute(command)
    }

    pub fn command_names(&self) -> Vec<String> {
        self.shell
            .names()
            .into_iter()
            .map(str::to_string)
            .collect()
    }
}

impl Service for ShellService {
    fn name(&self) -> &str {
        "shell"
    }

    fn start(&mut self) -> Result<(), ServiceError> {
        info!("shell commands: {:?}", self.command_names());
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ServiceError> {
        Ok(())
    }

    fn health(&self) -> Health {
        Health::Healthy
    }
}
