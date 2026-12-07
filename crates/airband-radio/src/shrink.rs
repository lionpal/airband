//! A photo he attached, made ready to send: no larger than [`crate::attach_rules`] says on its long side, kept as
//! JPEG at its quality, with the small picture the tray shows. JPEG and PNG are read here, turned the way the
//! camera said it was held, and keep the colours they had (their colour profile goes with them). Anything else
//! (HEIC, from the iPhone's camera) the host reads with its system and hands over as pixels; videos are the
//! host's alone.
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, RgbImage};
use std::io::Cursor;

/// The small picture's JPEG quality, from 1 to 100: it is only ever seen small.
const THUMB_QUALITY: u8 = 90;

/// A photo made ready to send.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShrunkPhoto {
    /// The photo to send, as JPEG.
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The small picture for the tray, as JPEG: the photo's shape, its short side the rules' `thumb_side`.
    pub thumb: Vec<u8>,
}

impl std::fmt::Debug for ShrunkPhoto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ShrunkPhoto({}x{}, {} bytes, thumb {} bytes)", self.width, self.height, self.jpeg.len(), self.thumb.len())
    }
}

/// A photo as it was picked, in JPEG or PNG, made ready to send. Nothing when it is neither, or cannot be read:
/// the host reads it with its system then, and hands over its pixels ([`shrink_pixels`]).
#[uniffi::export]
pub fn shrink_photo(encoded: Vec<u8>) -> Option<ShrunkPhoto> {
    let mut decoder = ImageReader::new(Cursor::new(&encoded)).with_guessed_format().ok()?.into_decoder().ok()?;
    let icc = decoder.icc_profile().ok().flatten();
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    shrunk(over_black(image), icc)
}

/// A photo the host read itself, made ready to send: `width` by `height` pixels, four bytes each (red, green,
/// blue, and alpha already multiplied into the other three, which is then not read), turned the way it is to be
/// seen. `icc` is the colour profile the pixels are in; with none they are taken as sRGB. Nothing when the pixels
/// are not that many.
#[uniffi::export]
pub fn shrink_pixels(rgba: Vec<u8>, width: u32, height: u32, icc: Option<Vec<u8>>) -> Option<ShrunkPhoto> {
    shrunk(rgb_of(&rgba, width, height)?, icc)
}

/// The small picture of a video's frame the host took, in the same pixels as [`shrink_pixels`], as JPEG.
#[uniffi::export]
pub fn thumb_pixels(rgba: Vec<u8>, width: u32, height: u32, icc: Option<Vec<u8>>) -> Option<Vec<u8>> {
    thumb(&rgb_of(&rgba, width, height)?, icc.as_deref())
}

/// How large a photo `width` by `height` is sent: no larger than the rules' long side, never made larger.
fn send_size(width: u32, height: u32) -> (u32, u32) {
    let long = width.max(height).max(1) as f64;
    let scale = (crate::attach_rules().photo_long_side as f64 / long).min(1.0);
    (((width as f64 * scale).round() as u32).max(1), ((height as f64 * scale).round() as u32).max(1))
}

/// How large the small picture of one `width` by `height` is: the same shape, its short side the rules'. His line
/// takes its shape from it (an upright one stands beside his words), and the tray crops it to a square itself. Cut
/// to a square here, every picture he sent looked square to his line, so a screenshot sat over his words.
fn thumb_size(width: u32, height: u32) -> (u32, u32) {
    let scale = crate::attach_rules().thumb_side as f64 / width.min(height).max(1) as f64;
    (((width as f64 * scale).round() as u32).max(1), ((height as f64 * scale).round() as u32).max(1))
}

fn shrunk(image: RgbImage, icc: Option<Vec<u8>>) -> Option<ShrunkPhoto> {
    let (width, height) = send_size(image.width(), image.height());
    let small = if (width, height) == image.dimensions() { image } else { image::imageops::resize(&image, width, height, FilterType::CatmullRom) };
    let quality = (crate::attach_rules().photo_quality * 100.0).round().clamp(1.0, 100.0) as u8;
    let jpeg = jpeg(&small, quality, icc.as_deref())?;
    let thumb = thumb(&small, icc.as_deref())?;
    Some(ShrunkPhoto { jpeg, width, height, thumb })
}

fn thumb(image: &RgbImage, icc: Option<&[u8]>) -> Option<Vec<u8>> {
    let (width, height) = thumb_size(image.width(), image.height());
    jpeg(&image::imageops::resize(image, width, height, FilterType::Triangle), THUMB_QUALITY, icc)
}

fn jpeg(image: &RgbImage, quality: u8, icc: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    if let Some(icc) = icc {
        encoder.set_icc_profile(icc.to_vec()).ok()?;
    }
    encoder.write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8).ok()?;
    Some(out)
}

/// The picture as JPEG keeps it, with no see-through parts: what shows through is black, as the iPhone's own
/// JPEG writing made it.
fn over_black(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    let times = |c: u8, a: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        image::Rgb([times(r, a), times(g, a), times(b, a)])
    })
}

