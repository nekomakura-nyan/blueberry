use std::collections::BTreeMap;

/// A UI instruction emitted by a Berry package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCommand {
    Title(String),
    Label(String),
    Button { label: String, callback: String },
    List(Vec<String>),
    Toast { message: String, ttl_seconds: u32 },
    Progress(u32),
    Clear,
}

/// Receives UI instructions for the platform renderer.
pub trait UiBridge {
    fn apply(&mut self, command: UiCommand);
}

/// A UI bridge that records instructions for tests.
#[derive(Debug, Default)]
pub struct RecordingUi {
    pub commands: Vec<UiCommand>,
}

impl UiBridge for RecordingUi {
    fn apply(&mut self, command: UiCommand) {
        self.commands.push(command);
    }
}

/// Storage operations exposed to packages.
pub trait FsBridge {
    fn read(&mut self, path: &str) -> Result<String, String>;
    fn write(&mut self, path: &str, data: &str) -> Result<(), String>;
    fn exists(&mut self, path: &str) -> Result<bool, String>;
    fn list(&mut self, path: &str) -> Result<Vec<String>, String>;
}

/// An in-memory filesystem for tests.
#[derive(Debug, Default)]
pub struct RecordingFs {
    pub files: BTreeMap<String, String>,
}

impl RecordingFs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<String>, data: impl Into<String>) {
        self.files.insert(path.into(), data.into());
    }
}

impl FsBridge for RecordingFs {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("file not found: {path}"))
    }

    fn write(&mut self, path: &str, data: &str) -> Result<(), String> {
        self.files.insert(path.to_string(), data.to_string());
        Ok(())
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        Ok(self.files.contains_key(path))
    }

    fn list(&mut self, path: &str) -> Result<Vec<String>, String> {
        let prefix = if path.ends_with('/') {
            path.to_string()
        } else {
            format!("{path}/")
        };
        Ok(self
            .files
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect())
    }
}
