//! Package manifests and a dependency-free JSON parser for blueberry-os.

pub mod json;
pub mod manifest;

pub use json::{parse as parse_json, JsonError, JsonValue};
pub use manifest::{Manifest, ManifestError, Permission};
