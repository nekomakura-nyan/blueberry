//! Minimal retained-mode widget toolkit for blueberry-os.
//!
//! The toolkit is platform-agnostic: it produces a [`DisplayList`] that the
//! ESP32 backend renders through `embedded-graphics`. Hit-testing and layout
//! are pure functions so they can be tested on the host with stable Rust and
//! no external dependencies.
//!
//! # Example
//!
//! ```
//! use blueberry_ui::{
//!     Button, DisplayList, Event, Label, Point, Rect, Screen, Widget,
//! };
//!
//! let mut screen = Screen::new(Rect::new(0, 0, 240, 240)).with_round_clip();
//! let mut title = Label::new("blueberry-os");
//! title.layout(Rect::new(20, 20, 200, 24));
//! screen.add(title);
//! screen.add(Button::new("OK"));
//! screen.layout();
//!
//! let mut list = DisplayList::new();
//! screen.draw(&mut list);
//! assert!(!list.is_empty());
//!
//! // A tap on the center reaches the button (the topmost widget).
//! assert_eq!(screen.on_touch(Point::new(120, 120)), Some(Event::Tap));
//!
//! // Points in the round display's corners are rejected.
//! assert_eq!(screen.on_touch(Point::new(2, 2)), None);
//! ```

pub mod color;
pub mod display_list;
pub mod geometry;
pub mod widget;

pub use color::{Color, Theme};
pub use display_list::{DisplayList, DrawCommand};
pub use geometry::{circle_contains, place_child, Align, Point, Rect, Size};
pub use widget::{Button, Event, Icon, IconGlyph, Label, List, Progress, Screen, Toast, Widget};
