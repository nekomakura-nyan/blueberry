//! XIAO ESP32-S3 pin map for the Round Display.
//!
//! Values are raw ESP32-S3 GPIO numbers (not Arduino `Dx` labels).
//! See `docs/spec/ui.md` and the Seeed Round Display pinout.

pub const LCD_SCLK: u8 = 7; // D8
pub const LCD_MISO: u8 = 8; // D9
pub const LCD_MOSI: u8 = 9; // D10
pub const LCD_CS: u8 = 2; // D1
pub const LCD_DC: u8 = 4; // D3
pub const LCD_RST: Option<u8> = None; // tied to the board reset
pub const LCD_BACKLIGHT: u8 = 43; // D6

pub const TOUCH_SDA: u8 = 5; // D4
pub const TOUCH_SCL: u8 = 6; // D5
pub const TOUCH_INT: u8 = 44; // D7
pub const TOUCH_I2C_ADDRESS: u8 = 0x2e;

pub const SD_CS: u8 = 3; // D2
pub const SD_SCLK: u8 = 7; // D8
pub const SD_MISO: u8 = 8; // D9
pub const SD_MOSI: u8 = 9; // D10

pub const BATTERY_ADC: u8 = 1; // D0 / A0, via the Round Display KE switch

pub const USER_LED: u8 = 21; // active low
pub const BOOT_BUTTON: u8 = 0;

pub const DISPLAY_WIDTH: u16 = 240;
pub const DISPLAY_HEIGHT: u16 = 240;

/// The Round Display's KE switch must be on for backlight and battery sensing.
pub const KE_SWITCH_REQUIRED: bool = true;
