use std::collections::BTreeMap;
use std::fmt;

use crate::json::{self, JsonValue};

/// A capability declared by a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Time,
    FsApp,
    FsShared,
    Net,
    Ble,
    Gpio,
    Power,
}

impl Permission {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "time" => Some(Permission::Time),
            "fs:app" => Some(Permission::FsApp),
            "fs:shared" => Some(Permission::FsShared),
            "net" => Some(Permission::Net),
            "ble" => Some(Permission::Ble),
            "gpio" => Some(Permission::Gpio),
            "power" => Some(Permission::Power),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Time => "time",
            Permission::FsApp => "fs:app",
            Permission::FsShared => "fs:shared",
            Permission::Net => "net",
            Permission::Ble => "ble",
            Permission::Gpio => "gpio",
            Permission::Power => "power",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub entry: String,
    pub icon: Option<String>,
    pub permissions: Vec<Permission>,
    pub min_os: String,
}

impl Manifest {
    /// Parses a `manifest.json` document.
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let value = json::parse(source).map_err(|error| ManifestError::new(error.to_string()))?;
        Self::from_json(&value)
    }

    pub fn from_json(value: &JsonValue) -> Result<Self, ManifestError> {
        let object = value
            .as_object()
            .ok_or_else(|| ManifestError::new("manifest must be a JSON object"))?;

        let id = required_string(object, "id")?;
        validate_id(&id)?;

        let name = required_string(object, "name")?;
        let version = required_string(object, "version")?;
        let entry = required_string(object, "entry")?;
        validate_entry(&entry)?;

        let icon = optional_string(object, "icon")?;
        let min_os = optional_string(object, "min_os")?.unwrap_or_else(|| "0.1.0".to_string());

        let permissions = match object.get("permissions") {
            None => Vec::new(),
            Some(JsonValue::Array(items)) => {
                let mut permissions = Vec::new();
                for item in items {
                    let text = item
                        .as_str()
                        .ok_or_else(|| ManifestError::new("permission entries must be strings"))?;
                    let permission = Permission::parse(text).ok_or_else(|| {
                        ManifestError::new(format!("unknown permission '{}'", text))
                    })?;
                    if !permissions.contains(&permission) {
                        permissions.push(permission);
                    }
                }
                permissions
            }
            Some(other) => {
                return Err(ManifestError::new(format!(
                    "permissions must be an array, found {}",
                    other.type_name()
                )))
            }
        };

        Ok(Self {
            id,
            name,
            version,
            entry,
            icon,
            permissions,
            min_os,
        })
    }

    pub fn has_permission(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub message: String,
}

impl ManifestError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ManifestError {}

fn required_string(
    object: &BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<String, ManifestError> {
    match object.get(key) {
        Some(JsonValue::String(value)) if !value.is_empty() => Ok(value.clone()),
        Some(JsonValue::String(_)) => {
            Err(ManifestError::new(format!("'{}' must not be empty", key)))
        }
        Some(other) => Err(ManifestError::new(format!(
            "'{}' must be a string, found {}",
            key,
            other.type_name()
        ))),
        None => Err(ManifestError::new(format!(
            "missing required field '{}'",
            key
        ))),
    }
}

fn optional_string(
    object: &BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<Option<String>, ManifestError> {
    match object.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(JsonValue::String(value)) => Ok(Some(value.clone())),
        Some(other) => Err(ManifestError::new(format!(
            "'{}' must be a string, found {}",
            key,
            other.type_name()
        ))),
    }
}

fn validate_id(id: &str) -> Result<(), ManifestError> {
    if id.len() > 64 {
        return Err(ManifestError::new("package id is too long (max 64)"));
    }
    if id == "." || id == ".." || id.contains("..") {
        return Err(ManifestError::new("package id must not contain '..'"));
    }
    if id.starts_with('.') {
        return Err(ManifestError::new("package id must not start with '.'"));
    }
    if !id
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-'))
    {
        return Err(ManifestError::new(
            "package id may only contain a-z, 0-9, '.', '_' and '-'",
        ));
    }
    Ok(())
}

fn validate_entry(entry: &str) -> Result<(), ManifestError> {
    if entry.starts_with('/') || entry.starts_with('\\') {
        return Err(ManifestError::new("entry must be a relative path"));
    }
    if entry.split('/').any(|part| part == "..") {
        return Err(ManifestError::new("entry must not contain '..'"));
    }
    if entry.contains('\\') {
        return Err(ManifestError::new("entry must use '/' separators"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &str = r#"
    {
      "id": "hello",
      "name": "Hello",
      "version": "0.1.0",
      "entry": "main.be",
      "icon": "icon.bmp",
      "permissions": ["time"],
      "min_os": "0.1.0"
    }
    "#;

    #[test]
    fn parses_a_manifest() {
        let manifest = Manifest::parse(HELLO).unwrap();
        assert_eq!(manifest.id, "hello");
        assert_eq!(manifest.name, "Hello");
        assert_eq!(manifest.entry, "main.be");
        assert_eq!(manifest.icon.as_deref(), Some("icon.bmp"));
        assert_eq!(manifest.permissions, vec![Permission::Time]);
        assert!(manifest.has_permission(Permission::Time));
    }

    #[test]
    fn defaults_min_os_and_permissions() {
        let manifest =
            Manifest::parse(r#"{"id":"x","name":"X","version":"1","entry":"main.be"}"#).unwrap();
        assert_eq!(manifest.min_os, "0.1.0");
        assert!(manifest.permissions.is_empty());
    }

    #[test]
    fn rejects_missing_and_invalid_fields() {
        assert!(Manifest::parse(r#"{"id":"x"}"#).is_err());
        assert!(
            Manifest::parse(r#"{"id":"../evil","name":"X","version":"1","entry":"main.be"}"#)
                .is_err()
        );
        assert!(
            Manifest::parse(r#"{"id":"X","name":"X","version":"1","entry":"main.be"}"#).is_err()
        );
        assert!(
            Manifest::parse(r#"{"id":"x","name":"X","version":"1","entry":"../escape.be"}"#)
                .is_err()
        );
        assert!(
            Manifest::parse(r#"{"id":"x","name":"X","version":"1","entry":"/abs.be"}"#).is_err()
        );
    }

    #[test]
    fn rejects_unknown_permissions() {
        let error = Manifest::parse(
            r#"{"id":"x","name":"X","version":"1","entry":"main.be","permissions":["root"]}"#,
        )
        .unwrap_err();
        assert!(error.message.contains("unknown permission"));
    }

    #[test]
    fn deduplicates_permissions() {
        let manifest = Manifest::parse(
            r#"{"id":"x","name":"X","version":"1","entry":"main.be","permissions":["time","time"]}"#,
        )
        .unwrap();
        assert_eq!(manifest.permissions, vec![Permission::Time]);
    }
}
