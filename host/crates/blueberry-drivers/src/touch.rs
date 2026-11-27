//! CHSC6X capacitive touch sample decoding.
//!
//! The raw I2C read is platform-specific; this module owns the byte layout,
//! coordinate transform and clamping so it can be tested on the host.

use blueberry_ui::Point;

/// Coordinate transform applied to raw touch samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchTransform {
    pub width: u16,
    pub height: u16,
    pub swap_xy: bool,
    pub invert_x: bool,
    pub invert_y: bool,
}

impl Default for TouchTransform {
    fn default() -> Self {
        Self {
            width: 240,
            height: 240,
            swap_xy: false,
            invert_x: false,
            invert_y: false,
        }
    }
}

/// Decodes a CHSC6X sample.
///
/// The expected layout is `[pressed, x, y, ...]`. A zero `pressed` byte means
/// "no touch". Unknown trailing bytes are ignored.
pub fn decode_sample(sample: &[u8], transform: &TouchTransform) -> Option<Point> {
    if sample.len() < 3 || sample[0] == 0 {
        return None;
    }

    let mut x = i32::from(sample[1]);
    let mut y = i32::from(sample[2]);

    if transform.swap_xy {
        std::mem::swap(&mut x, &mut y);
    }
    if transform.invert_x {
        x = i32::from(transform.width).saturating_sub(1) - x;
    }
    if transform.invert_y {
        y = i32::from(transform.height).saturating_sub(1) - y;
    }

    let max_x = i32::from(transform.width).saturating_sub(1);
    let max_y = i32::from(transform.height).saturating_sub(1);
    Some(Point::new(x.clamp(0, max_x), y.clamp(0, max_y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_identity_sample() {
        let transform = TouchTransform::default();
        assert_eq!(
            decode_sample(&[1, 12, 34, 0, 0], &transform),
            Some(Point::new(12, 34))
        );
    }

    #[test]
    fn ignores_released_sample() {
        let transform = TouchTransform::default();
        assert_eq!(decode_sample(&[0, 12, 34, 0, 0], &transform), None);
        assert_eq!(decode_sample(&[1, 12], &transform), None);
    }

    #[test]
    fn applies_inversion_and_swap() {
        let transform = TouchTransform {
            swap_xy: true,
            invert_x: true,
            invert_y: true,
            ..TouchTransform::default()
        };
        // Raw (12, 34) -> swap (34, 12) -> invert (205, 227).
        assert_eq!(
            decode_sample(&[1, 12, 34], &transform),
            Some(Point::new(205, 227))
        );
    }

    #[test]
    fn clamps_out_of_range_samples() {
        let transform = TouchTransform::default();
        assert_eq!(
            decode_sample(&[1, 250, 250], &transform),
            Some(Point::new(239, 239))
        );
    }
}
