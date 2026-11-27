//! Renders a [`blueberry_ui::DisplayList`] through `embedded-graphics`.

pub mod framebuffer;
pub mod render;

pub use framebuffer::FrameBuffer;
pub use render::{render, Rgb565Target};
