//! Host-testable drivers for the Seeed XIAO ESP32-S3 Round Display.
//!
//! The drivers are split from the ESP-IDF bus implementations so the command
//! sequences, coordinate transforms and battery math can be tested on the host.
//! The firmware provides `DisplayBus` / `TouchBus` implementations backed by
//! `esp-idf-hal` SPI and I2C.

pub mod backlight;
pub mod battery;
pub mod board;
pub mod display;
pub mod touch;

use std::fmt;

/// A driver-level error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverError {
    pub message: String,
}

impl DriverError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DriverError {}

pub use backlight::Backlight;
pub use battery::{average_millivolts, percent_from_millivolts, EMPTY_MV, FULL_MV};
pub use board::*;
pub use display::{DisplayBus, Gc9a01};
pub use touch::{decode_sample, TouchTransform};
