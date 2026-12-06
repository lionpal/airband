//! Drawing on a picture before he sends it ([`super::super::ink`]).
use super::*;
use image::{ImageReader, Rgb, RgbImage};
use std::io::Cursor;

fn png(width: u32, height: u32) -> Vec<u8> {
    let white = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    let mut out = Vec::new();
    white.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn read(jpeg: &[u8]) -> RgbImage {
    assert_eq!(ImageReader::new(Cursor::new(jpeg)).with_guessed_format().unwrap().format(), Some(image::ImageFormat::Jpeg), "sent on as any photo: a JPEG");
    image::load_from_memory(jpeg).unwrap().into_rgb8()
}

fn pink() -> InkColour {
    ink_colours().remove(0)
}

fn near(a: Rgb<u8>, b: [u8; 3]) -> bool {
    a.0.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 24)
}

#[test]
fn the_pen_starts_pink_and_every_colour_has_a_name() {
    let colours = ink_colours();
    assert_eq!(colours[0].name, "Pink", "it shows on almost any picture");
    assert_eq!(colours.len(), 7);
    assert!(colours.iter().all(|c| !c.name.is_empty()));
    let words = ink_words();
    assert!([&words.draw, &words.colour, &words.undo, &words.done, &words.close, &words.picture, &words.not_added, &words.opens].iter().all(|w| !w.is_empty()));
    assert_eq!(ink_lines_drawn(0), "");
    assert_eq!(ink_lines_drawn(1), "1 line drawn");
    assert_eq!(ink_lines_drawn(3), "3 lines drawn");
    assert!(ink_pen_width() > 0.0);
}

#[test]
fn a_line_lands_where_he_drew_it_and_nowhere_else() {
    let line = InkLine { points: vec![InkPoint { x: 0.1, y: 0.5 }, InkPoint { x: 0.9, y: 0.5 }], colour: pink(), width: 0.05 };
    let drawn = read(&ink_onto(png(400, 200), vec![line]).unwrap());
    assert_eq!(drawn.dimensions(), (400, 200), "a picture smaller than a photo is sent keeps its size");
    let ink = [0xFF, 0x2D, 0x95];
    assert!(near(*drawn.get_pixel(200, 100), ink), "on the line: its colour");
    assert!(near(*drawn.get_pixel(60, 100), ink), "near its start");
    assert!(near(*drawn.get_pixel(200, 20), [255, 255, 255]), "away from it: the picture as it was");
    assert!(near(*drawn.get_pixel(10, 100), [255, 255, 255]), "before its round end");
}

#[test]
fn one_touch_is_a_dot_and_a_big_picture_is_made_the_size_a_photo_is_sent() {
    let most = crate::attach_rules().photo_long_side;
    let dot = InkLine { points: vec![InkPoint { x: 0.5, y: 0.5 }], colour: pink(), width: 0.02 };
    let drawn = read(&ink_onto(png(most * 2, most), vec![dot]).unwrap());
    assert_eq!(drawn.dimensions(), (most, most / 2));
    assert!(near(*drawn.get_pixel(most / 2, most / 4), [0xFF, 0x2D, 0x95]), "the dot, at the middle");
    assert!(near(*drawn.get_pixel(most / 2 + 60, most / 4), [255, 255, 255]), "and only a dot");
}

#[test]
fn what_cannot_be_read_gives_nothing() {
    assert_eq!(ink_onto(b"not a picture".to_vec(), Vec::new()), None);
}
