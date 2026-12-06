//! Drawing on a picture before he sends it: the pen's colours and the words around it, and his lines drawn onto
//! the picture when he is done. Every host draws the lines as he makes them, its own way; the picture that is
//! sent is made here, once, so a line lands in the same place on any of them.
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use std::io::Cursor;

/// One colour the pen draws in, by its name and its red, green and blue in sRGB.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InkColour {
    pub name: String,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// The colours the pen draws in, the one it starts with first. Pink first: it shows on almost any picture.
#[uniffi::export]
pub fn ink_colours() -> Vec<InkColour> {
    let colour = |name: &str, red, green, blue| InkColour { name: name.into(), red, green, blue };
    vec![
        colour("Pink", 0xFF, 0x2D, 0x95),
        colour("Red", 0xFF, 0x3B, 0x30),
        colour("Yellow", 0xFF, 0xD6, 0x0A),
        colour("Green", 0x30, 0xD1, 0x58),
        colour("Blue", 0x0A, 0x84, 0xFF),
        colour("White", 0xFF, 0xFF, 0xFF),
        colour("Black", 0x00, 0x00, 0x00),
    ]
}

/// The words around the pen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InkWords {
    /// The pen's button, which turns it on and off.
    pub draw: String,
    /// The button that opens the colours.
    pub colour: String,
    /// Takes back the last line.
    pub undo: String,
    /// Once he has drawn: the picture with his lines goes where it is sent from.
    pub done: String,
    pub close: String,
    /// The picture, as a screen reader names it.
    pub picture: String,
    /// His lines could not be put on the picture.
    pub not_added: String,
    /// What a picture in the tray, or in the chat, opens: it, full size, to see and draw on.
    pub opens: String,
}

#[uniffi::export]
pub fn ink_words() -> InkWords {
    InkWords {
        draw: "Draw".into(),
        colour: "Color".into(),
        undo: "Undo".into(),
        done: "Done".into(),
        close: "Close".into(),
        picture: "Picture".into(),
        not_added: "The drawing could not be added.".into(),
        opens: "Opens it".into(),
    }
}

/// How many lines he has drawn, as a screen reader says it: nothing for none.
#[uniffi::export]
pub fn ink_lines_drawn(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => "1 line drawn".into(),
        n => format!("{n} lines drawn"),
    }
}

/// How wide the pen draws, in the host's points on the screen, whatever the picture's size: at the size it is
/// shown, as a fraction of its long side, a line is this wide. Zoomed in, it is as wide on the screen and so finer
/// on the picture.
#[uniffi::export]
pub fn ink_pen_width() -> f64 {
    5.0
}

/// One point of a line, as fractions of the picture's width and height from its top left: the same place at any
/// size it is shown or sent.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct InkPoint {
    pub x: f64,
    pub y: f64,
}

/// One line he drew: its points in order (one point is a dot), its colour, and its width as a fraction of the
/// picture's long side.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InkLine {
    pub points: Vec<InkPoint>,
    pub colour: InkColour,
    pub width: f64,
}

/// The picture in `encoded` (JPEG or PNG, turned the way the camera said it was held) with his lines drawn on it,
/// no larger on its long side than a photo is sent, as JPEG: the host hands it on as any photo he picked. Nothing
/// when the picture cannot be read.
#[uniffi::export]
pub fn ink_onto(encoded: Vec<u8>, lines: Vec<InkLine>) -> Option<Vec<u8>> {
    let mut decoder = ImageReader::new(Cursor::new(&encoded)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    // drawn at the size it is sent, so a line is as wide as he saw it, and no finer once shrunk
    let long = image.width().max(image.height()).max(1);
    let most = crate::attach_rules().photo_long_side;
    if long > most {
        let scale = most as f64 / long as f64;
        let (w, h) = (((image.width() as f64 * scale).round() as u32).max(1), ((image.height() as f64 * scale).round() as u32).max(1));
        image = image.resize_exact(w, h, image::imageops::FilterType::CatmullRom);
    }
    let mut picture = image.into_rgb8();
    for line in &lines {
        draw(&mut picture, line);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(&picture).ok()?;
    Some(out)
}

/// One line onto the picture: each piece of it a band with round ends, its edge softened by how much of a
/// pixel it covers.
fn draw(picture: &mut RgbImage, line: &InkLine) {
    let (w, h) = (picture.width() as f64, picture.height() as f64);
    let radius = (line.width * w.max(h) / 2.0).max(0.5);
    let at = |p: &InkPoint| (p.x.clamp(0.0, 1.0) * w, p.y.clamp(0.0, 1.0) * h);
    let points: Vec<(f64, f64)> = line.points.iter().map(at).collect();
    let pieces: Vec<((f64, f64), (f64, f64))> = match points.len() {
        0 => return,
        1 => vec![(points[0], points[0])],
        _ => points.windows(2).map(|p| (p[0], p[1])).collect(),
    };
    let ink = [line.colour.red, line.colour.green, line.colour.blue];
    // each pixel takes the most any piece covers it, so where pieces meet the line is not drawn twice over
    let (left, top) = pieces.iter().fold((f64::MAX, f64::MAX), |(l, t), (a, b)| (l.min(a.0).min(b.0), t.min(a.1).min(b.1)));
    let (right, bottom) = pieces.iter().fold((f64::MIN, f64::MIN), |(r, b2), (a, b)| (r.max(a.0).max(b.0), b2.max(a.1).max(b.1)));
    let x0 = (left - radius - 1.0).floor().max(0.0) as u32;
    let y0 = (top - radius - 1.0).floor().max(0.0) as u32;
    let x1 = ((right + radius + 1.0).ceil() as u32).min(picture.width());
    let y1 = ((bottom + radius + 1.0).ceil() as u32).min(picture.height());
    for y in y0..y1 {
        for x in x0..x1 {
            let centre = (x as f64 + 0.5, y as f64 + 0.5);
            let near = pieces.iter().map(|(a, b)| distance(centre, *a, *b)).fold(f64::MAX, f64::min);
            let cover = (radius + 0.5 - near).clamp(0.0, 1.0);
            if cover > 0.0 {
                let Rgb(was) = *picture.get_pixel(x, y);
                let mix = |old: u8, new: u8| (old as f64 + (new as f64 - old as f64) * cover).round() as u8;
                picture.put_pixel(x, y, Rgb([mix(was[0], ink[0]), mix(was[1], ink[1]), mix(was[2], ink[2])]));
            }
        }
    }
}

/// How far `p` is from the piece of line from `a` to `b`.
fn distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0) };
    let (nx, ny) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - nx).powi(2) + (p.1 - ny).powi(2)).sqrt()
}
