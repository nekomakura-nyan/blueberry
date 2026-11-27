//! Package discovery and permission mapping for blueberry-os.

pub mod manager;
pub mod source;

pub use manager::{
    open_runtime, permissions_for, InstalledPackage, PackageError, PackageManager, ScanReport,
};
pub use source::{InMemorySource, PackageSource};
