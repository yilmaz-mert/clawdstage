//! Draws the animated pixel art: `spritegen <folder>`.
//!
//! The first frame of every animation works as a still picture, for clients that do not animate.

mod badges;
mod canvas;
mod clawd;
mod scenes;

use std::{
    fs::File,
    io::{self, BufWriter},
    path::Path,
};

use canvas::{Canvas, SIZE, palette};
use clawd::Dress;
use gif::{Encoder, Frame, Repeat};
use scenes::{SCENES, Scene};

#[derive(Debug, thiserror::Error)]
enum SpriteError {
    #[error("usage: spritegen <folder>")]
    Usage,
    #[error("a drawing thread panicked")]
    Panicked,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Gif(#[from] gif::EncodingError),
}

type Badge = fn(usize) -> Canvas;

/// Name, number of frames, hundredths of a second per frame.
const BADGES: [(&str, usize, u16, Badge); 3] = [
    ("busy", 8, 12, badges::busy),
    ("team", 12, 12, badges::team),
    ("done", 20, 10, badges::done),
];

fn write(
    path: &Path,
    frames: usize,
    delay: u16,
    draw: impl Fn(usize) -> Canvas,
) -> Result<(), SpriteError> {
    let mut encoder = Encoder::new(BufWriter::new(File::create(path)?), SIZE, SIZE, &palette())?;
    encoder.set_repeat(Repeat::Infinite)?;
    for n in 0..frames {
        let mut frame = Frame::from_indexed_pixels(SIZE, SIZE, draw(n).scaled(), Some(0));
        frame.delay = delay;
        frame.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&frame)?;
    }
    Ok(())
}

/// Every outfit of one scene; returns their names, one per line.
fn write_scene(folder: &Path, scene: &Scene) -> Result<String, SpriteError> {
    let mut names = String::new();
    for outfit in scene.outfits.iter().copied() {
        let name = format!("{}-{}-{}", scene.skin, scene.name, outfit.name());
        write(
            &folder.join(format!("{name}.gif")),
            scene.frames,
            scene.delay,
            |frame| (scene.draw)(Dress { outfit, frame }),
        )?;
        names.push_str(&name);
        names.push('\n');
    }
    Ok(names)
}

/// One GIF per scene and outfit, the badges, and `index.txt`, from which the app picks.
fn main() -> Result<(), SpriteError> {
    let folder = std::env::args_os().nth(1).ok_or(SpriteError::Usage)?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    for (name, frames, delay, draw) in BADGES {
        write(&folder.join(format!("{name}.gif")), frames, delay, draw)?;
    }
    let mut index = String::new();
    for some in SCENES.chunks(8) {
        let written: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = some
                .iter()
                .map(|scene| scope.spawn(|| write_scene(folder, scene)))
                .collect();
            threads
                .into_iter()
                .map(std::thread::ScopedJoinHandle::join)
                .collect()
        });
        for names in written {
            index.push_str(&names.map_err(|_| SpriteError::Panicked)??);
        }
    }
    std::fs::write(folder.join("index.txt"), index)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_use_known_colors_and_come_round() {
        for scene in &SCENES {
            assert!(scene.frames.is_multiple_of(8), "{}", scene.name);
            for outfit in scene.outfits.iter().copied() {
                for frame in 0..scene.frames {
                    let canvas = (scene.draw)(Dress { outfit, frame });
                    assert!(
                        canvas.unknown().is_empty(),
                        "{} {outfit:?}: {:?}",
                        scene.name,
                        canvas.unknown()
                    );
                }
            }
        }
    }
}
