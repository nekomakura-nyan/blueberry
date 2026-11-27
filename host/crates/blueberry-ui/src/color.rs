//! RGB colors and the toolkit's dark theme.

/// An 8-bit-per-channel RGB color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);

    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// Creates a color from its channels.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Converts the color to RGB565, the format used by the GC9A01 panel.
    pub const fn to_rgb565(self) -> u16 {
        ((self.r as u16 >> 3) << 11) | ((self.g as u16 >> 2) << 5) | (self.b as u16 >> 3)
    }
}

/// Colors used by the default dark theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// App background.
    pub background: Color,
    /// Raised surfaces such as cards and list rows.
    pub surface: Color,
    /// Primary body text.
    pub text: Color,
    /// Accent color for selection and progress.
    pub primary: Color,
    /// Secondary text and inactive elements.
    pub muted: Color,
    /// Destructive actions and warnings.
    pub danger: Color,
}

impl Theme {
    /// The default dark theme, tuned for a small round LCD.
    pub const fn dark() -> Self {
        Self {
            background: Color::rgb(18, 18, 20),
            surface: Color::rgb(32, 32, 36),
            text: Color::rgb(236, 236, 240),
            primary: Color::rgb(0, 200, 180),
            muted: Color::rgb(120, 120, 130),
            danger: Color::rgb(220, 70, 70),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_primaries() {
        assert_eq!(Color::BLACK.to_rgb565(), 0x0000);
        assert_eq!(Color::WHITE.to_rgb565(), 0xFFFF);
        assert_eq!(Color::rgb(255, 0, 0).to_rgb565(), 0xF800);
        assert_eq!(Color::rgb(0, 255, 0).to_rgb565(), 0x07E0);
        assert_eq!(Color::rgb(0, 0, 255).to_rgb565(), 0x001F);
    }

    #[test]
    fn rgb565_truncates_low_bits() {
        assert_eq!(Color::rgb(7, 3, 7).to_rgb565(), 0x0000);
        assert_eq!(Color::rgb(8, 4, 8).to_rgb565(), 0x0821);
    }

    #[test]
    fn dark_theme_has_distinct_surfaces() {
        let theme = Theme::dark();
        assert_eq!(theme, Theme::default());
        assert_ne!(theme.background, theme.surface);
        assert_ne!(theme.text, theme.background);
        assert_ne!(theme.primary, theme.danger);
    }
}
