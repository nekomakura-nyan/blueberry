//! Deterministic lifecycle supervision for a set of [`Service`]s.
//!
//! The supervisor owns the services, starts them in registration order, stops
//! them in reverse order, and remembers the last error each one produced.
//! Restarts are counted per service; once the budget is spent the service is
//! marked [`ServiceState::Failed`] and will not be restarted again.

use std::fmt;

use crate::service::{Health, Service, ServiceError, ServiceState};

/// A point-in-time view of one supervised service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSnapshot {
    /// Name reported by [`Service::name`] at registration time.
    pub name: String,
    /// Current lifecycle state.
    pub state: ServiceState,
    /// Health as reported right now by the service.
    pub health: Health,
    /// Last error produced by `start()` / `stop()` / `restart()`, if any.
    pub last_error: Option<String>,
}

struct Entry {
    service: Box<dyn Service>,
    state: ServiceState,
    last_error: Option<String>,
    restarts: u32,
}

/// Owns services and drives their lifecycle.
///
/// # Example
///
/// ```no_run
/// use blueberry_os_core::service::{Health, Service, ServiceError};
/// use blueberry_os_core::supervisor::Supervisor;
///
/// struct Greeter;
/// impl Service for Greeter {
///     fn name(&self) -> &str { "greeter" }
///     fn start(&mut self) -> Result<(), ServiceError> { Ok(()) }
///     fn stop(&mut self) -> Result<(), ServiceError> { Ok(()) }
///     fn health(&self) -> Health { Health::Healthy }
/// }
///
/// let mut sup = Supervisor::new();
/// sup.register(Box::new(Greeter)).expect("unique name");
/// sup.start_all().expect("all services started");
/// ```
pub struct Supervisor {
    entries: Vec<Entry>,
    max_restarts: u32,
}

impl Supervisor {
    /// Default restart budget per service.
    pub const DEFAULT_MAX_RESTARTS: u32 = 3;

    /// Creates an empty supervisor with [`Self::DEFAULT_MAX_RESTARTS`].
    pub fn new() -> Self {
        Self::with_max_restarts(Self::DEFAULT_MAX_RESTARTS)
    }

    /// Creates an empty supervisor with an explicit restart budget.
    ///
    /// A budget of `0` forbids restarts entirely.
    pub fn with_max_restarts(max_restarts: u32) -> Self {
        Self {
            entries: Vec::new(),
            max_restarts,
        }
    }

    /// Registers a service in start order.
    ///
    /// Fails if the name is empty or already registered; nothing is added in
    /// that case.
    pub fn register(&mut self, service: Box<dyn Service>) -> Result<(), ServiceError> {
        let name = service.name().to_string();
        if name.is_empty() {
            return Err(ServiceError::new("service name must not be empty"));
        }
        if self
            .entries
            .iter()
            .any(|entry| entry.service.name() == name)
        {
            return Err(ServiceError::new(format!(
                "service already registered: {name}"
            )));
        }
        self.entries.push(Entry {
            service,
            state: ServiceState::Registered,
            last_error: None,
            restarts: 0,
        });
        Ok(())
    }

