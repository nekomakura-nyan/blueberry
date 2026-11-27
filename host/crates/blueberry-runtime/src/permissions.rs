/// Capabilities declared by a package manifest.
///
/// The runtime enforces the ones it owns (`fs_app`); the OS enforces network,
/// BLE, GPIO and power access at the bridge boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Permissions {
    /// Read/write files inside the package's own directory.
    pub fs_app: bool,
    /// Read/write the shared `/data` area.
    pub fs_shared: bool,
    /// Use WiFi / HTTP.
    pub net: bool,
    /// Use BLE.
    pub ble: bool,
    /// Use raw GPIO.
    pub gpio: bool,
    /// Read battery / control backlight / sleep.
    pub power: bool,
    /// Read the clock.
    pub time: bool,
}

impl Permissions {
    /// The default package permissions: its own files and the clock.
    pub fn app() -> Self {
        Self {
            fs_app: true,
            time: true,
            ..Self::default()
        }
    }

    /// All permissions (built-in applications).
    pub fn trusted() -> Self {
        Self {
            fs_app: true,
            fs_shared: true,
            net: true,
            ble: true,
            gpio: true,
            power: true,
            time: true,
        }
    }

    pub fn allows_fs(&self) -> bool {
        self.fs_app || self.fs_shared
    }
}
