//! Backlight brightness model.
//!
//! The ESP32 backend maps [`Backlight::duty_u16`] onto an LEDC PWM channel on
//! D6/GPIO43. Keeping the math here makes dimming and sleep behaviour testable.

/// A 0..=100 percent backlight level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Backlight {
    percent: u8,
}

impl Backlight {
    /// Creates a backlight at `percent` (clamped to 0..=100).
    pub fn new(percent: u8) -> Self {
        Self {
            percent: percent.min(100),
        }
    }

    /// A fully on backlight.
    pub fn full() -> Self {
        Self::new(100)
    }

    /// A fully off backlight.
    pub fn off() -> Self {
        Self::new(0)
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }

    pub fn set_percent(&mut self, percent: u8) {
        self.percent = percent.min(100);
    }

    /// The 16-bit LEDC duty for the current level.
    pub fn duty_u16(&self) -> u16 {
        (u32::from(self.percent) * 65_535 / 100) as u16
    }

    /// Dims to 20 percent unless already lower.
    pub fn dim(&mut self) {
        if self.percent > 20 {
            self.percent = 20;
        }
    }

    /// Turns the backlight off.
    pub fn sleep(&mut self) {
        self.percent = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duty_matches_percentage() {
        assert_eq!(Backlight::off().duty_u16(), 0);
        assert_eq!(Backlight::full().duty_u16(), 65_535);
        assert_eq!(Backlight::new(50).duty_u16(), 32_767);
    }

    #[test]
    fn percentage_is_clamped() {
        assert_eq!(Backlight::new(200).percent(), 100);
    }

    #[test]
    fn dim_and_sleep_are_monotonic() {
        let mut backlight = Backlight::full();
        backlight.dim();
        assert_eq!(backlight.percent(), 20);
        backlight.dim();
        assert_eq!(backlight.percent(), 20);
        backlight.sleep();
        assert_eq!(backlight.percent(), 0);
    }
}
