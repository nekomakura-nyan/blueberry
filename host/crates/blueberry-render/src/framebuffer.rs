use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::{OriginDimensions, Size};
use embedded_graphics::pixelcolor::{IntoStorage, Rgb565};
use embedded_graphics::Pixel;

/// An RGB565 framebuffer that implements `embedded-graphics::DrawTarget`.
///
/// The firmware allocates this in PSRAM, renders the UI into it, then streams
/// the pixels to the GC9A01 with `Gc9a01::draw_pixels`.
pub struct FrameBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u16>,
}

impl FrameBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u16] {
        &self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u16] {
        &mut self.pixels
    }

    pub fn clear(&mut self, color: Rgb565) {
        self.pixels.fill(color.into_storage());
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<u16> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pixels
            .get(y as usize * self.width as usize + x as usize)
            .copied()
    }
}

impl DrawTarget for FrameBuffer {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            if point.x < 0 || point.y < 0 {
                continue;
            }
            let x = point.x as u32;
            let y = point.y as u32;
            if x >= self.width || y >= self.height {
                continue;
            }
            let index = y as usize * self.width as usize + x as usize;
            self.pixels[index] = color.into_storage();
        }
        Ok(())
    }
}

impl OriginDimensions for FrameBuffer {
    fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_graphics::pixelcolor::RgbColor;
    use embedded_graphics::prelude::*;
    use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

    #[test]
    fn draws_and_reads_pixels() {
        let mut fb = FrameBuffer::new(240, 240);
        fb.clear(Rgb565::BLACK);
        Rectangle::new(
            embedded_graphics::geometry::Point::new(10, 20),
            Size::new(2, 2),
        )
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(&mut fb)
        .unwrap();

        assert_eq!(fb.pixel(10, 20), Some(Rgb565::RED.into_storage()));
        assert_eq!(fb.pixel(11, 21), Some(Rgb565::RED.into_storage()));
        assert_eq!(fb.pixel(0, 0), Some(Rgb565::BLACK.into_storage()));
        assert_eq!(fb.pixel(240, 0), None);
    }

    #[test]
    fn ignores_out_of_bounds_pixels() {
        let mut fb = FrameBuffer::new(2, 2);
        fb.clear(Rgb565::BLACK);
        let pixels = [
            Pixel(embedded_graphics::geometry::Point::new(-1, 0), Rgb565::RED),
            Pixel(embedded_graphics::geometry::Point::new(0, -1), Rgb565::RED),
            Pixel(embedded_graphics::geometry::Point::new(2, 0), Rgb565::RED),
            Pixel(embedded_graphics::geometry::Point::new(0, 2), Rgb565::RED),
        ];
        fb.draw_iter(pixels).unwrap();
        assert_eq!(fb.pixel(0, 0), Some(Rgb565::BLACK.into_storage()));
    }
}
