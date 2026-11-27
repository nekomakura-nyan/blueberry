//! A flat display list produced by widgets and consumed by the backend.
//!
//! The list intentionally contains primitives that map directly onto
//! `embedded-graphics` shapes. No font data or font metrics live here: the
//! backend owns text rendering and interprets `size` as a scale factor.

use crate::color::Color;
use crate::geometry::{Point, Rect};

/// A single drawing primitive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawCommand {
    /// Fills a rectangle.
    FillRect { rect: Rect, color: Color },
    /// Draws a rectangle outline.
    StrokeRect {
        rect: Rect,
        color: Color,
        width: u32,
    },
    /// Draws a text run at `pos` (top-left of the first glyph).
    Text {
        pos: Point,
        text: String,
        color: Color,
        size: u8,
    },
    /// Draws a straight line.
    Line {
        from: Point,
        to: Point,
        color: Color,
    },
    /// Fills a circle.
    FillCircle {
        center: Point,
        radius: u32,
        color: Color,
    },
    /// Constrains subsequent drawing to a rounded rectangle.
    ///
    /// The backend is expected to keep this clip active until the end of the
    /// list (the toolkit currently emits at most one, at the start).
    RoundClip { rect: Rect, radius: u32 },
}

/// An ordered list of drawing primitives.
///
/// Later commands paint over earlier ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayList {
    commands: Vec<DrawCommand>,
}

impl DisplayList {
    /// Creates an empty display list.
    pub fn new() -> Self {
        Self {
            commands: Vec::new(),
        }
    }

    /// Appends a command.
    pub fn push(&mut self, command: DrawCommand) {
        self.commands.push(command);
    }

    /// Removes every command.
    pub fn clear(&mut self) {
        self.commands.clear();
    }

    /// The commands in paint order.
    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    /// The number of commands.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Returns `true` when no commands have been pushed.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::new(0, 0, 10, 10)
    }

    #[test]
    fn commands_keep_push_order() {
        let mut list = DisplayList::new();
        assert!(list.is_empty());

        list.push(DrawCommand::FillRect {
            rect: rect(),
            color: Color::BLACK,
        });
        list.push(DrawCommand::Line {
            from: Point::ZERO,
            to: Point::new(10, 10),
            color: Color::WHITE,
        });

        assert_eq!(list.len(), 2);
        assert!(matches!(list.commands()[0], DrawCommand::FillRect { .. }));
        assert!(matches!(list.commands()[1], DrawCommand::Line { .. }));
    }

    #[test]
    fn clear_removes_everything() {
        let mut list = DisplayList::new();
        list.push(DrawCommand::FillRect {
            rect: rect(),
            color: Color::BLACK,
        });
        list.clear();
        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
    }
}
