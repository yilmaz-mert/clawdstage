//! Draws the animated pixel art: `spritegen <folder>`.
//!
//! The first frame of every animation works as a still picture, for clients that do not animate.

use std::{
    fs::File,
    io::{self, BufWriter},
    path::Path,
};

use gif::{Encoder, Frame, Repeat};

const SIZE: u16 = 256;

#[derive(Debug, thiserror::Error)]
enum SpriteError {
    #[error("usage: spritegen <folder>")]
    Usage,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Gif(#[from] gif::EncodingError),
}

/// Index 0 is transparent.
const PALETTE: [[u8; 3]; 14] = [
    [0, 0, 0],
    [0x17, 0x14, 0x2b], // night
    [0x25, 0x20, 0x45], // backdrop
    [0x35, 0x2f, 0x63], // spotlight
    [0x0f, 0x0d, 0x1d], // floor shadow
    [0xf4, 0xee, 0xdc], // shell
    [0xd3, 0xc8, 0xb4], // shell shade
    [0x35, 0xc2, 0xa5], // spots, hatchling
    [0x1f, 0x8f, 0x82], // hatchling shade
    [0x10, 0x18, 0x20], // eyes
    [0xff, 0xff, 0xff], // glint
    [0xff, 0xa6, 0x2b], // amber
    [0xc4, 0x6f, 0x1a], // amber, fading
    [0x6e, 0x42, 0x22], // amber, almost out
];
const CLEAR: u8 = 0;
const NIGHT: u8 = 1;
const BACKDROP: u8 = 2;
const SPOTLIGHT: u8 = 3;
const FLOOR: u8 = 4;
const SHELL: u8 = 5;
const SHADE: u8 = 6;
const MINT: u8 = 7;
const MINT_SHADE: u8 = 8;
const EYE: u8 = 9;
const GLINT: u8 = 10;
const AMBER: u8 = 11;
const AMBER_DIM: u8 = 12;
const AMBER_LOW: u8 = 13;

/// A square of `side` × `side` big pixels.
struct Canvas {
    side: i32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(side: i32) -> Self {
        let area = usize::try_from(side * side).unwrap_or_default();
        Self {
            side,
            pixels: vec![CLEAR; area],
        }
    }

    fn set(&mut self, x: i32, y: i32, color: u8) {
        if (0..self.side).contains(&x)
            && (0..self.side).contains(&y)
            && let Some(pixel) = usize::try_from(y * self.side + x)
                .ok()
                .and_then(|at| self.pixels.get_mut(at))
        {
            *pixel = color;
        }
    }

    fn get(&self, x: i32, y: i32) -> u8 {
        usize::try_from(y * self.side + x)
            .ok()
            .and_then(|at| self.pixels.get(at))
            .copied()
            .unwrap_or(CLEAR)
    }

