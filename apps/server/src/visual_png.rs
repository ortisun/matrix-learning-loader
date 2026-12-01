#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const PIXELS: [u8; 24] = [
        0, 10, 20, 0, 25, 35, 45, 200, 50, 60, 70, 100, 75, 85, 95, 50, 100, 110, 120, 200, 125,
        135, 145, 255,
    ];
    const MASK: Occlusion = Occlusion {
        x: 1,
        y: 0,
        width: 1,
        height: 2,
    };

    fn sample(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .add_text_chunk("Comment".into(), "private source metadata".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        output
    }

    fn pixels(png: &[u8]) -> Vec<u8> {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        assert!(reader.info().uncompressed_latin1_text.is_empty());
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        reader.finish().unwrap();
        pixels
    }

    #[test]
    fn the_prompt_replaces_only_selected_source_pixels_and_omits_metadata() {
        let result = make_faces(&sample(3, 2, &PIXELS), MASK).unwrap();
        assert_eq!((result.width, result.height), (3, 2));
        assert_eq!(pixels(&result.original), PIXELS);
        let masked = pixels(&result.masked);
        assert_eq!(&masked[..4], &PIXELS[..4]);
        assert_eq!(&masked[8..16], &PIXELS[8..16]);
        assert_eq!(&masked[20..], &PIXELS[20..]);
        assert_eq!(masked[7], 255);
        assert_eq!(&masked[4..8], &masked[16..20]);
        assert_ne!(&masked[4..8], &PIXELS[4..8]);
    }

    #[test]
    fn rejects_non_png_truncation_oversized_headers_and_invalid_rectangles() {
        let image = sample(3, 2, &PIXELS);
        assert_eq!(make_faces(b"<svg/>", MASK).unwrap_err(), Invalid::Image);
        assert_eq!(
            make_faces(&image[..image.len() - 10], MASK).unwrap_err(),
            Invalid::Image
        );
        assert_eq!(
            make_faces(&sample(1601, 1, &vec![0; 1601 * 4]), MASK).unwrap_err(),
            Invalid::Image
        );
        for rect in [
            Occlusion {
                x: u32::MAX,
                ..MASK
            },
            Occlusion { x: 3, ..MASK },
            Occlusion { height: 0, ..MASK },
            Occlusion {
                x: 0,
                width: 3,
                ..MASK
            },
        ] {
            assert_eq!(make_faces(&image, rect).unwrap_err(), Invalid::Mask);
        }
    }

    #[test]
    fn normalizes_indexed_transparency_and_sixteen_bit_samples() {
        let mut indexed = Vec::new();
        let mut encoder = png::Encoder::new(&mut indexed, 3, 2);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette([19, 29, 39, 49, 59, 69].as_slice());
        encoder.set_trns([0, 143].as_slice());
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, 1, 0, 1, 0, 1]).unwrap();
        writer.finish().unwrap();
        let faces = make_faces(&indexed, MASK).unwrap();
        assert_eq!(
            &pixels(&faces.original)[..8],
            &[19, 29, 39, 0, 49, 59, 69, 143]
        );
        assert_eq!(&pixels(&faces.masked)[4..8], &[46, 58, 74, 255]);

        let mut grayscale = Vec::new();
        let mut encoder = png::Encoder::new(&mut grayscale, 3, 2);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[1, 255, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0])
            .unwrap();
        writer.finish().unwrap();
        let faces = make_faces(&grayscale, MASK).unwrap();
        assert_eq!(pixels(&faces.original), [1, 2, 3, 4, 5, 6]);
        assert_eq!(pixels(&faces.masked), [1, 56, 3, 4, 56, 6]);
    }

    #[test]
    fn rejects_animation_and_area_beyond_the_pixel_limit() {
        let mut animation = Vec::new();
        let mut encoder = png::Encoder::new(&mut animation, 3, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_animated(1, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&PIXELS).unwrap();
        writer.finish().unwrap();
        assert_eq!(make_faces(&animation, MASK).unwrap_err(), Invalid::Image);

        let mut image = Vec::new();
        let encoder = png::Encoder::new(&mut image, 1600, 626);
        let _ = encoder.write_header().unwrap().finish();
        assert_eq!(make_faces(&image, MASK).unwrap_err(), Invalid::Image);
    }
}
use png::{BitDepth, ColorType, Decoder, Encoder, Limits, Transformations};
use std::io::Cursor;

