//! Platform-agnostic kernel primitives for blueberry-os.
//!
//! This crate intentionally has no dependency on ESP-IDF (or on anything else)
//! so the kernel logic can be exercised on the host with stable Rust and
//! `std`:
//!
//! - [`event`]: topic-based publish/subscribe on `std::sync::mpsc`.
//! - [`service`]: the [`Service`] lifecycle trait, states, health and errors.
//! - [`supervisor`]: registers services, starts them in order, stops them in
//!   reverse order, and enforces a restart budget.
//! - [`shell`]: quoting-aware line parsing and a command registry for the
//!   debug console.
//!
//! Nothing here allocates hardware resources, so every module is testable in
//! a plain `cargo test` run.

pub mod event;
pub mod service;
pub mod shell;
pub mod supervisor;

pub use event::{EventBus, Subscription};
pub use service::{Health, Service, ServiceError, ServiceState};
pub use shell::{Command, CommandHandler, Shell, ShellError};
pub use supervisor::{ServiceSnapshot, Supervisor};
