//! Berry runtime bindings for blueberry-os.
//!
//! This crate connects the `berry-sub` VM to the platform through two small
//! traits: [`UiBridge`] for rendering and [`FsBridge`] for storage. The OS
//! provides the real implementations; tests use recording implementations.

pub mod bridge;
pub mod permissions;
pub mod runtime;

pub use bridge::{FsBridge, RecordingFs, RecordingUi, UiBridge, UiCommand};
pub use permissions::Permissions;
pub use runtime::{RunReport, Runtime, SharedUi};
