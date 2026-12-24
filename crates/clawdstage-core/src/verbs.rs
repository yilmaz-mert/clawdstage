//! The playful word on the card. Our own list: the agent does not publish the one on its screen.

use crate::{event::Millis, state::Skin};

/// Changing it costs one of the few updates Discord allows, so it stays at least this long.
const KEEP_FOR: Millis = 15_000;

const OWN: [&str; 48] = [
    "Hatching",
    "Evolving",
    "Brewing",
    "Tinkering",
    "Untangling",
    "Daydreaming",
    "Doodling",
    "Whittling",
    "Juggling",
    "Foraging",
    "Polishing",
    "Sketching",
    "Stargazing",
    "Beachcombing",
    "Woolgathering",
    "Soldering",
    "Knitting",
    "Gardening",
    "Fermenting",
    "Origami-folding",
    "Wayfinding",
    "Lockpicking",
    "Puzzling",
    "Rummaging",
    "Embroidering",
    "Stacking blocks",
    "Chasing bugs",
    "Herding bytes",
    "Warming up",
    "Tuning",
    "Kneading",
    "Sifting",
    "Excavating",
    "Navigating",
    "Plotting",
    "Unscrambling",
    "Weaving",
    "Sculpting",
    "Buffing",
    "Rehearsing",
    "Improvising",
    "Beekeeping",
    "Mapmaking",
    "Storyboarding",
    "Tidying",
    "Calibrating",
    "Stirring",
    "Leveling up",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CustomVerbs {
    #[default]
    None,
    Append(Vec<String>),
    Replace(Vec<String>),
}

#[derive(Debug)]
pub struct Verbs {
    words: Vec<String>,
    current: usize,
    since: Millis,
    skin: Option<Skin>,
    random: u64,
}

impl Verbs {
    pub fn new(custom: CustomVerbs, seed: u64) -> Self {
        let own = OWN.iter().map(|word| (*word).to_owned());
        let words = match custom {
            CustomVerbs::Replace(words) if !words.is_empty() => words,
            CustomVerbs::Append(words) => own.chain(words).collect(),
            CustomVerbs::None | CustomVerbs::Replace(_) => own.collect(),
        };
        Self {
            words,
            current: 0,
            since: 0,
            skin: None,
            random: seed,
        }
    }

    /// The word for now: a new one when the skin changes or the old one has been up long enough.
    pub fn pick(&mut self, skin: Skin, now: Millis) -> &str {
        if self.skin != Some(skin) || now.saturating_sub(self.since) >= KEEP_FOR {
            self.skin = Some(skin);
            self.since = now;
            // A step of 1..len never lands on the same word again.
            let others = u64::try_from(self.words.len())
                .unwrap_or(1)
                .saturating_sub(1)
                .max(1);
            let step = usize::try_from(self.next_random() % others).unwrap_or_default() + 1;
            self.current = (self.current + step) % self.words.len().max(1);
        }
        self.words
            .get(self.current)
            .map_or("Working", String::as_str)
    }

    /// SplitMix64: plenty for picking words.
    fn next_random(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_stays_until_the_skin_or_the_time_changes() {
        let mut verbs = Verbs::new(CustomVerbs::None, 7);
        let first = verbs.pick(Skin::Thinking, 100_000).to_owned();
        assert_eq!(verbs.pick(Skin::Thinking, 114_999), first);
        let second = verbs.pick(Skin::Thinking, 115_000).to_owned();
        assert_ne!(second, first);
        assert_ne!(verbs.pick(Skin::Coding, 115_001), second);
    }

    #[test]
    fn the_users_words_are_added_or_replace_ours() {
        let words = || vec!["Moonwalking".to_owned()];
        assert_eq!(
            Verbs::new(CustomVerbs::Replace(words()), 1).pick(Skin::Coding, 0),
            "Moonwalking"
        );
        assert_eq!(
            Verbs::new(CustomVerbs::Append(words()), 1).words.len(),
            OWN.len() + 1
        );
        assert_eq!(
            Verbs::new(CustomVerbs::Replace(vec![]), 1).words.len(),
            OWN.len()
        );
    }
}
