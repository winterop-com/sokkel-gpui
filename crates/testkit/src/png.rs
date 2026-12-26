//! Saves a picture in as few bytes as PNG permits, because every version of it stays in the
//! history.

use std::path::Path;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ImageResult, RgbaImage};

/// The picture as a PNG, without its alpha when nothing shows through. Flat interfaces pack best
/// unfiltered and gradients filtered, so both are tried and the smaller one is kept.
pub fn encode(image: &RgbaImage) -> ImageResult<Vec<u8>> {
    let picture = DynamicImage::ImageRgba8(image.clone());
    let picture = if image.pixels().all(|pixel| pixel.0[3] == 255) {
        DynamicImage::ImageRgb8(picture.into_rgb8())
    } else {
        picture
    };
    let mut smallest: Option<Vec<u8>> = None;
    for filter in [FilterType::NoFilter, FilterType::Adaptive] {
        let mut bytes = Vec::new();
        picture.write_with_encoder(PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, filter))?;
        if smallest.as_ref().is_none_or(|best| bytes.len() < best.len()) {
            smallest = Some(bytes);
        }
    }
    Ok(smallest.expect("two filters were tried"))
}

pub fn save(image: &RgbaImage, path: &Path) -> ImageResult<()> {
    std::fs::write(path, encode(image)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn read(bytes: &[u8]) -> DynamicImage {
        image::load_from_memory(bytes).expect("a picture")
    }

    #[test]
    fn a_solid_picture_loses_its_alpha_and_no_pixel() {
        let picture = RgbaImage::from_fn(40, 30, |x, y| Rgba([x as u8 * 6, y as u8 * 8, 90, 255]));
        let saved = read(&encode(&picture).expect("it encodes"));
        assert!(!saved.color().has_alpha());
        assert_eq!(saved.into_rgba8(), picture);
    }

    #[test]
    fn what_shows_through_is_kept() {
        let picture = RgbaImage::from_fn(40, 30, |x, _| Rgba([20, 40, 60, x as u8 * 6]));
        assert_eq!(read(&encode(&picture).expect("it encodes")).into_rgba8(), picture);
    }
}
