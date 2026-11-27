use std::collections::BTreeMap;

/// A source of package directories (SD card, LittleFS, an HTTP repo, or an
/// in-memory map in tests).
pub trait PackageSource {
    /// Lists package directory names under `/apps`.
    fn list_packages(&self) -> Result<Vec<String>, String>;

    /// Reads `manifest.json` for a package directory.
    fn read_manifest(&self, package: &str) -> Result<String, String>;

    /// Reads a file relative to the package directory.
    fn read_entry(&self, package: &str, entry: &str) -> Result<String, String>;
}

/// An in-memory package source used by tests and by the package installer.
#[derive(Debug, Default)]
pub struct InMemorySource {
    manifests: BTreeMap<String, String>,
    entries: BTreeMap<String, (String, String)>,
}

impl InMemorySource {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a package with its manifest and entry script.
    pub fn add(
        &mut self,
        package: impl Into<String>,
        manifest: impl Into<String>,
        entry_source: impl Into<String>,
    ) {
        let package = package.into();
        let manifest = manifest.into();
        let entry_name = blueberry_manifest::parse_json(&manifest)
            .ok()
            .and_then(|value| {
                value
                    .get("entry")
                    .and_then(|entry| entry.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "main.be".to_string());
        self.entries
            .insert(package.clone(), (entry_name, entry_source.into()));
        self.manifests.insert(package, manifest);
    }

    pub fn remove(&mut self, package: &str) {
        self.manifests.remove(package);
        self.entries.remove(package);
    }

    /// Adds a manifest without an entry file (used to test broken packages).
    pub fn add_manifest_only(&mut self, package: impl Into<String>, manifest: impl Into<String>) {
        self.manifests.insert(package.into(), manifest.into());
    }

    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }
}

impl PackageSource for InMemorySource {
    fn list_packages(&self) -> Result<Vec<String>, String> {
        Ok(self.manifests.keys().cloned().collect())
    }

    fn read_manifest(&self, package: &str) -> Result<String, String> {
        self.manifests
            .get(package)
            .cloned()
            .ok_or_else(|| format!("package not found: {package}"))
    }

    fn read_entry(&self, package: &str, entry: &str) -> Result<String, String> {
        let (entry_name, source) = self
            .entries
            .get(package)
            .ok_or_else(|| format!("entry not found: {package}/{entry}"))?;
        if entry_name != entry {
            return Err(format!("entry not found: {package}/{entry}"));
        }
        Ok(source.clone())
    }
}
