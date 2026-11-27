//! Integer geometry primitives used by the widget toolkit.
//!
//! All coordinates are in pixels with the origin at the top-left corner of the
//! display. Rectangles use half-open bounds: the right and bottom edges are not
//! part of the rectangle. This keeps hit-testing and tiling unambiguous.

/// A point in display space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    /// The origin, `(0, 0)`.
    pub const ZERO: Self = Self { x: 0, y: 0 };

    /// Creates a point from its coordinates.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Returns a point translated by `(dx, dy)`.
    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
        }
    }
}

/// A width/height pair in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

impl Size {
    /// An empty size.
    pub const ZERO: Self = Self { w: 0, h: 0 };

    /// Creates a size from its dimensions.
    pub const fn new(w: u32, h: u32) -> Self {
        Self { w, h }
    }
}

/// An axis-aligned rectangle in display space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    /// An empty rectangle at the origin.
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    /// Creates a rectangle from its top-left corner and size.
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// Creates a rectangle from a position and size.
    pub const fn from_size(pos: Point, size: Size) -> Self {
        Self {
            x: pos.x,
            y: pos.y,
            w: size.w,
            h: size.h,
        }
    }

    /// Returns `true` when the rectangle has no area.
    pub const fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// The x coordinate just past the right edge.
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.w.min(i32::MAX as u32) as i32)
    }

    /// The y coordinate just past the bottom edge.
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.h.min(i32::MAX as u32) as i32)
    }

    /// The center point of the rectangle.
    pub fn center(&self) -> Point {
        Point::new(
            self.x.saturating_add((self.w / 2) as i32),
            self.y.saturating_add((self.h / 2) as i32),
        )
    }

    /// The size of the rectangle.
    pub const fn size(&self) -> Size {
        Size {
            w: self.w,
            h: self.h,
        }
    }

    /// Returns `true` when `p` lies inside the half-open rectangle.
    pub fn contains(&self, p: Point) -> bool {
        !self.is_empty()
            && p.x >= self.x
            && p.y >= self.y
            && p.x < self.right()
            && p.y < self.bottom()
    }

    /// Returns the overlapping area, or `None` when the rectangles do not
    /// overlap. Touching edges do not count as overlap.
    pub fn intersect(&self, other: Rect) -> Option<Rect> {
        if self.is_empty() || other.is_empty() {
            return None;
        }

        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());

        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(Rect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
        }
    }

    /// Shrinks the rectangle by `amount` pixels on every side.
    ///
    /// A negative amount grows the rectangle. Shrinking past the center
    /// produces an empty rectangle instead of panicking or wrapping.
    pub fn inset(&self, amount: i32) -> Rect {
        let delta = i64::from(amount) * 2;
        let w = (i64::from(self.w) - delta).clamp(0, i64::from(u32::MAX)) as u32;
        let h = (i64::from(self.h) - delta).clamp(0, i64::from(u32::MAX)) as u32;

        Rect {
            x: self.x.saturating_add(amount),
            y: self.y.saturating_add(amount),
            w,
            h,
        }
    }

    /// Returns the rectangle translated by `(dx, dy)`.
    pub fn translate(&self, dx: i32, dy: i32) -> Rect {
        Rect {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
            w: self.w,
            h: self.h,
        }
    }

    /// Places a child of `size` inside this rectangle using the given
    /// horizontal and vertical alignment.
    pub fn place(&self, size: Size, horizontal: Align, vertical: Align) -> Rect {
        place_child(*self, size, horizontal, vertical)
    }
}

/// Alignment along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// Flush with the start (left or top).
    #[default]
    Start,
    /// Centered in the available space.
    Center,
    /// Flush with the end (right or bottom).
    End,
}

impl Align {
    /// The offset of a `child`-sized item inside `parent` pixels.
    ///
    /// The result is negative when the child is larger than the parent, which
    /// callers can treat as overflow.
    pub fn offset(self, parent: u32, child: u32) -> i32 {
        let parent = parent as i64;
        let child = child as i64;

        let value = match self {
            Align::Start => 0,
            Align::Center => (parent - child) / 2,
            Align::End => parent - child,
        };

        value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }
}

/// Places a child of `size` inside `parent`.
pub fn place_child(parent: Rect, size: Size, horizontal: Align, vertical: Align) -> Rect {
    Rect {
        x: parent.x.saturating_add(horizontal.offset(parent.w, size.w)),
        y: parent.y.saturating_add(vertical.offset(parent.h, size.h)),
        w: size.w,
        h: size.h,
    }
}

/// Returns `true` when `point` lies inside the circle described by `center`
/// and `radius`, including its edge.
///
/// This is used to keep touch handling inside the round display's visible
/// area.
pub fn circle_contains(center: Point, radius: u32, point: Point) -> bool {
    let dx = i128::from(point.x) - i128::from(center.x);
    let dy = i128::from(point.y) - i128::from(center.y);
    let r = i128::from(radius);

    dx * dx + dy * dy <= r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_edges_and_contains() {
        let rect = Rect::new(10, 10, 100, 50);
        assert_eq!(rect.right(), 110);
        assert_eq!(rect.bottom(), 60);
        assert_eq!(rect.center(), Point::new(60, 35));
        assert_eq!(rect.size(), Size::new(100, 50));

        assert!(rect.contains(Point::new(10, 10)));
        assert!(rect.contains(Point::new(109, 59)));
        assert!(!rect.contains(Point::new(110, 59)));
        assert!(!rect.contains(Point::new(109, 60)));
        assert!(!rect.contains(Point::new(9, 10)));
    }

    #[test]
    fn empty_rect_contains_nothing() {
        let rect = Rect::new(0, 0, 0, 10);
        assert!(rect.is_empty());
        assert!(!rect.contains(Point::new(0, 0)));
    }

    #[test]
    fn intersect_overlap_and_touch() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(b), Some(Rect::new(5, 5, 5, 5)));

        let touching = Rect::new(10, 0, 10, 10);
        assert_eq!(a.intersect(touching), None);
    }

    #[test]
    fn inset_shrinks_and_grows() {
        let rect = Rect::new(10, 10, 100, 50);
        assert_eq!(rect.inset(2), Rect::new(12, 12, 96, 46));
        assert_eq!(rect.inset(-2), Rect::new(8, 8, 104, 54));
        assert!(rect.inset(100).is_empty());
    }

    #[test]
    fn align_offsets_and_placement() {
        assert_eq!(Align::Start.offset(100, 20), 0);
        assert_eq!(Align::Center.offset(100, 20), 40);
        assert_eq!(Align::End.offset(100, 20), 80);

        let parent = Rect::new(0, 0, 100, 50);
        let child = Size::new(20, 10);
        assert_eq!(
            place_child(parent, child, Align::Center, Align::Center),
            Rect::new(40, 20, 20, 10)
        );
        assert_eq!(
            parent.place(child, Align::End, Align::End),
            Rect::new(80, 40, 20, 10)
        );
    }

    #[test]
    fn circle_contains_includes_edge_only() {
        let center = Point::new(120, 120);
        assert!(circle_contains(center, 120, Point::new(120, 120)));
        assert!(circle_contains(center, 120, Point::new(120, 0)));
        assert!(circle_contains(center, 120, Point::new(240, 120)));
        assert!(!circle_contains(center, 120, Point::new(0, 0)));
        assert!(!circle_contains(center, 120, Point::new(241, 120)));
    }
}
