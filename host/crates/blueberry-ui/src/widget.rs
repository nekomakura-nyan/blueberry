//! Retained-mode widgets, touch handling, and screen composition.
//!
//! # Touch model
//!
//! The backend normally delivers a completed tap: it samples the touch panel
//! until release and then calls [`Widget::on_touch`] with the release point.
//! Under that model `on_touch` is a release event.
//!
//! Backends that need press feedback can drive [`Button`] explicitly with
//! [`Button::on_press`] and [`Button::on_release`]. A button emits [`Event::Tap`]
//! only when the release lands inside its bounds.
//!
//! There is no clock in this crate, so long presses are not time-based. The
//! backend detects the duration and calls [`Widget::on_long_press`] (or
//! [`Screen::on_long_press`]), which defaults to doing nothing.

use crate::color::{Color, Theme};
use crate::display_list::{DisplayList, DrawCommand};
use crate::geometry::{circle_contains, Point, Rect};

/// An event produced by a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A completed tap (press and release inside the widget).
    Tap,
    /// A press held long enough for the backend to classify it as a long
    /// press. The duration is measured by the backend, not the toolkit.
    LongPress,
    /// The user asked to go back.
    Back,
    /// A value changed, for example a selected list index.
    ValueChanged(i32),
}

/// A drawable, touchable element.
pub trait Widget {
    /// Assigns the available area to the widget.
    fn layout(&mut self, bounds: Rect);

    /// Appends drawing commands for the widget's current state.
    fn draw(&self, list: &mut DisplayList);

    /// Handles a completed tap at `p`, returning an event if one was produced.
    fn on_touch(&mut self, p: Point) -> Option<Event>;

    /// Handles a backend-detected long press at `p`.
    ///
    /// The default implementation ignores long presses.
    fn on_long_press(&mut self, _p: Point) -> Option<Event> {
        None
    }

    /// The widget's current area.
    fn bounds(&self) -> Rect;
}

/// Returns an approximate centered text position for a monospaced-ish font.
///
/// This is only guidance for backends; exact metrics belong to the renderer.
fn centered_text_pos(bounds: Rect, text: &str, size: u8) -> Point {
    let scale = i32::from(size.max(1));
    let width = (text.chars().count() as i32)
        .saturating_mul(scale)
        .saturating_mul(6);

    Point::new(
        bounds.center().x.saturating_sub(width / 2),
        bounds.center().y.saturating_sub(scale / 2),
    )
}

/// A single-line text label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    text: String,
    bounds: Rect,
    color: Color,
    size: u8,
}

impl Label {
    /// Creates a label using the default theme's text color.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bounds: Rect::EMPTY,
            color: Theme::dark().text,
            size: 2,
        }
    }

    /// Sets the text color.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets the text scale factor.
    pub fn with_size(mut self, size: u8) -> Self {
        self.size = size;
        self
    }

    /// The current text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the text.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }
}

impl Widget for Label {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn draw(&self, list: &mut DisplayList) {
        let pos = Point::new(
            self.bounds.x,
            self.bounds
                .center()
                .y
                .saturating_sub(i32::from(self.size) / 2),
        );

        list.push(DrawCommand::Text {
            pos,
            text: self.text.clone(),
            color: self.color,
            size: self.size,
        });
    }

    fn on_touch(&mut self, _p: Point) -> Option<Event> {
        None
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A rectangular push button.
///
/// A tap is produced only when the release point is inside the button. Use
/// [`Button::on_press`] and [`Button::on_release`] when the backend has access
/// to separate press and release events; otherwise call [`Widget::on_touch`]
/// once per completed tap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    label: String,
    bounds: Rect,
    background: Color,
    text_color: Color,
    text_size: u8,
    pressed: bool,
}

impl Button {
    /// Creates a button using the theme's primary color.
    pub fn new(label: impl Into<String>) -> Self {
        let theme = Theme::dark();
        Self {
            label: label.into(),
            bounds: Rect::EMPTY,
            background: theme.primary,
            text_color: theme.background,
            text_size: 2,
            pressed: false,
        }
    }

