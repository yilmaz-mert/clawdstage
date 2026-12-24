//! A small grid of big pixels, and the colours.

pub const SIZE: u16 = 256;

/// Letters are used in drawings ([`Canvas::art`]). The first entry is transparent.
const COLORS: [(char, [u8; 3]); 37] = [
    (' ', [0, 0, 0]),
    ('1', [0x17, 0x14, 0x2b]), // night
    ('2', [0x25, 0x20, 0x45]), // backdrop
    ('3', [0x35, 0x2f, 0x63]), // spotlight
    ('4', [0x0f, 0x0d, 0x1d]), // floor
    ('C', [0xd9, 0x77, 0x57]), // clay
    ('c', [0xb4, 0x58, 0x3b]),
    ('f', [0x8f, 0x4a, 0x3a]), // clay, far away
    ('e', [0x1a, 0x12, 0x10]), // eyes
    ('K', [0x3a, 0x3a, 0x42]), // charcoal
    ('W', [0xff, 0xff, 0xff]),
    ('w', [0xf4, 0xee, 0xdc]), // shell, cream
    ('u', [0xd3, 0xc8, 0xb4]),
    ('M', [0x35, 0xc2, 0xa5]), // mint
    ('m', [0x1f, 0x8f, 0x82]),
    ('b', [0x6f, 0xb7, 0xff]), // sky
    ('B', [0x3f, 0x6f, 0xd8]),
    ('O', [0xff, 0xa6, 0x2b]), // amber
    ('o', [0xc4, 0x6f, 0x1a]),
    ('S', [0x8d, 0x93, 0xa8]), // steel
    ('s', [0x4a, 0x4f, 0x66]),
    ('d', [0x0b, 0x0f, 0x14]), // screen
    ('R', [0xe0, 0x4a, 0x45]),
    ('r', [0x9c, 0x2b, 0x33]),
    ('G', [0x4c, 0xa8, 0x5c]),
    ('g', [0x2c, 0x6e, 0x42]),
    ('P', [0x7b, 0x4b, 0xb5]), // plum
    ('p', [0xb9, 0x9b, 0xea]),
    ('Y', [0xff, 0xd8, 0x4d]),
    ('y', [0xc9, 0x96, 0x2a]),
    ('N', [0xf4, 0x8f, 0xb1]), // pink
    ('T', [0xd2, 0xa6, 0x6e]), // tan
    ('t', [0x7a, 0x52, 0x30]),
    ('V', [0x9a, 0x98, 0x5e]), // olive
    ('v', [0x5f, 0x5e, 0x3a]),
    ('D', [0x2a, 0x6f, 0x9e]), // deep water
    ('n', [0x14, 0x3a, 0x5c]),
];

pub fn palette() -> Vec<u8> {
    COLORS.iter().flat_map(|(_, rgb)| *rgb).collect()
}

fn index(letter: char) -> u8 {
    COLORS
        .iter()
        .position(|(known, _)| *known == letter)
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or_default()
}

pub fn rgb(letter: char) -> [u8; 3] {
    COLORS
        .iter()
        .find(|(known, _)| *known == letter)
        .map_or([0; 3], |(_, rgb)| *rgb)
}

/// A square of `side` × `side` big pixels.
pub struct Canvas {
    side: i32,
    pixels: Vec<char>,
}

impl Canvas {
    pub fn new(side: i32) -> Self {
        let area = usize::try_from(side * side).unwrap_or_default();
        Self {
            side,
            pixels: vec![' '; area],
        }
    }

    /// A rounded dark tile with a spotlight falling on a stage floor.
    pub fn stage() -> Self {
        let mut canvas = Self::new(32);
        for y in 0..32_i32 {
            for x in 0..32_i32 {
                let corner = x.min(31 - x) + y.min(31 - y) < 3;
                let half_beam = 5 + y / 4;
                canvas.set(
                    x,
                    y,
                    match () {
                        () if corner => ' ',
                        () if y >= 27 => '4',
                        () if (2 * x - 31).abs() <= 2 * half_beam => '3',
                        () if y < 4 => '1',
                        () => '2',
                    },
                );
            }
        }
        canvas.rect(7, 27, 18, 1, '3');
        canvas
    }

    /// The same tile in one colour above the floor.
    pub fn backdrop(color: char, floor: char) -> Self {
        let mut canvas = Self::stage();
        canvas.flood(0, 0, 32, 27, color);
        canvas.flood(0, 27, 32, 5, floor);
        canvas
    }

    pub fn set(&mut self, x: i32, y: i32, color: char) {
        if (0..self.side).contains(&x)
            && (0..self.side).contains(&y)
            && let Some(pixel) = usize::try_from(y * self.side + x)
                .ok()
                .and_then(|at| self.pixels.get_mut(at))
        {
            *pixel = color;
        }
    }

    pub fn get(&self, x: i32, y: i32) -> char {
        usize::try_from(y * self.side + x)
            .ok()
            .and_then(|at| self.pixels.get(at))
            .copied()
            .unwrap_or(' ')
    }

    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: char) {
        for y in y..y + height {
            for x in x..x + width {
                self.set(x, y, color);
            }
        }
    }

    /// A drawing whose letters are colours; a space leaves the pixel alone.
    pub fn art(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (y, row) in (y..).zip(rows) {
            for (x, color) in (x..).zip(row.chars()) {
                if color != ' ' {
                    self.set(x, y, color);
                }
            }
        }
    }

    /// Every colour of `from` becomes the one at the same place in `to`.
    pub fn recolor(&mut self, from: &str, to: &str) {
        for pixel in &mut self.pixels {
            if let Some(color) = from
                .chars()
                .zip(to.chars())
                .find_map(|(from, to)| (from == *pixel).then_some(to))
            {
                *pixel = color;
            }
        }
    }

    /// Everything that is not a space in one colour.
    pub fn stamp(&mut self, x: i32, y: i32, rows: &[&str], color: char) {
        for (y, row) in (y..).zip(rows) {
            for (x, mark) in (x..).zip(row.chars()) {
                if mark != ' ' {
                    self.set(x, y, color);
                }
            }
        }
    }

    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), color: char) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).max(1);
        for n in 0..=steps {
            self.set(
                from.0 + (2 * n * dx + steps) / (2 * steps),
                from.1 + (2 * n * dy + steps) / (2 * steps),
                color,
            );
        }
    }

    /// Like [`Canvas::rect`], but the rounded corners of the tile stay clear.
    pub fn flood(&mut self, x: i32, y: i32, width: i32, height: i32, color: char) {
        for y in y..y + height {
            for x in x..x + width {
                if self.get(x, y) != ' ' {
                    self.set(x, y, color);
                }
            }
        }
    }

    pub fn scaled(&self) -> Vec<u8> {
        let size = i32::from(SIZE);
        let scale = size / self.side;
        (0..size)
            .flat_map(|y| (0..size).map(move |x| index(self.get(x / scale, y / scale))))
            .collect()
    }

    /// Letters used in a drawing that are no colour.
    #[cfg(test)]
    pub fn unknown(&self) -> Vec<char> {
        self.pixels
            .iter()
            .copied()
            .filter(|pixel| *pixel != ' ' && index(*pixel) == 0)
            .collect()
    }
}