    /// `true` when a service with this name is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.service.name() == name)
    }

    /// Registered names, in start order.
    pub fn names(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|entry| entry.service.name())
            .collect()
    }

    /// Number of registered services.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` when no service is registered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Restart budget applied to each service.
    pub fn max_restarts(&self) -> u32 {
        self.max_restarts
    }

    /// Changes the restart budget for future [`Self::restart`] calls.
    ///
    /// Already-recorded restart counts are kept.
    pub fn set_max_restarts(&mut self, max_restarts: u32) {
        self.max_restarts = max_restarts;
    }

    /// Restarts recorded for `name`, if it is registered.
    pub fn restart_count(&self, name: &str) -> Option<u32> {
        self.entries
            .iter()
            .find(|entry| entry.service.name() == name)
            .map(|entry| entry.restarts)
    }

    /// Starts every service in registration order.
    ///
    /// Every service is attempted even if an earlier one fails, so one broken
    /// driver does not keep the rest of the system down. Already-running
    /// services are skipped. Returns the first error encountered, if any; the
    /// per-service outcome is recorded in the snapshot either way.
    pub fn start_all(&mut self) -> Result<(), ServiceError> {
        let mut first_error = None;
        for entry in &mut self.entries {
            if matches!(entry.state, ServiceState::Running | ServiceState::Starting) {
                continue;
            }
            entry.state = ServiceState::Starting;
            match entry.service.start() {
                Ok(()) => {
                    entry.state = ServiceState::Running;
                    entry.last_error = None;
                }
                Err(err) => {
                    entry.state = ServiceState::Failed;
                    entry.last_error = Some(err.to_string());
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Stops every running service in reverse registration order.
    ///
    /// Every service is attempted. Returns the first error encountered, if
    /// any. A service whose `stop()` fails is marked [`ServiceState::Failed`].
    pub fn stop_all(&mut self) -> Result<(), ServiceError> {
        let mut first_error = None;
        for entry in self.entries.iter_mut().rev() {
            if !matches!(entry.state, ServiceState::Running | ServiceState::Starting) {
                continue;
            }
            entry.state = ServiceState::Stopping;
            match entry.service.stop() {
                Ok(()) => {
                    entry.state = ServiceState::Stopped;
                    entry.last_error = None;
                }
                Err(err) => {
                    entry.state = ServiceState::Failed;
                    entry.last_error = Some(err.to_string());
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Stops (if needed) and starts a single service, counting the attempt
    /// against its restart budget.
    ///
    /// Returns an error for an unknown service, for a service whose budget is
    /// exhausted (the state becomes [`ServiceState::Failed`]), and for any
    /// failure from `stop()` / `start()`.
    pub fn restart(&mut self, name: &str) -> Result<(), ServiceError> {
        let limit = self.max_restarts;
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.service.name() == name)
        else {
            return Err(ServiceError::new(format!("unknown service: {name}")));
        };

        if entry.restarts >= limit {
            let message = format!("restart limit ({limit}) exceeded for service: {name}");
            entry.state = ServiceState::Failed;
            entry.last_error = Some(message.clone());
            return Err(ServiceError::new(message));
        }
        entry.restarts = entry.restarts.saturating_add(1);

        if matches!(entry.state, ServiceState::Running | ServiceState::Starting) {
            entry.state = ServiceState::Stopping;
            if let Err(err) = entry.service.stop() {
                entry.state = ServiceState::Failed;
                entry.last_error = Some(err.to_string());
                return Err(err);
            }
        }

        entry.state = ServiceState::Starting;
        match entry.service.start() {
            Ok(()) => {
                entry.state = ServiceState::Running;
                entry.last_error = None;
                Ok(())
            }
            Err(err) => {
                entry.state = ServiceState::Failed;
                entry.last_error = Some(err.to_string());
                Err(err)
            }
        }
    }

    /// Captures the state, health and last error of every service.
    pub fn snapshot(&self) -> Vec<ServiceSnapshot> {
        self.entries
            .iter()
            .map(|entry| ServiceSnapshot {
                name: entry.service.name().to_string(),
                state: entry.state,
                health: entry.service.health(),
                last_error: entry.last_error.clone(),
            })
            .collect()
    }
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Supervisor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Supervisor")
            .field("max_restarts", &self.max_restarts)
            .field(
                "services",
                &self
                    .entries
                    .iter()
                    .map(|entry| (entry.service.name(), entry.state))
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    struct Mock {
        name: &'static str,
        log: Log,
        starts: u32,
        fail_start: bool,
        fail_start_once: bool,
        fail_stop: bool,
        health: Health,
    }

    impl Mock {
        fn new(name: &'static str, log: &Log) -> Self {
            Self {
                name,
                log: Arc::clone(log),
                starts: 0,
                fail_start: false,
                fail_start_once: false,
                fail_stop: false,
                health: Health::Healthy,
            }
        }

        fn record(&self, verb: &str) {
            self.log
                .lock()
                .expect("test log poisoned")
                .push(format!("{verb}:{}", self.name));
        }
    }

    impl Service for Mock {
        fn name(&self) -> &str {
            self.name
        }

        fn start(&mut self) -> Result<(), ServiceError> {
            self.record("start");
            self.starts = self.starts.saturating_add(1);
            if self.fail_start || (self.fail_start_once && self.starts == 1) {
                return Err(ServiceError::with_source(
                    format!("{} cannot start", self.name),
                    "mock failure",
                ));
            }
            Ok(())
        }

        fn stop(&mut self) -> Result<(), ServiceError> {
            self.record("stop");
            if self.fail_stop {
                return Err(ServiceError::new(format!("{} cannot stop", self.name)));
            }
            Ok(())
        }

        fn health(&self) -> Health {
            self.health.clone()
        }
    }

    fn take(log: &Log) -> Vec<String> {
        std::mem::take(&mut *log.lock().expect("test log poisoned"))
    }

    fn state_of(sup: &Supervisor, name: &str) -> ServiceState {
        sup.snapshot()
            .into_iter()
            .find(|snap| snap.name == name)
            .expect("service in snapshot")
            .state
    }

    #[test]
    fn starts_in_registration_order() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        for name in ["alpha", "beta", "gamma"] {
            sup.register(Box::new(Mock::new(name, &log))).unwrap();
        }

        sup.start_all().expect("all services start");

        assert_eq!(take(&log), vec!["start:alpha", "start:beta", "start:gamma"]);
        assert!(sup
            .snapshot()
            .iter()
            .all(|snap| snap.state == ServiceState::Running));
    }

    #[test]
    fn stops_in_reverse_order() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        for name in ["alpha", "beta", "gamma"] {
            sup.register(Box::new(Mock::new(name, &log))).unwrap();
        }
        sup.start_all().unwrap();
        take(&log);

        sup.stop_all().expect("all services stop");

        assert_eq!(take(&log), vec!["stop:gamma", "stop:beta", "stop:alpha"]);
        assert!(sup
            .snapshot()
            .iter()
            .all(|snap| snap.state == ServiceState::Stopped));
    }

    #[test]
    fn start_is_idempotent_for_running_services() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        sup.register(Box::new(Mock::new("net", &log))).unwrap();
        sup.start_all().unwrap();
        take(&log);

        sup.start_all().expect("second start is a no-op");
        assert!(take(&log).is_empty());
    }

    #[test]
    fn restart_stops_then_starts_and_counts() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        sup.register(Box::new(Mock::new("net", &log))).unwrap();
        sup.start_all().unwrap();
        take(&log);

        sup.restart("net").expect("restart succeeds");

        assert_eq!(take(&log), vec!["stop:net", "start:net"]);
        assert_eq!(sup.restart_count("net"), Some(1));
        assert_eq!(state_of(&sup, "net"), ServiceState::Running);
    }

    #[test]
    fn restart_can_bring_up_a_never_started_service() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        sup.register(Box::new(Mock::new("late", &log))).unwrap();

        sup.restart("late").expect("restart starts it");

        assert_eq!(take(&log), vec!["start:late"]);
        assert_eq!(state_of(&sup, "late"), ServiceState::Running);
    }

    #[test]
    fn restart_unknown_service_errors() {
        let mut sup = Supervisor::new();
        let err = sup.restart("ghost").expect_err("unknown service");
        assert!(err.message().contains("unknown service"));
    }

    #[test]
    fn failure_path_records_error_and_exhausts_budget() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::with_max_restarts(2);
        let mut mock = Mock::new("dma", &log);
        mock.fail_start = true;
        sup.register(Box::new(mock)).unwrap();

        let err = sup.start_all().expect_err("start fails");
        assert!(err.message().contains("dma cannot start"));
        let snap = sup.snapshot().pop().expect("one snapshot");
        assert_eq!(snap.state, ServiceState::Failed);
        assert_eq!(
            snap.last_error.as_deref(),
            Some("dma cannot start (source: mock failure)")
        );

        // Two restarts are allowed, both fail the same way.
        assert!(sup.restart("dma").is_err());
        assert!(sup.restart("dma").is_err());
        assert_eq!(sup.restart_count("dma"), Some(2));

        // The third attempt is refused by policy, not by the mock.
        let err = sup.restart("dma").expect_err("budget exhausted");
        assert!(err.message().contains("restart limit"));
        assert_eq!(sup.restart_count("dma"), Some(2));
        let snap = sup.snapshot().pop().expect("one snapshot");
        assert_eq!(snap.state, ServiceState::Failed);
        assert!(snap
            .last_error
            .as_deref()
            .is_some_and(|msg| msg.contains("restart limit")));
    }

    #[test]
    fn zero_budget_forbids_restarts() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::with_max_restarts(0);
        sup.register(Box::new(Mock::new("net", &log))).unwrap();
        sup.start_all().unwrap();
        take(&log);

        assert!(sup.restart("net").is_err());
        assert!(take(&log).is_empty());
        assert_eq!(state_of(&sup, "net"), ServiceState::Failed);
    }

    #[test]
    fn successful_restart_clears_last_error() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        let mut mock = Mock::new("flaky", &log);
        mock.fail_start_once = true;
        sup.register(Box::new(mock)).unwrap();

        assert!(sup.start_all().is_err());
        let snap = sup.snapshot().pop().unwrap();
        assert_eq!(snap.state, ServiceState::Failed);
        assert!(snap.last_error.is_some());

        // The second start succeeds, so the recorded error must be cleared.
        sup.restart("flaky").expect("second start succeeds");
        let snap = sup.snapshot().pop().unwrap();
        assert_eq!(snap.state, ServiceState::Running);
        assert_eq!(snap.last_error, None);
        assert_eq!(sup.restart_count("flaky"), Some(1));
    }

    #[test]
    fn stop_failure_marks_failed() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        let mut mock = Mock::new("flaky", &log);
        mock.fail_stop = true;
        sup.register(Box::new(mock)).unwrap();
        sup.start_all().unwrap();

        let err = sup.stop_all().expect_err("stop fails");
        assert!(err.message().contains("flaky cannot stop"));
        let snap = sup.snapshot().pop().unwrap();
        assert_eq!(snap.state, ServiceState::Failed);
        assert!(snap.last_error.is_some());
    }

    #[test]
    fn rejects_duplicate_and_empty_names() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        sup.register(Box::new(Mock::new("net", &log))).unwrap();
        assert!(sup.register(Box::new(Mock::new("net", &log))).is_err());
        assert!(sup.register(Box::new(Mock::new("", &log))).is_err());
        assert_eq!(sup.len(), 1);
        assert!(sup.contains("net"));
        assert_eq!(sup.names(), vec!["net"]);
    }

    #[test]
    fn snapshot_reports_health() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        let mut mock = Mock::new("radio", &log);
        mock.health = Health::Degraded("rssi low".into());
        sup.register(Box::new(mock)).unwrap();
        sup.start_all().unwrap();

        let snap = sup.snapshot().pop().unwrap();
        assert_eq!(snap.name, "radio");
        assert_eq!(snap.health, Health::Degraded("rssi low".into()));
        assert_eq!(snap.state, ServiceState::Running);
        assert_eq!(snap.last_error, None);
    }

    #[test]
    fn one_failure_does_not_block_the_others() {
        let log: Log = Arc::default();
        let mut sup = Supervisor::new();
        sup.register(Box::new(Mock::new("a", &log))).unwrap();
        let mut bad = Mock::new("b", &log);
        bad.fail_start = true;
        sup.register(Box::new(bad)).unwrap();
        sup.register(Box::new(Mock::new("c", &log))).unwrap();

        let err = sup.start_all().expect_err("first error surfaces");
        assert!(err.message().contains("b cannot start"));
        assert_eq!(state_of(&sup, "a"), ServiceState::Running);
        assert_eq!(state_of(&sup, "b"), ServiceState::Failed);
        assert_eq!(state_of(&sup, "c"), ServiceState::Running);
    }

    #[test]
    fn empty_supervisor_is_inert() {
        let mut sup = Supervisor::new();
        assert!(sup.is_empty());
        assert_eq!(sup.max_restarts(), Supervisor::DEFAULT_MAX_RESTARTS);
        sup.start_all().unwrap();
        sup.stop_all().unwrap();
        assert!(sup.snapshot().is_empty());
    }
}