    /// Sets the fill and text colors.
    pub fn with_colors(mut self, background: Color, text: Color) -> Self {
        self.background = background;
        self.text_color = text;
        self
    }

    /// Sets the text scale factor.
    pub fn with_size(mut self, size: u8) -> Self {
        self.text_size = size;
        self
    }

    /// The button label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Replaces the label.
    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }

    /// Returns `true` while a press is armed.
    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Arms the button if the press starts inside. Returns nothing: the tap is
    /// decided on release.
    pub fn on_press(&mut self, p: Point) -> Option<Event> {
        self.pressed = self.bounds.contains(p);
        None
    }

    /// Completes a press, emitting [`Event::Tap`] only when the press started
    /// inside and the release is also inside.
    pub fn on_release(&mut self, p: Point) -> Option<Event> {
        let was_pressed = self.pressed;
        self.pressed = false;

        if was_pressed && self.bounds.contains(p) {
            Some(Event::Tap)
        } else {
            None
        }
    }
}

impl Widget for Button {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
        self.pressed = false;
    }

    fn draw(&self, list: &mut DisplayList) {
        let background = if self.pressed {
            self.background.inset_brightness(-24)
        } else {
            self.background
        };

        list.push(DrawCommand::FillRect {
            rect: self.bounds,
            color: background,
        });
        list.push(DrawCommand::StrokeRect {
            rect: self.bounds,
            color: Theme::dark().muted,
            width: 1,
        });
        list.push(DrawCommand::Text {
            pos: centered_text_pos(self.bounds, &self.label, self.text_size),
            text: self.label.clone(),
            color: self.text_color,
            size: self.text_size,
        });
    }

    fn on_touch(&mut self, p: Point) -> Option<Event> {
        if self.bounds.contains(p) {
            Some(Event::Tap)
        } else {
            None
        }
    }

    fn on_long_press(&mut self, p: Point) -> Option<Event> {
        if self.bounds.contains(p) {
            Some(Event::LongPress)
        } else {
            None
        }
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// Convenience brightness adjustment for pressed states.
trait Brightness {
    fn inset_brightness(self, delta: i16) -> Color;
}

impl Brightness for Color {
    fn inset_brightness(self, delta: i16) -> Color {
        fn channel(value: u8, delta: i16) -> u8 {
            (i16::from(value) + delta).clamp(0, 255) as u8
        }

        Color::rgb(
            channel(self.r, delta),
            channel(self.g, delta),
            channel(self.b, delta),
        )
    }
}

/// A vertical, selectable list.
///
/// Selection and scrolling are both optional: a list starts with no selection
/// and a scroll offset of zero. Tapping a visible row selects it and emits
/// [`Event::ValueChanged`] with the row index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    items: Vec<String>,
    bounds: Rect,
    selected: Option<usize>,
    scroll_offset: i32,
    item_height: u32,
    background: Color,
    text_color: Color,
    selected_background: Color,
    selected_text_color: Color,
}

