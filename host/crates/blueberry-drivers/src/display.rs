//! GC9A01 240x240 display driver.
//!
//! The driver emits command/data writes through [`DisplayBus`]. The firmware
//! implements that trait with `esp-idf-hal` SPI; tests use a recording bus.

use crate::board::{DISPLAY_HEIGHT, DISPLAY_WIDTH};
use crate::DriverError;

/// A byte-level display transport.
pub trait DisplayBus {
    fn write_command(&mut self, command: u8);
    fn write_data(&mut self, data: &[u8]);
    fn delay_ms(&mut self, ms: u32);
}

/// GC9A01 initialisation sequence: (command, data, delay-after-ms).
const INIT: &[(u8, &[u8], u16)] = &[
    (0xEF, &[], 0),
    (0xEB, &[0x14], 0),
    (0xFE, &[], 0),
    (0xEF, &[], 0),
    (0xEB, &[0x14], 0),
    (0x84, &[0x40], 0),
    (0x85, &[0xFF], 0),
    (0x86, &[0xFF], 0),
    (0x87, &[0xFF], 0),
    (0x88, &[0x0A], 0),
    (0x89, &[0x21], 0),
    (0x8A, &[0x00], 0),
    (0x8B, &[0x80], 0),
    (0x8C, &[0x01], 0),
    (0x8D, &[0x01], 0),
    (0x8E, &[0xFF], 0),
    (0x8F, &[0xFF], 0),
    (0xB6, &[0x00, 0x00], 0),
    (0x36, &[0x48], 0),
    (0x3A, &[0x05], 0),
    (0x90, &[0x08, 0x08, 0x08, 0x08], 0),
    (0xBD, &[0x06], 0),
    (0xBC, &[0x00], 0),
    (0xFF, &[0x60, 0x01, 0x04], 0),
    (0xC3, &[0x13], 0),
    (0xC4, &[0x13], 0),
    (0xC9, &[0x22], 0),
    (0xBE, &[0x11], 0),
    (0xE1, &[0x10, 0x0E], 0),
    (0xDF, &[0x21, 0x0C, 0x02], 0),
    (0xF0, &[0x45, 0x09, 0x08, 0x08, 0x26, 0x2A], 0),
    (0xF1, &[0x43, 0x70, 0x72, 0x36, 0x37, 0x6F], 0),
    (0xF2, &[0x45, 0x09, 0x08, 0x08, 0x26, 0x2A], 0),
    (0xF3, &[0x43, 0x70, 0x72, 0x36, 0x37, 0x6F], 0),
    (0xED, &[0x1B, 0x0B], 0),
    (0xAE, &[0x77], 0),
    (0xCD, &[0x63], 0),
    (
        0x70,
        &[0x07, 0x07, 0x04, 0x0E, 0x0F, 0x09, 0x07, 0x08, 0x03],
        0,
    ),
    (0xE8, &[0x34], 0),
    (
        0x62,
        &[
            0x18, 0x0D, 0x71, 0xED, 0x70, 0x70, 0x18, 0x0F, 0x71, 0xEF, 0x70, 0x70,
        ],
        0,
    ),
    (
        0x63,
        &[
            0x18, 0x11, 0x71, 0xF1, 0x70, 0x70, 0x18, 0x13, 0x71, 0xF3, 0x70, 0x70,
        ],
        0,
    ),
    (0x64, &[0x28, 0x29, 0xF1, 0x01, 0xF1, 0x00, 0x07], 0),
    (
        0x66,
        &[
            0x3C, 0x00, 0xCD, 0x67, 0x45, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00,
        ],
        0,
    ),
    (
        0x67,
        &[0x00, 0x3C, 0x00, 0x00, 0x00, 0x01, 0x54, 0x10, 0x32, 0x98],
        0,
    ),
    (0x74, &[0x10, 0x85, 0x80, 0x00, 0x00, 0x4E, 0x00], 0),
    (0x98, &[0x3E, 0x07], 0),
    (0x35, &[], 0),
    (0x21, &[], 0),
    (0x11, &[], 120),
    (0x29, &[], 20),
];

/// A GC9A01 panel.
pub struct Gc9a01<B: DisplayBus> {
    bus: B,
    width: u16,
    height: u16,
}

impl<B: DisplayBus> Gc9a01<B> {
    pub fn new(bus: B) -> Self {
        Self {
            bus,
            width: DISPLAY_WIDTH,
            height: DISPLAY_HEIGHT,
        }
    }

    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    pub fn bus(&self) -> &B {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    /// Runs the panel initialisation sequence.
    pub fn init(&mut self) {
        for (command, data, delay) in INIT {
            self.bus.write_command(*command);
            if !data.is_empty() {
                self.bus.write_data(data);
            }
            if *delay > 0 {
                self.bus.delay_ms(u32::from(*delay));
            }
        }
    }

    /// Sets the active drawing window (inclusive coordinates).
    pub fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        self.bus.write_command(0x2A);
        self.bus
            .write_data(&[(x0 >> 8) as u8, x0 as u8, (x1 >> 8) as u8, x1 as u8]);
        self.bus.write_command(0x2B);
        self.bus
            .write_data(&[(y0 >> 8) as u8, y0 as u8, (y1 >> 8) as u8, y1 as u8]);
        self.bus.write_command(0x2C);
    }

