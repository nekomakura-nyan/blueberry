use std::collections::BTreeSet;

use blueberry_manifest::{Manifest, Permission};
use blueberry_runtime::{FsBridge, Permissions, Runtime, UiBridge};

use crate::source::PackageSource;

/// A package discovered under `/apps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPackage {
    /// Absolute package root, e.g. `/apps/hello`.
    pub root: String,
    pub manifest: Manifest,
}

/// A package that failed validation. Other packages are still usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageError {
    pub package: String,
    pub message: String,
}

/// The result of scanning a package source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub packages: Vec<InstalledPackage>,
    pub errors: Vec<PackageError>,
}

pub struct PackageManager;

impl PackageManager {
    /// Scans every package directory and validates its manifest and entry file.
    pub fn scan(source: &dyn PackageSource) -> ScanReport {
        let mut report = ScanReport::default();
        let mut seen_ids = BTreeSet::new();

        let packages = match source.list_packages() {
            Ok(packages) => packages,
            Err(error) => {
                report.errors.push(PackageError {
                    package: "<source>".to_string(),
                    message: error,
                });
                return report;
            }
        };

        for package in packages {
            match Self::scan_one(source, &package) {
                Ok(installed) => {
                    if !seen_ids.insert(installed.manifest.id.clone()) {
                        report.errors.push(PackageError {
                            package,
                            message: format!("duplicate package id '{}'", installed.manifest.id),
                        });
                    } else {
                        report.packages.push(installed);
                    }
                }
                Err(message) => report.errors.push(PackageError { package, message }),
            }
        }

        report
            .packages
            .sort_by(|left, right| left.manifest.id.cmp(&right.manifest.id));
        report
    }

    fn scan_one(source: &dyn PackageSource, package: &str) -> Result<InstalledPackage, String> {
        let manifest_text = source.read_manifest(package)?;
        let manifest = Manifest::parse(&manifest_text)
            .map_err(|error| format!("invalid manifest: {error}"))?;

        // Verify the entry file exists and is readable.
        source.read_entry(package, &manifest.entry)?;

        Ok(InstalledPackage {
            root: format!("/apps/{package}"),
            manifest,
        })
    }

    /// Reads the entry script for a discovered package.
    pub fn read_entry(
        source: &dyn PackageSource,
        package: &str,
        installed: &InstalledPackage,
    ) -> Result<String, String> {
        source.read_entry(package, &installed.manifest.entry)
    }
}

/// Maps manifest capabilities onto runtime permissions.
pub fn permissions_for(manifest: &Manifest) -> Permissions {
    let mut permissions = Permissions::default();
    for permission in &manifest.permissions {
        match permission {
            Permission::Time => permissions.time = true,
            Permission::FsApp => permissions.fs_app = true,
            Permission::FsShared => permissions.fs_shared = true,
            Permission::Net => permissions.net = true,
            Permission::Ble => permissions.ble = true,
            Permission::Gpio => permissions.gpio = true,
            Permission::Power => permissions.power = true,
        }
    }
    permissions
}

/// Creates a runtime for a discovered package.
pub fn open_runtime(
    installed: &InstalledPackage,
    ui: Box<dyn UiBridge>,
    fs: Box<dyn FsBridge>,
) -> Runtime {
    Runtime::new(
        installed.manifest.id.clone(),
        permissions_for(&installed.manifest),
        ui,
        fs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::InMemorySource;
    use blueberry_runtime::{RecordingFs, RecordingUi, UiCommand};

    fn source() -> InMemorySource {
        let mut source = InMemorySource::new();
        source.add(
            "hello",
            r#"{"id":"hello","name":"Hello","version":"0.1.0","entry":"main.be","permissions":["time"]}"#,
            "ui.title(\"Hello\")\nreturn 1",
        );
        source.add(
            "clock",
            r#"{"id":"clock","name":"Clock","version":"0.1.0","entry":"main.be","permissions":["time","fs:app"]}"#,
            "return 2",
        );
        source
    }

    #[test]
    fn scans_and_sorts_packages() {
        let report = PackageManager::scan(&source());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.packages.len(), 2);
        assert_eq!(report.packages[0].manifest.id, "clock");
        assert_eq!(report.packages[1].manifest.id, "hello");
        assert_eq!(report.packages[0].root, "/apps/clock");
    }

    #[test]
    fn maps_permissions() {
        let report = PackageManager::scan(&source());
        let clock = report
            .packages
            .iter()
            .find(|package| package.manifest.id == "clock")
            .unwrap();
        let permissions = permissions_for(&clock.manifest);
        assert!(permissions.time);
        assert!(permissions.fs_app);
        assert!(!permissions.net);
    }

    #[test]
    fn invalid_package_does_not_hide_valid_ones() {
        let mut source = source();
        source.add("broken", r#"{"id":"broken","name":"Broken"}"#, "return 0");
        let report = PackageManager::scan(&source);
        assert_eq!(report.packages.len(), 2);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(report.errors[0].package, "broken");
    }

    #[test]
    fn missing_entry_is_an_error() {
        let mut source = InMemorySource::new();
        source.add_manifest_only(
            "ghost",
            r#"{"id":"ghost","name":"Ghost","version":"1","entry":"missing.be"}"#,
        );
        let report = PackageManager::scan(&source);
        assert!(report.packages.is_empty());
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].message.contains("entry not found"));
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut source = InMemorySource::new();
        source.add(
            "a",
            r#"{"id":"same","name":"A","version":"1","entry":"main.be"}"#,
            "return 1",
        );
        source.add(
            "b",
            r#"{"id":"same","name":"B","version":"1","entry":"main.be"}"#,
            "return 2",
        );
        let report = PackageManager::scan(&source);
        assert_eq!(report.packages.len(), 1);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].message.contains("duplicate"));
    }

    #[test]
    fn opens_and_runs_a_package() {
        let source = source();
        let report = PackageManager::scan(&source);
        let hello = report
            .packages
            .iter()
            .find(|package| package.manifest.id == "hello")
            .unwrap();
        let entry = PackageManager::read_entry(&source, "hello", hello).unwrap();

        let recording = std::rc::Rc::new(std::cell::RefCell::new(RecordingUi::default()));
        struct Shared(std::rc::Rc<std::cell::RefCell<RecordingUi>>);
        impl UiBridge for Shared {
            fn apply(&mut self, command: UiCommand) {
                self.0.borrow_mut().apply(command);
            }
        }

        let mut runtime = open_runtime(
            hello,
            Box::new(Shared(recording.clone())),
            Box::new(RecordingFs::new()),
        );
        let result = runtime.run(&entry).unwrap();
        assert_eq!(result.value.as_int(), Some(1));
        assert_eq!(
            recording.borrow().commands[0],
            UiCommand::Title("Hello".into())
        );
    }
}
