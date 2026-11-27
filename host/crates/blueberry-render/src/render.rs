use embedded_graphics::mono_font::ascii::{FONT_10X20, FONT_6X10, FONT_9X15};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    Circle, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle,
};
use embedded_graphics::text::{Baseline, Text};
use blueberry_ui::{Color, DisplayList, DrawCommand, Rect};

/// A `DrawTarget` alias to keep the renderer signature readable.
pub trait Rgb565Target: DrawTarget<Color = Rgb565> {}

impl<T> Rgb565Target for T where T: DrawTarget<Color = Rgb565> {}

/// Renders every command in `list` into `target`.
///
/// `RoundClip` is a no-op: the Round Display is physically circular, and the
/// UI toolkit already rejects touches outside the safe area. A software mask
/// can be added when rectangular panels are supported.
pub fn render<T>(list: &DisplayList, target: &mut T) -> Result<(), T::Error>
where
    T: DrawTarget<Color = Rgb565>,
{
    for command in list.commands() {
        match command {
            DrawCommand::FillRect { rect, color } => {
                let style = PrimitiveStyle::with_fill(rgb565(*color));
                rectangle(*rect).into_styled(style).draw(target)?;
            }
            DrawCommand::StrokeRect { rect, color, width } => {
                let style = PrimitiveStyleBuilder::new()
                    .stroke_color(rgb565(*color))
                    .stroke_width(*width)
                    .build();
                rectangle(*rect).into_styled(style).draw(target)?;
            }
            DrawCommand::Text {
                pos,
                text,
                color,
                size,
            } => {
                let color = rgb565(*color);
                let text = Text::with_baseline(
                    text,
                    embedded_graphics::geometry::Point::new(pos.x, pos.y),
                    text_style(*size, color),
                    Baseline::Top,
                );
                text.draw(target)?;
            }
            DrawCommand::Line { from, to, color } => {
                let style = PrimitiveStyle::with_stroke(rgb565(*color), 1);
                Line::new(
                    embedded_graphics::geometry::Point::new(from.x, from.y),
                    embedded_graphics::geometry::Point::new(to.x, to.y),
                )
                .into_styled(style)
                .draw(target)?;
            }
            DrawCommand::FillCircle {
                center,
                radius,
                color,
            } => {
                let style = PrimitiveStyle::with_fill(rgb565(*color));
                let diameter = radius.saturating_mul(2);
                Circle::new(
                    embedded_graphics::geometry::Point::new(
                        center.x.saturating_sub(*radius as i32),
                        center.y.saturating_sub(*radius as i32),
                    ),
                    diameter,
                )
                .into_styled(style)
                .draw(target)?;
            }
            DrawCommand::RoundClip { .. } => {
                // Physical round panel: nothing to clip in software.
            }
        }
    }
    Ok(())
}

fn rectangle(rect: Rect) -> Rectangle {
    Rectangle::new(
        embedded_graphics::geometry::Point::new(rect.x, rect.y),
        embedded_graphics::geometry::Size::new(rect.w, rect.h),
    )
}

fn text_style(
    size: u8,
    color: Rgb565,
) -> embedded_graphics::mono_font::MonoTextStyle<'static, Rgb565> {
    match size {
        0..=9 => embedded_graphics::mono_font::MonoTextStyle::new(&FONT_6X10, color),
        10..=15 => embedded_graphics::mono_font::MonoTextStyle::new(&FONT_9X15, color),
        _ => embedded_graphics::mono_font::MonoTextStyle::new(&FONT_10X20, color),
    }
}

fn rgb565(color: Color) -> Rgb565 {
    Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_graphics::draw_target::DrawTarget;
    use embedded_graphics::geometry::{OriginDimensions, Size};
    use embedded_graphics::pixelcolor::IntoStorage;
    use embedded_graphics::Pixel;
    use std::collections::BTreeSet;

    struct RecordingTarget {
        pixels: BTreeSet<(i32, i32, u16)>,
    }

    impl RecordingTarget {
        fn new() -> Self {
            Self {
                pixels: BTreeSet::new(),
            }
        }

        fn has(&self, x: i32, y: i32) -> bool {
            self.pixels.iter().any(|(px, py, _)| *px == x && *py == y)
        }

        fn color_at(&self, x: i32, y: i32) -> Option<u16> {
            self.pixels
                .iter()
                .find(|(px, py, _)| *px == x && *py == y)
                .map(|(_, _, color)| *color)
        }
    }

    impl DrawTarget for RecordingTarget {
        type Color = Rgb565;
        type Error = core::convert::Infallible;

        fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
        where
            I: IntoIterator<Item = Pixel<Self::Color>>,
        {
            for Pixel(point, color) in pixels {
                self.pixels.insert((point.x, point.y, color.into_storage()));
            }
            Ok(())
        }
    }

    impl OriginDimensions for RecordingTarget {
        fn size(&self) -> Size {
            Size::new(240, 240)
        }
    }

    #[test]
    fn renders_filled_rectangle() {
        let mut list = DisplayList::new();
        list.push(DrawCommand::FillRect {
            rect: Rect::new(10, 10, 4, 3),
            color: Color::rgb(255, 0, 0),
        });
        let mut target = RecordingTarget::new();
        render(&list, &mut target).unwrap();
        assert!(target.has(10, 10));
        assert!(target.has(13, 12));
        assert!(!target.has(14, 12));
        assert_eq!(target.color_at(10, 10), Some(Rgb565::RED.into_storage()));
    }

    #[test]
    fn renders_circle_and_line() {
        let mut list = DisplayList::new();
        list.push(DrawCommand::FillCircle {
            center: blueberry_ui::Point::new(120, 120),
            radius: 3,
            color: Color::rgb(0, 255, 0),
        });
        list.push(DrawCommand::Line {
            from: blueberry_ui::Point::new(0, 0),
            to: blueberry_ui::Point::new(5, 0),
            color: Color::rgb(0, 0, 255),
        });
        let mut target = RecordingTarget::new();
        render(&list, &mut target).unwrap();
        assert!(target.has(120, 120));
        assert!(target.has(0, 0));
        assert!(target.has(5, 0));
    }

    #[test]
    fn renders_text() {
        let mut list = DisplayList::new();
        list.push(DrawCommand::Text {
            pos: blueberry_ui::Point::new(10, 20),
            text: "Hi".to_string(),
            color: Color::WHITE,
            size: 10,
        });
        let mut target = RecordingTarget::new();
        render(&list, &mut target).unwrap();
        assert!(!target.pixels.is_empty());
    }
}
