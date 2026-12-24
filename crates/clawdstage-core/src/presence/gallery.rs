//! Which of the many pictures is shown.

use std::collections::HashMap;

use crate::{event::Millis, random::Random, state::Skin};

/// `<skin>-<scene>-<outfit>`, one per line, sorted by scene; written by `spritegen` with the pictures.
const INDEX: &str = include_str!("../../../../assets/v1/index.txt");

/// A long step gets a new picture after this time.
const KEEP_FOR: Millis = 120_000;

const DAY: Millis = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture(&'static str);

impl Picture {
    pub fn file(self) -> String {
        format!("{}.gif", self.0)
    }

    /// What happens in it, whatever he wears.
    pub fn scene(self) -> &'static str {
        self.0.rsplit_once('-').map_or(self.0, |(scene, _)| scene)
    }

    fn outfit(self) -> &'static str {
        self.0.rsplit_once('-').map_or("", |(_, outfit)| outfit)
    }
}

#[derive(Debug)]
pub struct Gallery {
    random: Random,
    shown: Option<(Skin, Picture)>,
    since: Millis,
    /// The last scene of every skin, so that the next one is another.
    last: HashMap<&'static str, &'static str>,
}

impl Gallery {
    pub fn new(seed: u64) -> Self {
        Self {
            random: Random::new(seed),
            shown: None,
            since: 0,
            last: HashMap::new(),
        }
    }

    /// The next pick is a new picture, whatever the time.
    pub fn renew(&mut self) {
        self.shown = None;
    }

    /// The picture for now: a new one when the skin changes or the old one has been up long enough.
    pub fn pick(&mut self, skin: Skin, now: Millis) -> Picture {
        if let Some((shown, picture)) = self.shown
            && shown == skin
            && now.saturating_sub(self.since) < KEEP_FOR
        {
            return picture;
        }
        let key = skin.key();
        let last = self.last.get(key).copied();
        let pictures = pictures(skin, now);
        let scenes: Vec<&[Picture]> = pictures
            .chunk_by(|one, other| one.scene() == other.scene())
            .filter(|scene| scene.first().map(|picture| picture.scene()) != last)
            .collect();
        // The scene first: one with many outfits would come up too often otherwise.
        let picture = self
            .random
            .choose(&scenes)
            .copied()
            .and_then(|scene| self.random.choose(scene))
            .copied()
            .unwrap_or(Picture("thinking-hatching-plain"));
        self.last.insert(key, picture.scene());
        self.shown = Some((skin, picture));
        self.since = now;
        picture
    }
}

fn pictures(skin: Skin, now: Millis) -> Vec<Picture> {
    let month = month(now);
    INDEX
        .lines()
        .filter(|name| name.split('-').next() == Some(skin.key()))
        .map(Picture)
        .filter(|picture| match picture.outfit() {
            "santa" => month == 12,
            "ghost" => month == 10,
            _ => true,
        })
        .collect()
}

/// Of the year, from 1, in UTC. Counts from a March 1st, which puts the leap day at the end.
const fn month(now: Millis) -> u64 {
    let day = (now / DAY + 719_468) % 146_097;
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let from_march = (5 * day_of_year + 2) / 153;
    if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    }
}

#[cfg(test)]
pub fn all_scenes() -> Vec<&'static str> {
    let mut scenes: Vec<_> = INDEX.lines().map(|name| Picture(name).scene()).collect();
    scenes.dedup();
    scenes
}

#[cfg(test)]
mod tests {
    use super::*;

    const JANUARY_1970: Millis = 0;
    const CHRISTMAS_2026: Millis = 1_798_156_800_000;

    #[test]
    fn months() {
        for (day, expected) in [
            (0, 1),
            (30, 1),
            (31, 2),
            (58, 2),
            (59, 3),
            (364, 12),
            (365, 1),
            (789, 2),
            (790, 3),
        ] {
            assert_eq!(month(day * DAY), expected, "day {day}");
        }
        assert_eq!(month(CHRISTMAS_2026), 12);
    }

    #[test]
    fn every_skin_has_scenes_to_alternate_and_never_repeats_one() {
        let mut gallery = Gallery::new(3);
        for skin in Skin::ALL {
            let mut last = None;
            for turn in 0..200 {
                let picture = gallery.pick(skin, turn * KEEP_FOR);
                assert!(picture.0.starts_with(skin.key()), "{picture:?}");
                assert_ne!(Some(picture.scene()), last);
                assert_eq!(gallery.pick(skin, turn * KEEP_FOR + KEEP_FOR - 1), picture);
                last = Some(picture.scene());
            }
        }
    }

    #[test]
    fn some_clothes_have_a_season() {
        let wears = |now, outfit| {
            Skin::ALL
                .into_iter()
                .flat_map(|skin| pictures(skin, now))
                .any(|p| p.outfit() == outfit)
        };
        assert!(wears(CHRISTMAS_2026, "santa") && !wears(JANUARY_1970, "santa"));
        assert!(wears(CHRISTMAS_2026 - 70 * DAY, "ghost") && !wears(CHRISTMAS_2026, "ghost"));
    }

    #[test]
    fn the_index_matches_the_files() -> crate::AppResult<()> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/v1");
        for name in INDEX.lines() {
            assert!(folder.join(Picture(name).file()).is_file(), "{name}");
        }
        Ok(())
    }
}