impl List {
    /// Creates an empty list with the default theme.
    pub fn new<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let theme = Theme::dark();
        Self {
            items: items.into_iter().map(Into::into).collect(),
            bounds: Rect::EMPTY,
            selected: None,
            scroll_offset: 0,
            item_height: 32,
            background: theme.surface,
            text_color: theme.text,
            selected_background: theme.primary,
            selected_text_color: theme.background,
        }
    }

    /// Sets the height of each row in pixels.
    pub fn with_item_height(mut self, height: u32) -> Self {
        self.item_height = height;
        self
    }

    /// Sets the row background and text colors.
    pub fn with_colors(mut self, background: Color, text: Color) -> Self {
        self.background = background;
        self.text_color = text;
        self
    }

    /// Sets the selected row colors.
    pub fn with_selection_colors(mut self, background: Color, text: Color) -> Self {
        self.selected_background = background;
        self.selected_text_color = text;
        self
    }

    /// The rows.
    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` when the list has no rows.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The selected row index, if any.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Selects a row if the index is valid. Returns `true` on success.
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }

    /// The vertical scroll offset in pixels.
    pub fn scroll_offset(&self) -> i32 {
        self.scroll_offset
    }

    /// Sets the scroll offset. Negative offsets are clamped to zero.
    pub fn set_scroll_offset(&mut self, offset: i32) {
        self.scroll_offset = offset.max(0);
    }

    /// Adjusts the scroll offset by `delta`, clamping at zero.
    pub fn scroll_by(&mut self, delta: i32) {
        self.set_scroll_offset(self.scroll_offset.saturating_add(delta));
    }

    /// The height of one row.
    pub fn item_height(&self) -> u32 {
        self.item_height
    }

    /// The rectangle occupied by a row, whether or not it is visible.
    pub fn item_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.items.len() {
            return None;
        }

        let offset = index
            .saturating_mul(self.item_height as usize)
            .min(i32::MAX as usize) as i32;

        Some(Rect::new(
            self.bounds.x,
            self.bounds
                .y
                .saturating_add(offset)
                .saturating_sub(self.scroll_offset),
            self.bounds.w,
            self.item_height,
        ))
    }

    /// The row index at `p`, if a row is visible there.
    pub fn item_at(&self, p: Point) -> Option<usize> {
        if self.item_height == 0 || !self.bounds.contains(p) {
            return None;
        }

        let local =
            p.y.saturating_sub(self.bounds.y)
                .saturating_add(self.scroll_offset);

        if local < 0 {
            return None;
        }

        let index = local as u32 / self.item_height;
        if (index as usize) < self.items.len() {
            Some(index as usize)
        } else {
            None
        }
    }
}

impl Widget for List {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn draw(&self, list: &mut DisplayList) {
        list.push(DrawCommand::FillRect {
            rect: self.bounds,
            color: self.background,
        });

        for (index, item) in self.items.iter().enumerate() {
            let Some(rect) = self.item_rect(index) else {
                continue;
            };

            if self.bounds.intersect(rect).is_none() {
                continue;
            }

            let is_selected = self.selected == Some(index);
            if is_selected {
                list.push(DrawCommand::FillRect {
                    rect,
                    color: self.selected_background,
                });
            }

            let color = if is_selected {
                self.selected_text_color
            } else {
                self.text_color
            };

            let pos = Point::new(
                rect.x.saturating_add(8),
                rect.y.saturating_add((rect.h as i32 - 2) / 2),
            );

            list.push(DrawCommand::Text {
                pos,
                text: item.clone(),
                color,
                size: 2,
            });
        }
    }

    fn on_touch(&mut self, p: Point) -> Option<Event> {
        let index = self.item_at(p)?;
        self.selected = Some(index);
        Some(Event::ValueChanged(index as i32))
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A small set of built-in text glyphs for icon buttons.
///
/// The crate carries no font data, so each glyph maps to a short ASCII string
/// the backend can render. A custom font may reinterpret them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconGlyph {
    Menu,
    Back,
    Home,
    Settings,
    Wifi,
    Battery,
    Check,
    Close,
    Warning,
    Play,
    Pause,
}

impl IconGlyph {
    /// The text used to draw this glyph.
    pub const fn as_str(self) -> &'static str {
        match self {
            IconGlyph::Menu => "=",
            IconGlyph::Back => "<",
            IconGlyph::Home => "H",
            IconGlyph::Settings => "S",
            IconGlyph::Wifi => "~",
            IconGlyph::Battery => "B",
            IconGlyph::Check => "v",
            IconGlyph::Close => "x",
            IconGlyph::Warning => "!",
            IconGlyph::Play => ">",
            IconGlyph::Pause => "||",
        }
    }
}

/// A single glyph icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    glyph: IconGlyph,
    bounds: Rect,
    color: Color,
    size: u8,
}

impl Icon {
    /// Creates an icon using the default theme's text color.
    pub fn new(glyph: IconGlyph) -> Self {
        Self {
            glyph,
            bounds: Rect::EMPTY,
            color: Theme::dark().text,
            size: 2,
        }
    }

    /// Sets the glyph color.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets the glyph scale factor.
    pub fn with_size(mut self, size: u8) -> Self {
        self.size = size;
        self
    }

    /// The current glyph.
    pub fn glyph(&self) -> IconGlyph {
        self.glyph
    }

    /// Replaces the glyph.
    pub fn set_glyph(&mut self, glyph: IconGlyph) {
        self.glyph = glyph;
    }
}

impl Widget for Icon {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn draw(&self, list: &mut DisplayList) {
        list.push(DrawCommand::Text {
            pos: centered_text_pos(self.bounds, self.glyph.as_str(), self.size),
            text: self.glyph.as_str().to_string(),
            color: self.color,
            size: self.size,
        });
    }

    fn on_touch(&mut self, _p: Point) -> Option<Event> {
        None
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A transient message box with a time-to-live counter in ticks.
///
/// The toolkit has no clock; the owner of the toast calls [`Toast::tick`] at
/// whatever cadence it likes. Tapping the toast dismisses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    message: String,
    bounds: Rect,
    ttl: u32,
    background: Color,
    text_color: Color,
    text_size: u8,
}

impl Toast {
    /// Creates a toast that lives for `ttl` ticks.
    pub fn new(message: impl Into<String>, ttl: u32) -> Self {
        let theme = Theme::dark();
        Self {
            message: message.into(),
            bounds: Rect::EMPTY,
            ttl,
            background: theme.surface,
            text_color: theme.text,
            text_size: 2,
        }
    }

    /// Sets the background and text colors.
    pub fn with_colors(mut self, background: Color, text: Color) -> Self {
        self.background = background;
        self.text_color = text;
        self
    }

    /// Sets the text scale factor.
    pub fn with_size(mut self, size: u8) -> Self {
        self.text_size = size;
        self
    }

    /// The message text.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Remaining ticks.
    pub fn ttl(&self) -> u32 {
        self.ttl
    }

    /// Returns `true` when the toast should no longer be shown.
    pub fn is_expired(&self) -> bool {
        self.ttl == 0
    }

    /// Advances the toast by one tick, saturating at zero.
    pub fn tick(&mut self) {
        self.ttl = self.ttl.saturating_sub(1);
    }

    /// Hides the toast immediately.
    pub fn dismiss(&mut self) {
        self.ttl = 0;
    }
}

impl Widget for Toast {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn draw(&self, list: &mut DisplayList) {
        if self.is_expired() {
            return;
        }

        list.push(DrawCommand::FillRect {
            rect: self.bounds,
            color: self.background,
        });
        list.push(DrawCommand::StrokeRect {
            rect: self.bounds,
            color: Theme::dark().muted,
            width: 1,
        });
        list.push(DrawCommand::Text {
            pos: centered_text_pos(self.bounds, &self.message, self.text_size),
            text: self.message.clone(),
            color: self.text_color,
            size: self.text_size,
        });
    }

    fn on_touch(&mut self, p: Point) -> Option<Event> {
        if self.bounds.contains(p) {
            self.dismiss();
            Some(Event::Tap)
        } else {
            None
        }
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A horizontal progress bar with a value from 0 to 100.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    bounds: Rect,
    value: u32,
    track: Color,
    fill: Color,
}

impl Progress {
    /// Creates a progress bar, clamping `value` to 0..=100.
    pub fn new(value: u32) -> Self {
        let theme = Theme::dark();
        Self {
            bounds: Rect::EMPTY,
            value: value.min(100),
            track: theme.surface,
            fill: theme.primary,
        }
    }

    /// Sets the track and fill colors.
    pub fn with_colors(mut self, track: Color, fill: Color) -> Self {
        self.track = track;
        self.fill = fill;
        self
    }

    /// The current value in 0..=100.
    pub fn value(&self) -> u32 {
        self.value
    }

    /// Sets the value, clamping it to 0..=100.
    pub fn set_value(&mut self, value: u32) {
        self.value = value.min(100);
    }
}

impl Widget for Progress {
    fn layout(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn draw(&self, list: &mut DisplayList) {
        list.push(DrawCommand::FillRect {
            rect: self.bounds,
            color: self.track,
        });

        if self.value == 0 {
            return;
        }

        let width = (u64::from(self.bounds.w) * u64::from(self.value) / 100) as u32;
        list.push(DrawCommand::FillRect {
            rect: Rect::new(self.bounds.x, self.bounds.y, width, self.bounds.h),
            color: self.fill,
        });
    }

    fn on_touch(&mut self, _p: Point) -> Option<Event> {
        None
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A root container that owns widgets, lays them out, and dispatches touches.
///
/// Widgets are stored in paint order; the last widget is topmost. Hit-testing
/// visits widgets from topmost to bottom-most and stops at the first widget
/// whose bounds contain the point, even if that widget returns no event.
///
/// When round clipping is enabled, touches outside the circular safe area are
/// rejected before any widget sees them, and a [`DrawCommand::RoundClip`] is
/// emitted before the widget draw commands.
pub struct Screen {
    bounds: Rect,
    widgets: Vec<Box<dyn Widget>>,
    round_clip: bool,
    clip_radius: u32,
}

impl Screen {
    /// Creates an empty screen covering `bounds`.
    pub fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            widgets: Vec::new(),
            round_clip: false,
            clip_radius: bounds.w.min(bounds.h) / 2,
        }
    }

    /// Enables circular clipping using the largest radius that fits the screen.
    pub fn with_round_clip(mut self) -> Self {
        self.round_clip = true;
        self.clip_radius = self.bounds.w.min(self.bounds.h) / 2;
        self
    }

    /// Enables circular clipping with an explicit radius.
    pub fn with_clip_radius(mut self, radius: u32) -> Self {
        self.round_clip = true;
        self.clip_radius = radius;
        self
    }

    /// Adds a widget on top of the existing stack.
    pub fn add<W: Widget + 'static>(&mut self, widget: W) {
        self.widgets.push(Box::new(widget));
    }

    /// Adds a boxed widget on top of the existing stack.
    pub fn add_boxed(&mut self, widget: Box<dyn Widget>) {
        self.widgets.push(widget);
    }

    /// Removes every widget.
    pub fn clear(&mut self) {
        self.widgets.clear();
    }

    /// The widgets in paint order, bottom first.
    pub fn widgets(&self) -> &[Box<dyn Widget>] {
        &self.widgets
    }

    /// The screen area.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Turns circular safe-area clipping on or off.
    pub fn set_round_clip(&mut self, enabled: bool) {
        self.round_clip = enabled;
    }

    /// Returns `true` when circular clipping is enabled.
    pub fn round_clip(&self) -> bool {
        self.round_clip
    }

    /// The radius used for circular clipping.
    pub fn clip_radius(&self) -> u32 {
        self.clip_radius
    }

    /// Lays every widget out over the full screen area.
    pub fn layout(&mut self) {
        for widget in &mut self.widgets {
            widget.layout(self.bounds);
        }
    }

    /// Draws the screen into `list`.
    pub fn draw(&self, list: &mut DisplayList) {
        if self.round_clip {
            list.push(DrawCommand::RoundClip {
                rect: self.bounds,
                radius: self.clip_radius,
            });
        }

        for widget in &self.widgets {
            widget.draw(list);
        }
    }

    /// Returns `true` when `p` is inside the screen and, if enabled, inside
    /// the circular safe area.
    pub fn accepts(&self, p: Point) -> bool {
        if !self.bounds.contains(p) {
            return false;
        }

        if !self.round_clip {
            return true;
        }

        circle_contains(self.bounds.center(), self.clip_radius, p)
    }

    /// The topmost widget containing `p`, if any.
    pub fn hit_test(&self, p: Point) -> Option<usize> {
        if !self.accepts(p) {
            return None;
        }

        self.widgets
            .iter()
            .enumerate()
            .rev()
            .find(|(_, widget)| widget.bounds().contains(p))
            .map(|(index, _)| index)
    }

    /// Dispatches a completed tap to the topmost widget at `p`.
    pub fn on_touch(&mut self, p: Point) -> Option<Event> {
        let index = self.hit_test(p)?;
        self.widgets
            .get_mut(index)
            .and_then(|widget| widget.on_touch(p))
    }

    /// Dispatches a backend-detected long press to the topmost widget at `p`.
    pub fn on_long_press(&mut self, p: Point) -> Option<Event> {
        let index = self.hit_test(p)?;
        self.widgets
            .get_mut(index)
            .and_then(|widget| widget.on_long_press(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn label_layout_and_draw() {
        let mut label = Label::new("hello");
        label.layout(Rect::new(0, 0, 100, 20));

        assert_eq!(label.bounds(), Rect::new(0, 0, 100, 20));

        let mut list = DisplayList::new();
        label.draw(&mut list);
        assert_eq!(list.len(), 1);
        match &list.commands()[0] {
            DrawCommand::Text { text, size, .. } => {
                assert_eq!(text, "hello");
                assert_eq!(*size, 2);
            }
            other => panic!("expected text, got {other:?}"),
        }
    }

    #[test]
    fn button_tap_requires_inside_point() {
        let mut button = Button::new("OK");
        button.layout(Rect::new(10, 10, 80, 30));

        assert_eq!(button.on_touch(Point::new(20, 20)), Some(Event::Tap));
        assert_eq!(button.on_touch(Point::new(200, 200)), None);
    }

    #[test]
    fn button_release_must_be_inside() {
        let mut button = Button::new("OK");
        button.layout(Rect::new(10, 10, 80, 30));

        assert_eq!(button.on_press(Point::new(20, 20)), None);
        assert!(button.is_pressed());
        assert_eq!(button.on_release(Point::new(90, 40)), None);
        assert!(!button.is_pressed());

        assert_eq!(button.on_press(Point::new(20, 20)), None);
        assert_eq!(button.on_release(Point::new(30, 30)), Some(Event::Tap));
    }

    #[test]
    fn button_release_without_press_does_nothing() {
        let mut button = Button::new("OK");
        button.layout(Rect::new(10, 10, 80, 30));

        assert_eq!(button.on_release(Point::new(20, 20)), None);
        assert_eq!(
            button.on_long_press(Point::new(20, 20)),
            Some(Event::LongPress)
        );
        assert_eq!(button.on_long_press(Point::new(1, 1)), None);
    }

    #[test]
    fn list_selection_and_bounds() {
        let mut list = List::new(["one", "two", "three"]).with_item_height(30);
        list.layout(Rect::new(0, 0, 100, 90));

        assert_eq!(list.selected(), None);
        assert_eq!(
            list.on_touch(Point::new(10, 35)),
            Some(Event::ValueChanged(1))
        );
        assert_eq!(list.selected(), Some(1));

        assert_eq!(
            list.on_touch(Point::new(10, 5)),
            Some(Event::ValueChanged(0))
        );
        assert_eq!(list.on_touch(Point::new(200, 5)), None);
        assert_eq!(list.on_touch(Point::new(10, 200)), None);
    }

    #[test]
    fn list_scroll_changes_hit_index() {
        let mut list = List::new(["a", "b", "c"]).with_item_height(20);
        list.layout(Rect::new(0, 0, 100, 60));

        assert_eq!(list.item_at(Point::new(5, 5)), Some(0));
        list.set_scroll_offset(20);
        assert_eq!(list.item_at(Point::new(5, 5)), Some(1));
        assert_eq!(list.scroll_offset(), 20);

        list.scroll_by(-100);
        assert_eq!(list.scroll_offset(), 0);
    }

    #[test]
    fn list_select_rejects_out_of_range() {
        let mut list = List::new(["a"]);
        assert!(list.select(0));
        assert!(!list.select(1));
        assert_eq!(list.selected(), Some(0));
    }

    #[test]
    fn progress_clamps_and_draws_partial_fill() {
        let mut progress = Progress::new(50);
        progress.layout(Rect::new(0, 0, 100, 10));

        let mut list = DisplayList::new();
        progress.draw(&mut list);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list.commands()[1],
            DrawCommand::FillRect {
                rect: Rect::new(0, 0, 50, 10),
                color: Theme::dark().primary,
            }
        );

        progress.set_value(200);
        assert_eq!(progress.value(), 100);
    }

    #[test]
    fn toast_ticks_and_expires() {
        let mut toast = Toast::new("saved", 2);
        toast.layout(Rect::new(0, 0, 100, 30));
        assert!(!toast.is_expired());

        let mut list = DisplayList::new();
        toast.draw(&mut list);
        assert_eq!(list.len(), 3);

        toast.tick();
        toast.tick();
        assert!(toast.is_expired());

        let mut list = DisplayList::new();
        toast.draw(&mut list);
        assert!(list.is_empty());
    }

    #[test]
    fn toast_tap_dismisses() {
        let mut toast = Toast::new("saved", 5);
        toast.layout(Rect::new(0, 0, 100, 30));
        assert_eq!(toast.on_touch(Point::new(10, 10)), Some(Event::Tap));
        assert!(toast.is_expired());
    }

    #[test]
    fn icon_maps_to_text_glyph() {
        let mut icon = Icon::new(IconGlyph::Back);
        icon.layout(Rect::new(0, 0, 20, 20));
        assert_eq!(icon.glyph().as_str(), "<");

        let mut list = DisplayList::new();
        icon.draw(&mut list);
        match &list.commands()[0] {
            DrawCommand::Text { text, .. } => assert_eq!(text, "<"),
            other => panic!("expected text, got {other:?}"),
        }
    }

    /// Test widget that records which instance received a touch.
    struct Probe {
        id: usize,
        bounds: Rect,
        hits: Rc<RefCell<Vec<usize>>>,
    }

    impl Widget for Probe {
        fn layout(&mut self, _bounds: Rect) {
            // Keep the explicit bounds so overlapping screen tests are stable.
        }

        fn draw(&self, _list: &mut DisplayList) {}

        fn on_touch(&mut self, _p: Point) -> Option<Event> {
            self.hits.borrow_mut().push(self.id);
            Some(Event::Tap)
        }

        fn bounds(&self) -> Rect {
            self.bounds
        }
    }

    #[test]
    fn screen_dispatches_to_topmost_widget() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let bounds = Rect::new(0, 0, 50, 50);

        let mut screen = Screen::new(Rect::new(0, 0, 240, 240));
        screen.add(Probe {
            id: 0,
            bounds,
            hits: Rc::clone(&hits),
        });
        screen.add(Probe {
            id: 1,
            bounds,
            hits: Rc::clone(&hits),
        });

        assert_eq!(screen.hit_test(Point::new(10, 10)), Some(1));
        assert_eq!(screen.on_touch(Point::new(10, 10)), Some(Event::Tap));
        assert_eq!(*hits.borrow(), vec![1]);
    }

    #[test]
    fn screen_hit_test_rejects_outside_bounds() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let mut screen = Screen::new(Rect::new(0, 0, 100, 100));
        screen.add(Probe {
            id: 0,
            bounds: Rect::new(0, 0, 100, 100),
            hits: Rc::clone(&hits),
        });

        assert_eq!(screen.hit_test(Point::new(-1, 10)), None);
        assert_eq!(screen.on_touch(Point::new(200, 10)), None);
        assert!(hits.borrow().is_empty());
    }

    #[test]
    fn screen_round_clip_rejects_corners() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let mut screen = Screen::new(Rect::new(0, 0, 240, 240)).with_round_clip();
        screen.add(Probe {
            id: 0,
            bounds: Rect::new(0, 0, 240, 240),
            hits: Rc::clone(&hits),
        });

        assert_eq!(screen.hit_test(Point::new(5, 5)), None);
        assert_eq!(screen.on_touch(Point::new(5, 5)), None);
        assert!(hits.borrow().is_empty());

        assert_eq!(screen.hit_test(Point::new(120, 120)), Some(0));
        assert_eq!(screen.on_touch(Point::new(120, 120)), Some(Event::Tap));
        assert_eq!(*hits.borrow(), vec![0]);
    }

    #[test]
    fn screen_emits_round_clip_before_widgets() {
        let mut list_widget = List::new(["a"]);
        list_widget.layout(Rect::new(0, 0, 240, 240));

        let mut screen = Screen::new(Rect::new(0, 0, 240, 240)).with_round_clip();
        screen.add(list_widget);

        let mut list = DisplayList::new();
        screen.draw(&mut list);

        assert!(matches!(
            list.commands()[0],
            DrawCommand::RoundClip { radius: 120, .. }
        ));
        assert!(list.len() > 1);
    }
}
