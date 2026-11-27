//! blueberry-os firmware entry point.
//!
//! This binary is intentionally thin: the testable kernel primitives live in
//! the `blueberry-os-core`, `berry-sub` and `blueberry-ui` host crates. This crate wires
//! them to ESP-IDF and owns the platform-specific services.

mod kernel;
mod services;

fn main() {
    // Required by esp-idf-sys: patches some runtime symbols.
    esp_idf_svc::sys::link_patches();

    // Route `log` records to the ESP-IDF logger (USB Serial/JTAG console).
    esp_idf_svc::log::EspLogger::initialize_default();

    if let Err(error) = kernel::boot::run() {
        log::error!("blueberry-os boot failed: {error:?}");
    }
}