    fn scaled(&self) -> Vec<u8> {
        let size = i32::from(SIZE);
        let scale = size / self.side;
        (0..size)
            .flat_map(|y| (0..size).map(move |x| self.get(x / scale, y / scale)))
            .collect()
    }
}

/// A rounded dark tile with a spotlight falling on a stage floor.
fn stage(canvas: &mut Canvas) {
    let last = canvas.side - 1;
    for y in 0..=last {
        for x in 0..=last {
            let corner = x.min(last - x) + y.min(last - y) < 3;
            let half_beam = 5 + y / 4;
            let color = match () {
                () if corner => CLEAR,
                () if y >= 27 => FLOOR,
                () if (2 * x - last).abs() <= 2 * half_beam => SPOTLIGHT,
                () if y < 4 => NIGHT,
                () => BACKDROP,
            };
            canvas.set(x, y, color);
        }
    }
    for x in 7..=24 {
        canvas.set(x, 27, SPOTLIGHT);
    }
}

/// Half the egg's width per row, from the tip down.
const EGG: [i32; 20] = [2, 4, 5, 6, 6, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8, 7, 7, 6, 5, 3];
const EGG_TOP: i32 = 8;
/// Rows above the crack belong to the lid.
const CRACK: i32 = 9;

fn hatching(frame: usize) -> Canvas {
    // Start with the lid wide open: the first frame is also the still picture.
    let frame = frame + 17;
    // How far the lid is up, and how far the egg leans, frame by frame.
    const LIFT: [i32; 24] = [
        2, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 4, 4, 4, 4, 3, 2,
    ];
    const LEAN: [i32; 24] = [
        0, 0, 0, 0, 0, 0, -1, 1, -1, 1, 0, 0, -1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let at = |table: &[i32; 24]| table.get(frame % 24).copied().unwrap_or_default();
    let (lift, lean) = (at(&LIFT), at(&LEAN));
    let blinking = matches!(frame % 24, 19);

    let mut canvas = Canvas::new(32);
    stage(&mut canvas);
    // The hatchling fills the gap first; both shells are drawn over it.
    for y in (CRACK - 4)..(CRACK + 3) {
        for x in -6..=5 {
            canvas.set(16 + x, EGG_TOP + y, if x > 3 { MINT_SHADE } else { MINT });
        }
    }
    let eyes = EGG_TOP + CRACK - 2;
    for x in [12, 18] {
        for dx in 0..2 {
            canvas.set(x + dx, eyes + 1, EYE);
            if !blinking {
                canvas.set(x + dx, eyes, EYE);
            }
        }
        if !blinking {
            canvas.set(x, eyes, GLINT);
        }
    }
    for (row, half) in (0_i32..).zip(EGG) {
        for x in -half..half {
            let tooth = i32::from((x + 16) % 4 < 2);
            let lid = row < CRACK + tooth;
            let sway = if row < 7 { lean } else { 0 };
            let spot = matches!(
                (x, row),
                (-4..=-3, 4..=5) | (2..=4, 6..=7) | (-5..=-3, 14..=15) | (3..=4, 13..=14)
            );
            let color = match () {
                () if spot => MINT,
                () if x >= half - 2 || row >= 18 => SHADE,
                () => SHELL,
            };
            canvas.set(
                16 + x + sway,
                EGG_TOP + row - if lid { lift } else { 0 },
                color,
            );
        }
    }
    canvas
}

/// Eight blocks in a ring; the light runs around it.
fn busy(frame: usize) -> Canvas {
    const RING: [(i32, i32); 8] = [
        (7, 1),
        (11, 3),
        (13, 7),
        (11, 11),
        (7, 13),
        (3, 11),
        (1, 7),
        (3, 3),
    ];
    let mut canvas = Canvas::new(16);
    for y in 0..16_i32 {
        for x in 0..16_i32 {
            if x.min(15 - x) + y.min(15 - y) >= 3 {
                canvas.set(x, y, NIGHT);
            }
        }
    }
    for (n, (x, y)) in RING.into_iter().enumerate() {
        let color = match (frame + 8 - n) % 8 {
            0 | 1 => AMBER,
            2 | 3 => AMBER_DIM,
            _ => AMBER_LOW,
        };
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            canvas.set(x + dx, y + dy, color);
        }
    }
    canvas
}

fn write(
    path: &Path,
    frames: usize,
    delay: u16,
    draw: fn(usize) -> Canvas,
) -> Result<(), SpriteError> {
    let mut encoder = Encoder::new(
        BufWriter::new(File::create(path)?),
        SIZE,
        SIZE,
        PALETTE.as_flattened(),
    )?;
    encoder.set_repeat(Repeat::Infinite)?;
    for n in 0..frames {
        let mut frame = Frame::from_indexed_pixels(SIZE, SIZE, draw(n).scaled(), Some(CLEAR));
        frame.delay = delay;
        frame.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&frame)?;
    }
    Ok(())
}

fn main() -> Result<(), SpriteError> {
    let folder = std::env::args_os().nth(1).ok_or(SpriteError::Usage)?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    write(&folder.join("hatching.gif"), 24, 12, hatching)?;
    write(&folder.join("busy.gif"), 8, 10, busy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_has_the_full_size() {
        for (frames, draw) in [(24, hatching as fn(usize) -> Canvas), (8, busy)] {
            for n in 0..frames {
                let pixels = draw(n).scaled();
                assert_eq!(pixels.len(), usize::from(SIZE) * usize::from(SIZE));
                assert!(
                    pixels
                        .iter()
                        .all(|&color| usize::from(color) < PALETTE.len())
                );
            }
        }
    }
}