pub(super) const MAX_UPLOAD: usize = 1024 * 1024;
const MAX_FACE: usize = 2 * 1024 * 1024;
const MAX_SIDE: u32 = 1600;
const MAX_PIXELS: u32 = 1_000_000;

#[derive(Clone, Copy)]
pub(super) struct Occlusion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Occlusion {
    fn fits(self, width: u32, height: u32) -> bool {
        self.width > 0
            && self.height > 0
            && self.x.checked_add(self.width).is_some_and(|x| x <= width)
            && self.y.checked_add(self.height).is_some_and(|y| y <= height)
            && (self.width, self.height) != (width, height)
    }
}

#[derive(Debug)]
pub(super) struct Faces {
    pub width: u32,
    pub height: u32,
    pub original: Vec<u8>,
    pub masked: Vec<u8>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Invalid {
    Image,
    Mask,
}

pub(super) fn make_faces(input: &[u8], mask: Occlusion) -> Result<Faces, Invalid> {
    if input.len() > MAX_UPLOAD {
        return Err(Invalid::Image);
    }
    let mut decoder = Decoder::new_with_limits(
        Cursor::new(input),
        Limits {
            bytes: 8 * 1024 * 1024,
        },
    );
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_ignore_text_chunk(true);
    decoder.set_transformations(Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| Invalid::Image)?;
    let (width, height) = (header.width, header.height);
    if !(1..=MAX_SIDE).contains(&width)
        || !(1..=MAX_SIDE).contains(&height)
        || width * height > MAX_PIXELS
    {
        return Err(Invalid::Image);
    }
    if !mask.fits(width, height) {
        return Err(Invalid::Mask);
    }

    let mut reader = decoder.read_info().map_err(|_| Invalid::Image)?;
    if reader.info().animation_control.is_some() {
        return Err(Invalid::Image);
    }
    let buffer_size = reader
        .output_buffer_size()
        .filter(|&size| size <= (MAX_PIXELS * 4) as usize)
        .ok_or(Invalid::Image)?;
    let mut pixels = vec![0; buffer_size];
    let frame = reader.next_frame(&mut pixels).map_err(|_| Invalid::Image)?;
    reader.finish().map_err(|_| Invalid::Image)?;
    let fill: &[u8] = match frame.color_type {
        ColorType::Grayscale => &[56],
        ColorType::GrayscaleAlpha => &[56, 255],
        ColorType::Rgb => &[46, 58, 74],
        ColorType::Rgba => &[46, 58, 74, 255],
        ColorType::Indexed => return Err(Invalid::Image),
    };
    let channels = fill.len();
    if frame.width != width
        || frame.height != height
        || frame.bit_depth != BitDepth::Eight
        || frame.buffer_size() != width as usize * height as usize * channels
    {
        return Err(Invalid::Image);
    }
    pixels.truncate(frame.buffer_size());
    let original = encode(width, height, frame.color_type, &pixels)?;
    let stride = width as usize * channels;
    let left = mask.x as usize * channels;
    let right = (mask.x + mask.width) as usize * channels;
    for row in pixels
        .chunks_exact_mut(stride)
        .skip(mask.y as usize)
        .take(mask.height as usize)
    {
        for pixel in row[left..right].chunks_exact_mut(channels) {
            pixel.copy_from_slice(fill);
        }
    }
    let masked = encode(width, height, frame.color_type, &pixels)?;
    Ok(Faces {
        width,
        height,
        original,
        masked,
    })
}

fn encode(width: u32, height: u32, color: ColorType, pixels: &[u8]) -> Result<Vec<u8>, Invalid> {
    let mut output = Vec::new();
    let mut encoder = Encoder::new(&mut output, width, height);
    encoder.set_color(color);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|_| Invalid::Image)?;
    writer
        .write_image_data(pixels)
        .map_err(|_| Invalid::Image)?;
    writer.finish().map_err(|_| Invalid::Image)?;
    if output.len() > MAX_FACE {
        return Err(Invalid::Image);
    }
    Ok(output)
}