    /// Pushes a rectangle of RGB565 pixels. The pixel count must match
    /// `width * height`.
    pub fn draw_pixels(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        pixels: &[u16],
    ) -> Result<(), DriverError> {
        if width == 0 || height == 0 {
            return Err(DriverError::new("draw_pixels: zero-sized rectangle"));
        }
        let expected = usize::from(width) * usize::from(height);
        if pixels.len() != expected {
            return Err(DriverError::new(format!(
                "draw_pixels: expected {} pixels, got {}",
                expected,
                pixels.len()
            )));
        }
        let x1 = x
            .checked_add(width - 1)
            .ok_or_else(|| DriverError::new("draw_pixels: x overflow"))?;
        let y1 = y
            .checked_add(height - 1)
            .ok_or_else(|| DriverError::new("draw_pixels: y overflow"))?;
        if x1 >= self.width || y1 >= self.height {
            return Err(DriverError::new("draw_pixels: rectangle out of bounds"));
        }

        self.set_window(x, y, x1, y1);

        let mut buffer = [0u8; 256];
        for chunk in pixels.chunks(128) {
            for (index, pixel) in chunk.iter().enumerate() {
                buffer[index * 2] = (pixel >> 8) as u8;
                buffer[index * 2 + 1] = *pixel as u8;
            }
            self.bus.write_data(&buffer[..chunk.len() * 2]);
        }
        Ok(())
    }

    /// Fills the whole panel with one colour without allocating a frame buffer.
    pub fn fill(&mut self, color: u16) {
        self.set_window(0, 0, self.width - 1, self.height - 1);
        let mut buffer = [0u8; 256];
        for index in 0..128 {
            buffer[index * 2] = (color >> 8) as u8;
            buffer[index * 2 + 1] = color as u8;
        }
        let total = usize::from(self.width) * usize::from(self.height);
        let mut remaining = total;
        while remaining > 0 {
            let count = remaining.min(128);
            self.bus.write_data(&buffer[..count * 2]);
            remaining -= count;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockBus {
        commands: Vec<u8>,
        data: Vec<Vec<u8>>,
        delays: Vec<u32>,
    }

    impl DisplayBus for MockBus {
        fn write_command(&mut self, command: u8) {
            self.commands.push(command);
        }

        fn write_data(&mut self, data: &[u8]) {
            self.data.push(data.to_vec());
        }

        fn delay_ms(&mut self, ms: u32) {
            self.delays.push(ms);
        }
    }

    #[test]
    fn init_runs_command_sequence_and_delays() {
        let mut display = Gc9a01::new(MockBus::default());
        display.init();
        let bus = display.bus();
        assert_eq!(bus.commands.first(), Some(&0xEF));
        assert!(bus.commands.contains(&0x11));
        assert!(bus.commands.contains(&0x29));
        assert_eq!(bus.delays, vec![120, 20]);
    }

    #[test]
    fn draw_pixels_sets_window_and_streams_big_endian() {
        let mut display = Gc9a01::new(MockBus::default());
        let pixels = [0x1234u16, 0xABCDu16];
        display.draw_pixels(10, 20, 2, 1, &pixels).unwrap();
        let bus = display.bus();
        assert_eq!(bus.commands, vec![0x2A, 0x2B, 0x2C]);
        assert_eq!(bus.data[0], vec![0x00, 10, 0x00, 11]);
        assert_eq!(bus.data[1], vec![0x00, 20, 0x00, 20]);
        assert_eq!(bus.data[2], vec![0x12, 0x34, 0xAB, 0xCD]);
    }

    #[test]
    fn draw_pixels_rejects_bad_sizes_and_bounds() {
        let mut display = Gc9a01::new(MockBus::default());
        assert!(display.draw_pixels(0, 0, 2, 2, &[0]).is_err());
        assert!(display.draw_pixels(239, 0, 2, 1, &[0, 0]).is_err());
        assert!(display.draw_pixels(0, 0, 0, 0, &[]).is_err());
    }

    #[test]
    fn fill_streams_every_pixel() {
        let mut display = Gc9a01::new(MockBus::default());
        display.fill(0xFFFF);
        let bus = display.bus();
        let total: usize = 240 * 240;
        let streamed: usize = bus.data.iter().skip(2).map(Vec::len).sum::<usize>() / 2;
        assert_eq!(streamed, total);
    }
}
