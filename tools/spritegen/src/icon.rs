//! The program's icons: Clawd's face as a Windows `.ico`.

use crate::canvas::{Canvas, rgb};

const FACE_16: [&str; 16] = [
    "",
    "",
    "  CCCCCCCCCCCC  ",
    "  CCCCCCCCCCCC  ",
    "  CCCCCCCCCCCC  ",
    "  CCeCCCCCCeCC  ",
    "  CCeCCCCCCeCC  ",
    "CCCCeCCCCCCeCCCC",
    "CCCCCCCCCCCCCCCC",
    "  CCCCCCCCCCCC  ",
    "  CCCCCCCCCCCC  ",
    "   c c    c c   ",
    "   c c    c c   ",
    "   c c    c c   ",
    "",
    "",
];

const FACE_12: [&str; 12] = [
    "",
    " CCCCCCCCCC ",
    " CCCCCCCCCC ",
    " CCeCCCCeCC ",
    " CCeCCCCeCC ",
    "CCCCCCCCCCCC",
    " CCCCCCCCCC ",
    " CCCCCCCCCC ",
    "  c c  c c  ",
    "  c c  c c  ",
    "",
    "",
];

const FACE_10: [&str; 10] = [
    "",
    " CCCCCCCC ",
    " CCCCCCCC ",
    " CeCCCCeC ",
    " CeCCCCeC ",
    "CCCCCCCCCC",
    " CCCCCCCC ",
    " c c  c c ",
    " c c  c c ",
    "",
];

/// The sizes Windows asks for at the usual screen scalings, each with a drawing it is a multiple of.
const SIZES: [(i32, &[&str]); 8] = [
    (16, &FACE_16),
    (20, &FACE_10),
    (24, &FACE_12),
    (32, &FACE_16),
    (40, &FACE_10),
    (48, &FACE_16),
    (64, &FACE_16),
    (128, &FACE_16),
];

const HEADER: usize = 40;

/// The whole file; `gray` for the paused program.
pub fn ico(gray: bool) -> Vec<u8> {
    let images: Vec<(i32, Vec<u8>)> = SIZES
        .iter()
        .map(|(size, face)| (*size, bitmap(*size, face, gray)))
        .collect();
    let mut file = Vec::new();
    for word in [0, 1, u16::try_from(images.len()).unwrap_or_default()] {
        file.extend(word.to_le_bytes());
    }
    let mut offset = 6 + 16 * images.len();
    for (size, image) in &images {
        let side = u8::try_from(*size).unwrap_or_default();
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend(u32::try_from(image.len()).unwrap_or_default().to_le_bytes());
        file.extend(u32::try_from(offset).unwrap_or_default().to_le_bytes());
        offset += image.len();
    }
    file.extend(images.into_iter().flat_map(|(_, image)| image));
    file
}

/// A bitmap as icons have it: header, BGRA from the bottom up, and a mask that alpha makes useless.
fn bitmap(size: i32, face: &[&str], gray: bool) -> Vec<u8> {
    let grid = i32::try_from(face.len()).unwrap_or(1);
    let mut canvas = Canvas::new(grid);
    canvas.art(0, 0, face);
    if gray {
        canvas.recolor("Cc", "Ss");
    }
    let mut image = Vec::with_capacity(HEADER);
    for number in [40, size, 2 * size] {
        image.extend(number.to_le_bytes());
    }
    image.extend([1, 0, 32, 0]);
    image.resize(HEADER, 0);
    let scale = size / grid;
    for y in (0..size).rev() {
        for x in 0..size {
            let letter = canvas.get(x / scale, y / scale);
            let [red, green, blue] = rgb(letter);
            image.extend([blue, green, red, if letter == ' ' { 0 } else { 255 }]);
        }
    }
    let mask_row = (size + 31) / 32 * 4;
    let length = image.len() + usize::try_from(mask_row * size).unwrap_or_default();
    image.resize(length, 0);
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_is_a_multiple_of_its_drawing() {
        for (size, face) in SIZES {
            assert_eq!(usize::try_from(size).map(|size| size % face.len()), Ok(0));
            let (pixels, mask) = (size * size * 4, (size + 31) / 32 * 4 * size);
            assert_eq!(
                usize::try_from(40 + pixels + mask),
                Ok(bitmap(size, face, false).len())
            );
        }
    }
}
