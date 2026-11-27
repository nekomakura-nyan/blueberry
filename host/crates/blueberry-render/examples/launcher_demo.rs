//! Renders a mock launcher to `target/launcher_demo.ppm`.
//!
//! Run from `firmware/blueberry-os/host`:
//!   cargo run -p blueberry-render --example launcher_demo
//!
//! Open the resulting PPM with any image viewer (IrfanView, GIMP, etc.).

use embedded_graphics::pixelcolor::{Rgb565, RgbColor};
use blueberry_render::{render, FrameBuffer};
use blueberry_ui::{Color, DisplayList, DrawCommand, Point, Rect, Theme};

fn main() {
    let theme = Theme::dark();
    let mut list = DisplayList::new();

    // Background and round bezel.
    list.push(DrawCommand::FillRect {
        rect: Rect::new(0, 0, 240, 240),
        color: theme.background,
    });
    list.push(DrawCommand::FillCircle {
        center: Point::new(120, 120),
        radius: 118,
        color: theme.surface,
    });

    // Title.
    list.push(DrawCommand::Text {
        pos: Point::new(78, 28),
        text: "blueberry-os".to_string(),
        color: theme.text,
        size: 18,
    });

    // Status row.
    list.push(DrawCommand::Text {
        pos: Point::new(52, 58),
        text: "WiFi  BLE  87%".to_string(),
        color: theme.muted,
        size: 8,
    });

    // App tiles.
    let tiles = [
        ("Clock", 32, 86),
        ("Settings", 128, 86),
        ("Files", 32, 146),
        ("Power", 128, 146),
    ];
    for (label, x, y) in tiles {
        list.push(DrawCommand::StrokeRect {
            rect: Rect::new(x, y, 80, 48),
            color: theme.primary,
            width: 1,
        });
        list.push(DrawCommand::Text {
            pos: Point::new(x + 10, y + 18),
            text: label.to_string(),
            color: theme.text,
            size: 8,
        });
    }

    // A progress bar and footer.
    list.push(DrawCommand::FillRect {
        rect: Rect::new(60, 210, 120, 8),
        color: theme.surface,
    });
    list.push(DrawCommand::FillRect {
        rect: Rect::new(60, 210, 72, 8),
        color: theme.primary,
    });
    list.push(DrawCommand::Text {
        pos: Point::new(78, 222),
        text: "booting...".to_string(),
        color: theme.muted,
        size: 8,
    });

    let mut fb = FrameBuffer::new(240, 240);
    fb.clear(Rgb565::BLACK);
    render(&list, &mut fb).expect("render");

    let path = std::path::Path::new("target").join("launcher_demo.ppm");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create target dir");
    }
    write_ppm(&path, &fb);
    println!("wrote {}", path.display());
}

fn write_ppm(path: &std::path::Path, fb: &FrameBuffer) {
    let mut bytes = format!("P6\n{} {}\n255\n", fb.width(), fb.height()).into_bytes();
    for pixel in fb.pixels() {
        let r = ((u32::from((pixel >> 11) & 0x1f) * 255) / 31) as u8;
        let g = ((u32::from((pixel >> 5) & 0x3f) * 255) / 63) as u8;
        let b = ((u32::from(pixel & 0x1f) * 255) / 31) as u8;
        bytes.extend_from_slice(&[r, g, b]);
    }
    std::fs::write(path, bytes).expect("write ppm");
}

// Keep the colour type import used even if the renderer API changes.
#[allow(dead_code)]
fn _colour_roundtrip(color: Color) -> Rgb565 {
    Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3)
}
