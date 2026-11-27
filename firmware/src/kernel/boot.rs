use std::sync::{Arc, Mutex};

use esp_idf_svc::hal::gpio::{Level, PinDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use log::{info, warn};
use blueberry_os_core::{
    EventBus, Health, Service, ServiceError, ServiceSnapshot, Supervisor,
};

use crate::services::shell::ShellService;

struct BootService {
    bus: EventBus,
    started: bool,
}

impl BootService {
    fn new(bus: EventBus) -> Self {
        Self {
            bus,
            started: false,
        }
    }
}

impl Service for BootService {
    fn name(&self) -> &str {
        "boot"
    }

    fn start(&mut self) -> Result<(), ServiceError> {
        self.bus.publish("boot", "started");
        self.started = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ServiceError> {
        self.started = false;
        Ok(())
    }

    fn health(&self) -> Health {
        if self.started {
            Health::Healthy
        } else {
            Health::degraded("not started")
        }
    }
}

/// Boot the kernel skeleton and keep the main task alive.
///
/// P0 scope: logging, event bus, supervisor, shell service, health checks.
/// Display, WiFi, BLE, storage and the Berry runtime are wired in later
/// phases (see `docs/spec/os.md`).
pub fn run() -> anyhow::Result<()> {
    info!("blueberry-os {} booting", env!("CARGO_PKG_VERSION"));

    let bus = EventBus::new();
    let snapshots = Arc::new(Mutex::new(Vec::<ServiceSnapshot>::new()));

    let mut supervisor = Supervisor::new();
    supervisor.register(Box::new(BootService::new(bus.clone())))?;
    supervisor.register(Box::new(ShellService::new(snapshots.clone())))?;

    supervisor.start_all()?;
    if let Ok(mut guard) = snapshots.lock() {
        *guard = supervisor.snapshot();
    }

    info!("services started: {:?}", supervisor.names());

    // Heartbeat: blink the user LED (GPIO21, active low) and log once a second.
    // This makes "is the application actually running?" observable even when
    // the USB console is silent.
    let peripherals = Peripherals::take()?;
    let mut led = PinDriver::output(peripherals.pins.gpio21)?;
    let mut led_on = false;
    let mut tick: u32 = 0;

    // The main task stays alive and periodically reports failed services.
    // Platform services (display, network, power) will be spawned as threads
    // or registered with the supervisor in P1.
    loop {
        led.set_level(if led_on { Level::Low } else { Level::High })?;
        led_on = !led_on;
        tick = tick.wrapping_add(1);
        info!("blueberry-os heartbeat {tick}");

        if tick % 5 == 0 {
            for snapshot in supervisor.snapshot() {
                if snapshot.state.is_failed() {
                    warn!(
                        "service '{}' is failed: {}",
                        snapshot.name,
                        snapshot
                            .last_error
                            .as_deref()
                            .unwrap_or("no error recorded")
                    );
                }
            }
        }

        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