fn rgb_of(rgba: &[u8], width: u32, height: u32) -> Option<RgbImage> {
    if width == 0 || height == 0 || rgba.len() as u64 != width as u64 * height as u64 * 4 {
        return None;
    }
    let rgb = rgba.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect();
    RgbImage::from_raw(width, height, rgb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::png::PngEncoder;

    /// A picture `width` by `height`, red on its left half and blue on its right.
    fn halves(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, _| if x < width / 2 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) })
    }
    fn read(jpeg: &[u8]) -> (RgbImage, Option<Vec<u8>>) {
        let mut decoder = ImageReader::new(Cursor::new(jpeg)).with_guessed_format().unwrap().into_decoder().unwrap();
        assert_eq!(ImageReader::new(Cursor::new(jpeg)).with_guessed_format().unwrap().format(), Some(image::ImageFormat::Jpeg));
        let icc = decoder.icc_profile().unwrap();
        (DynamicImage::from_decoder(decoder).unwrap().into_rgb8(), icc)
    }
    /// A JPEG of `image` that says the camera was held turned (EXIF orientation 6: to be turned a quarter clockwise).
    fn turned_jpeg(image: &RgbImage) -> Vec<u8> {
        let plain = jpeg(image, 90, None).unwrap();
        // a little-endian TIFF with one entry, the orientation, after "Exif\0\0"
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
        exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let mut out = plain[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&plain[2..]);
        out
    }

    #[test]
    fn a_large_photo_is_made_no_larger_than_the_long_side_and_keeps_its_shape() {
        let rules = crate::attach_rules();
        let long = rules.photo_long_side;
        let picked = jpeg(&halves(long * 2, 400), 95, None).unwrap();
        let photo = shrink_photo(picked.clone()).unwrap();
        assert_eq!((photo.width, photo.height), (long, 200));
        let (sent, _) = read(&photo.jpeg);
        assert_eq!(sent.dimensions(), (photo.width, photo.height));
        // the left is still red and the right blue
        assert!(sent.get_pixel(10, 100).0[0] > 200 && sent.get_pixel(sent.width() - 10, 100).0[2] > 200);
        // made smoothly and kept at the rules' quality: the same bytes as that, made here
        let (whole, _) = read(&picked);
        let quality = (rules.photo_quality * 100.0).round() as u8;
        assert_eq!(photo.jpeg, jpeg(&image::imageops::resize(&whole, long, 200, FilterType::CatmullRom), quality, None).unwrap());
        // the small picture: the same shape, its short side the rules'
        let (thumb, _) = read(&photo.thumb);
        assert_eq!(thumb.dimensions(), (long * rules.thumb_side / 200, rules.thumb_side));
    }

    #[test]
    fn a_small_photo_is_never_made_larger_but_its_small_picture_is_the_rules_size() {
        let photo = shrink_photo(jpeg(&halves(150, 100), 95, None).unwrap()).unwrap();
        assert_eq!((photo.width, photo.height), (150, 100));
        assert_eq!(read(&photo.thumb).0.dimensions(), (300, 200));
        // upright: the short side is the width
        let photo = shrink_photo(jpeg(&halves(300, 400), 95, None).unwrap()).unwrap();
        assert_eq!(read(&photo.thumb).0.dimensions(), (200, 267));
    }

    #[test]
    fn a_photo_is_turned_the_way_the_camera_was_held() {
        // wide as stored, red on the left: held upright, so it is sent tall, red at the top
        let photo = shrink_photo(turned_jpeg(&halves(400, 200))).unwrap();
        assert_eq!((photo.width, photo.height), (200, 400));
        let (sent, _) = read(&photo.jpeg);
        assert!(sent.get_pixel(100, 20).0[0] > 200, "red at the top");
        assert!(sent.get_pixel(100, 380).0[2] > 200, "blue at the bottom");
    }

    #[test]
    fn a_photos_colour_profile_goes_with_it() {
        // any bytes stand in for a profile: they are carried, never read
        let profile = b"a colour profile, as the camera wrote it".to_vec();
        let mut picked = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut picked, 90);
        encoder.set_icc_profile(profile.clone()).unwrap();
        let image = halves(64, 64);
        encoder.write_image(image.as_raw(), 64, 64, image::ExtendedColorType::Rgb8).unwrap();
        let photo = shrink_photo(picked).unwrap();
        assert_eq!(read(&photo.jpeg).1, Some(profile.clone()));
        assert_eq!(read(&photo.thumb).1, Some(profile));
        // and none where it had none
        assert_eq!(read(&shrink_photo(jpeg(&image, 90, None).unwrap()).unwrap().jpeg).1, None);
    }

    #[test]
    fn a_png_with_see_through_parts_is_sent_over_black() {
        let image = image::RgbaImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([255, 255, 255, 0]) });
        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(image.as_raw(), 40, 20, image::ExtendedColorType::Rgba8).unwrap();
        let (sent, _) = read(&shrink_photo(png).unwrap().jpeg);
        assert!(sent.get_pixel(5, 10).0.iter().all(|c| *c > 240));
        assert!(sent.get_pixel(35, 10).0.iter().all(|c| *c < 15));
    }

    #[test]
    fn what_is_not_jpeg_or_png_is_left_to_the_host() {
        assert_eq!(shrink_photo(b"ftypheic and the rest of a HEIC".to_vec()), None);
        assert_eq!(shrink_photo(Vec::new()), None);
    }

    #[test]
    fn pixels_the_host_read_are_made_ready_the_same_way() {
        let rules = crate::attach_rules();
        let (width, height) = (300, rules.photo_long_side + 100);
        let rgba: Vec<u8> = halves(width, height).pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2], 255]).collect();
        let profile = Some(b"display p3, say".to_vec());
        let photo = shrink_pixels(rgba.clone(), width, height, profile.clone()).unwrap();
        assert_eq!(photo.height, rules.photo_long_side);
        assert_eq!(read(&photo.jpeg).1, profile);
        // too few bytes for the size said: nothing
        assert_eq!(shrink_pixels(rgba[..100].to_vec(), width, height, None), None);
        assert_eq!(shrink_pixels(Vec::new(), 0, 0, None), None);
        // a video's frame: only its small picture
        let frame: Vec<u8> = halves(400, 225).pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2], 255]).collect();
        assert_eq!(read(&thumb_pixels(frame, 400, 225, None).unwrap()).0.dimensions(), (356, 200));
    }
}
