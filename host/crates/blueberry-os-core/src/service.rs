//! The service lifecycle contract.
//!
//! A [`Service`] is anything the kernel can start, stop and ask about:
//! a network stack, a display driver, a logging sink. The trait deliberately
//! says nothing about threads or async; the supervisor drives it from one
//! place so ordering is predictable.

use std::error::Error;
use std::fmt;

/// Lifecycle state of a service.
///
/// The supervisor owns the canonical state; individual services normally do
/// not need to track it themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceState {
    /// Known to the supervisor, never started.
    Registered,
    /// `start()` is in progress.
    Starting,
    /// Started successfully and not yet stopped.
    Running,
    /// `stop()` is in progress.
    Stopping,
    /// Stopped cleanly (or never needed to run).
    Stopped,
    /// `start()` or `stop()` returned an error.
    Failed,
}

impl ServiceState {
    /// Whether the service is believed to be up.
    pub fn is_running(self) -> bool {
        matches!(self, ServiceState::Running)
    }

    /// Whether the service is in a terminal bad state.
    pub fn is_failed(self) -> bool {
        matches!(self, ServiceState::Failed)
    }

    /// Stable, lowercase name suitable for logs and shell output.
    pub fn as_str(self) -> &'static str {
        match self {
            ServiceState::Registered => "registered",
            ServiceState::Starting => "starting",
            ServiceState::Running => "running",
            ServiceState::Stopping => "stopping",
            ServiceState::Stopped => "stopped",
            ServiceState::Failed => "failed",
        }
    }
}

impl fmt::Display for ServiceState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Self-reported health of a running service.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Health {
    /// Fully operational.
    Healthy,
    /// Operational but impaired; the string explains how.
    Degraded(String),
    /// Not usable; the string explains why.
    Unhealthy(String),
}

impl Health {
    /// Convenience constructor for [`Health::Degraded`].
    pub fn degraded(reason: impl Into<String>) -> Self {
        Health::Degraded(reason.into())
    }

    /// Convenience constructor for [`Health::Unhealthy`].
    pub fn unhealthy(reason: impl Into<String>) -> Self {
        Health::Unhealthy(reason.into())
    }

    /// `true` only for [`Health::Healthy`].
    pub fn is_healthy(&self) -> bool {
        matches!(self, Health::Healthy)
    }

    /// A short human-readable description.
    pub fn describe(&self) -> &str {
        match self {
            Health::Healthy => "healthy",
            Health::Degraded(reason) | Health::Unhealthy(reason) => reason,
        }
    }
}

impl fmt::Display for Health {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Health::Healthy => f.write_str("healthy"),
            Health::Degraded(reason) => write!(f, "degraded: {reason}"),
            Health::Unhealthy(reason) => write!(f, "unhealthy: {reason}"),
        }
    }
}

/// Error returned by [`Service::start`] / [`Service::stop`].
///
/// This crate has no dependencies, so the error carries a human-readable
/// message plus an optional description of the underlying cause instead of a
/// boxed `source()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError {
    message: String,
    source: Option<String>,
}

impl ServiceError {
    /// Creates an error with a message and no source.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    /// Creates an error with a message and an underlying-cause description.
    pub fn with_source(message: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: Some(source.into()),
        }
    }

    /// The primary message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The optional underlying-cause description.
    pub fn source_description(&self) -> Option<&str> {
        self.source.as_deref()
    }

    /// Attaches (or replaces) the underlying-cause description.
    pub fn with_context(self, source: impl Into<String>) -> Self {
        Self {
            message: self.message,
            source: Some(source.into()),
        }
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            Some(source) => write!(f, "{} (source: {})", self.message, source),
            None => f.write_str(&self.message),
        }
    }
}

impl Error for ServiceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The cause is free text, not a typed error; nothing to chain to.
        None
    }
}

/// Something the kernel can start, stop and interrogate.
///
/// Implementors must be cheap to query: [`Service::health`] takes `&self` and
/// is called for every supervisor snapshot.
pub trait Service {
    /// Unique, stable name used for lookups and logs.
    fn name(&self) -> &str;

    /// Brings the service up. Called at most once per successful run.
    fn start(&mut self) -> Result<(), ServiceError>;

    /// Shuts the service down, releasing resources.
    fn stop(&mut self) -> Result<(), ServiceError>;

    /// Current health. Must not block; report unknown state as
    /// [`Health::Unhealthy`].
    fn health(&self) -> Health;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockService {
        name: &'static str,
        started: bool,
        fail_start: bool,
        health: Health,
    }

    impl MockService {
        fn new(name: &'static str) -> Self {
            Self {
                name,
                started: false,
                fail_start: false,
                health: Health::Healthy,
            }
        }
    }

    impl Service for MockService {
        fn name(&self) -> &str {
            self.name
        }

        fn start(&mut self) -> Result<(), ServiceError> {
            if self.fail_start {
                return Err(ServiceError::with_source("start failed", "no clock"));
            }
            self.started = true;
            Ok(())
        }

        fn stop(&mut self) -> Result<(), ServiceError> {
            if !self.started {
                return Err(ServiceError::new("not running"));
            }
            self.started = false;
            Ok(())
        }

        fn health(&self) -> Health {
            self.health.clone()
        }
    }

    #[test]
    fn lifecycle_round_trip() {
        let mut service = MockService::new("net");
        assert_eq!(service.name(), "net");
        assert!(!service.started);

        service.start().expect("start should succeed");
        assert!(service.started);
        assert_eq!(service.health(), Health::Healthy);

        service.stop().expect("stop should succeed");
        assert!(!service.started);
        assert_eq!(service.stop(), Err(ServiceError::new("not running")));
    }

    #[test]
    fn start_failure_reports_source() {
        let mut service = MockService::new("dma");
        service.fail_start = true;

        let err = service.start().expect_err("start must fail");
        assert_eq!(err.message(), "start failed");
        assert_eq!(err.source_description(), Some("no clock"));
        assert_eq!(err.to_string(), "start failed (source: no clock)");
    }

    #[test]
    fn health_helpers() {
        assert!(Health::Healthy.is_healthy());
        assert!(!Health::degraded("hot").is_healthy());
        assert_eq!(Health::degraded("hot").describe(), "hot");
        assert_eq!(Health::unhealthy("dead").to_string(), "unhealthy: dead");
        assert_eq!(Health::Degraded("x".into()).describe(), "x");
    }

    #[test]
    fn state_predicates_and_names() {
        assert!(ServiceState::Running.is_running());
        assert!(!ServiceState::Starting.is_running());
        assert!(ServiceState::Failed.is_failed());
        assert_eq!(ServiceState::Stopping.as_str(), "stopping");
        assert_eq!(ServiceState::Registered.to_string(), "registered");
    }

    #[test]
    fn error_context_replaces_source() {
        let err = ServiceError::new("boom").with_context("bus timeout");
        assert_eq!(err.source_description(), Some("bus timeout"));
        let plain = ServiceError::new("boom");
        assert_eq!(plain.source_description(), None);
        assert_eq!(plain.to_string(), "boom");
        // The error implements std::error::Error.
        let _: &dyn Error = &plain;
    }
}
