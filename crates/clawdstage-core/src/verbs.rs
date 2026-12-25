//! The playful words on the card. Our own list: the agent does not publish the one on its screen.

use crate::{event::Millis, random::Random, state::Skin};

/// Changing them costs one of the few updates Discord allows, so they stay at least this long.
const KEEP_FOR: Millis = 15_000;

/// The stars that Claude Code turns while it works, and two like them. Without its ✳: that one is an emoji
/// too, and could come out as a green box.
const STARS: [&str; 6] = ["✻", "✽", "✶", "✢", "❋", "✺"];

/// How often the words belong to the picture and not to the general list.
const PHRASES_PERCENT: u64 = 40;

const LONG_THOUGHT: Millis = 45_000;

const OWN: &[&str] = &[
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
    "Gardening",
    "Fermenting",
    "Wayfinding",
    "Puzzling",
    "Rummaging",
    "Embroidering",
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
    "Assembling",
    "Balancing",
    "Basting",
    "Beaming",
    "Birdwatching",
    "Blending",
    "Blooming",
    "Bookbinding",
    "Braiding",
    "Bubbling",
    "Budding",
    "Buttoning",
    "Candlemaking",
    "Carving",
    "Charting",
    "Chiseling",
    "Chopping",
    "Climbing",
    "Coasting",
    "Collaging",
    "Combing",
    "Composting",
    "Constructing",
    "Corkscrewing",
    "Crocheting",
    "Cross-stitching",
    "Cultivating",
    "Curling",
    "Dabbling",
    "Daisy-chaining",
    "Darning",
    "Decanting",
    "Deciphering",
    "Decoupaging",
    "Diagramming",
    "Dovetailing",
    "Drafting",
    "Dribbling",
    "Drumming",
    "Dusting",
    "Echoing",
    "Engraving",
    "Etching",
    "Experimenting",
    "Fiddling",
    "Filing",
    "Finessing",
    "Flipping",
    "Fluttering",
    "Folding",
    "Framing",
    "Galloping",
    "Gathering",
    "Gliding",
    "Glueing",
    "Grafting",
    "Grooving",
    "Harvesting",
    "Hiking",
    "Hopscotching",
    "Humming",
    "Hula-hooping",
    "Imagining",
    "Inching",
    "Inking",
    "Inventing",
    "Investigating",
    "Ironing",
    "Jigsawing",
    "Jotting",
    "Kayaking",
    "Kite-flying",
    "Labelling",
    "Lassoing",
    "Latching",
    "Leapfrogging",
    "Levelling",
    "Magnetizing",
    "Marinating",
    "Measuring",
    "Melding",
    "Mending",
    "Mixing",
    "Moonlighting",
    "Mulching",
    "Nesting",
    "Nibbling",
    "Nudging",
    "Oiling",
    "Orienteering",
    "Outlining",
    "Paddling",
    "Painting",
    "Paper-folding",
    "Patching",
    "Patchworking",
    "Pedalling",
    "Piecing",
    "Pirouetting",
    "Planting",
    "Plumbing",
    "Potting",
    "Prancing",
    "Prototyping",
    "Pruning",
    "Quilting",
    "Raking",
    "Refining",
    "Remixing",
    "Restoring",
    "Riffing",
    "Rigging",
    "Roasting",
    "Rowing",
    "Sailing",
    "Sanding",
    "Sawing",
    "Scaffolding",
    "Scribbling",
    "Seeding",
    "Sewing",
    "Shuffling",
    "Skating",
    "Skipping",
    "Sleuthing",
    "Snorkelling",
    "Sorting",
    "Spelunking",
    "Splicing",
    "Sprouting",
    "Stacking",
    "Stitching",
    "Strumming",
    "Surfing",
    "Swizzling",
    "Tap-dancing",
    "Tessellating",
    "Threading",
    "Tiptoeing",
    "Toasting",
    "Trailblazing",
    "Translating",
    "Treasure-hunting",
    "Trellising",
    "Tumbling",
    "Tunnelling",
    "Twirling",
    "Typesetting",
    "Unboxing",
    "Unfolding",
    "Unravelling",
    "Varnishing",
    "Waltzing",
    "Watercolouring",
    "Welding",
    "Whisking",
    "Whistling",
    "Winding",
    "Woodworking",
    "Yodelling",
    "Zigzagging",
    "Zooming",
    "Warming up",
    "Levelling up",
    "Chasing bugs",
    "Herding bytes",
    "Stacking blocks",
    "Connecting the dots",
    "Turning the crank",
    "Oiling the gears",
    "Reading the tea leaves",
    "Rolling up its sleeves",
    "Wiggling the wires",
    "Sharpening pencils",
    "Watering the plants",
    "Shaking the snow globe",
    "Sorting the socks",
    "Polishing the edges",
    "Untying the knot",
    "Taking the scenic route",
    "Making it click",
    "Winding the clock",
];

/// For a thought that takes its time.
const DEEP: &[&str] = &[
    "Deep in thought",
    "Lost in thought",
    "Still thinking",
    "Thinking about thinking",
    "Letting it simmer",
    "Going one level deeper",
    "Following the thread",
    "Almost had it",
];

/// By picture, as `spritegen` calls them.
const PHRASES: &[(&str, &[&str])] = &[
    (
        "thinking-hatching",
        &[
            "Hatching a plan",
            "Cracking the shell",
            "Peeking out",
            "Not quite hatched yet",
        ],
    ),
    (
        "thinking-idea",
        &[
            "Waiting for the spark",
            "Having a bright idea",
            "Flicking the switch",
            "Lighting up",
        ],
    ),
    (
        "thinking-duck",
        &[
            "Consulting the duck",
            "Explaining it to the duck",
            "The duck has a point",
            "Quacking the case",
        ],
    ),
    (
        "thinking-space",
        &[
            "Drifting among the stars",
            "Thinking in zero gravity",
            "Orbiting the problem",
        ],
    ),
    (
        "thinking-juggling",
        &[
            "Juggling ideas",
            "Keeping it all in the air",
            "Weighing three options",
        ],
    ),
    (
        "thinking-cauldron",
        &[
            "Brewing something up",
            "Stirring the pot",
            "Adding a pinch of logic",
        ],
    ),
    (
        "thinking-chess",
        &[
            "Thinking three moves ahead",
            "Pondering a gambit",
            "Moving the queen",
            "Check, and nearly mate",
        ],
    ),
    (
        "thinking-domino",
        &[
            "Setting up the dominoes",
            "Giving it a little push",
            "One thing leads to another",
        ],
    ),
    (
        "coding-laptop",
        &[
            "Typing furiously",
            "Whittling brackets",
            "Minding the semicolons",
            "Making the keys rattle",
        ],
    ),
    (
        "coding-cooking",
        &[
            "Flipping braces",
            "Seasoning the code",
            "Frying a fresh function",
            "Tasting the syntax",
        ],
    ),
    (
        "coding-bricks",
        &[
            "Laying bricks",
            "Building it up",
            "Stacking functions",
            "Mixing the mortar",
        ],
    ),
    (
        "coding-knitting",
        &[
            "Knitting functions",
            "Picking up a dropped stitch",
            "Untangling the yarn",
            "Purling two",
        ],
    ),
    (
        "coding-forging",
        &[
            "Forging a fix",
            "Hammering it out",
            "Striking while it's hot",
            "Bending it into shape",
        ],
    ),
    (
        "coding-painting",
        &[
            "Painting with braces",
            "Adding a splash of colour",
            "Working on a masterpiece",
            "Stepping back to look",
        ],
    ),
    (
        "coding-gardening",
        &[
            "Watering the seedlings",
            "Growing a feature",
            "Pulling out the weeds",
            "Watching it bloom",
        ],
    ),
    (
        "exploring-magnifier",
        &[
            "Following footprints",
            "Dusting for prints",
            "Looking closer",
            "Reading the fine print",
        ],
    ),
    (
        "exploring-net",
        &[
            "Chasing a bug",
            "Almost caught it",
            "Swinging the net",
            "It went that way",
        ],
    ),
    (
        "exploring-diving",
        &[
            "Diving into the code",
            "Going below the surface",
            "Asking the fish",
            "Holding its breath",
        ],
    ),
    (
        "exploring-map",
        &[
            "Following the dotted line",
            "X marks the spot",
            "Unfolding the map",
            "Turning left at the palm",
        ],
    ),
    (
        "exploring-mining",
        &[
            "Digging deeper",
            "Striking gold",
            "Mining for clues",
            "Finding a gem",
        ],
    ),
    (
        "exploring-telescope",
        &[
            "Scanning the sky",
            "Looking far ahead",
            "Spotting a shooting star",
            "Adjusting the focus",
        ],
    ),
    (
        "exploring-submarine",
        &[
            "Diving in a submarine",
            "Twenty thousand lines deep",
            "Peering through the porthole",
            "Up periscope",
        ],
    ),
    (
        "terminal-console",
        &[
            "Feeding the console",
            "Talking to the shell",
            "Watching the cursor blink",
            "Pressing Enter",
        ],
    ),
    (
        "terminal-button",
        &[
            "Pressing the big button",
            "What does this one do",
            "Pushing it",
            "Boop",
        ],
    ),
    (
        "terminal-dumbbell",
        &[
            "Doing the heavy lifting",
            "One more rep",
            "Flexing the CPU",
            "Lifting with its legs",
        ],
    ),
    (
        "terminal-rocket",
        &[
            "Counting down",
            "Ready for liftoff",
            "Lighting the engines",
            "Leaving the pad",
        ],
    ),
    (
        "terminal-treadmill",
        &[
            "Running it",
            "Going the distance",
            "Picking up the pace",
            "Running in place",
        ],
    ),
    (
        "terminal-dj",
        &[
            "Spinning the records",
            "Dropping the beat",
            "Mixing up a build",
            "Turning it up",
        ],
    ),
    (
        "swarm-crowd",
        &[
            "Many legs make light work",
            "Calling in friends",
            "Dividing the work",
            "All together now",
        ],
    ),
    (
        "swarm-herding",
        &[
            "Herding the little ones",
            "Rounding them up",
            "Counting heads",
            "Keeping them in line",
        ],
    ),
    (
        "swarm-conga",
        &[
            "Doing the conga",
            "Passing the baton",
            "Forming a line",
            "Dancing in step",
        ],
    ),
    (
        "swarm-pyramid",
        &[
            "Standing on shoulders",
            "Building a pyramid",
            "Holding still up there",
        ],
    ),
    (
        "swarm-conductor",
        &[
            "Conducting the orchestra",
            "Taking it from the top",
            "Finding the harmony",
        ],
    ),
    (
        "swarm-rowing",
        &[
            "All in the same boat",
            "Rowing in time",
            "Stroke, stroke, stroke",
        ],
    ),
    (
        "swarm-tug",
        &["Pulling together", "Heave-ho", "Pulling some strings"],
    ),
    (
        "waiting-question",
        &[
            "Has a question",
            "Needs a nod",
            "Raising a hand",
            "Waiting for an answer",
        ],
    ),
    (
        "waiting-bell",
        &[
            "Ringing the bell",
            "Anyone at the desk?",
            "Waiting for a yes",
            "Ding ding",
        ],
    ),
    (
        "waiting-fishing",
        &[
            "Fishing for an answer",
            "Waiting for a bite",
            "Being very patient",
        ],
    ),
    (
        "waiting-hourglass",
        &["Watching the sand", "Waiting for your call", "Your move"],
    ),
    (
        "waiting-bus",
        &[
            "Waiting for the bus",
            "Was that the right one?",
            "The next one, surely",
        ],
    ),
    (
        "reporting-report",
        &[
            "All done",
            "Handing in the report",
            "Checked twice",
            "Signed and delivered",
        ],
    ),
    (
        "reporting-trophy",
        &["Nailed it", "Taking the cup home", "A personal best"],
    ),
    (
        "reporting-gift",
        &["Delivered", "Unwrapping the result", "Something for you"],
    ),
    (
        "reporting-disco",
        &[
            "Doing the happy dance",
            "Dancing it off",
            "Done, music please",
        ],
    ),
    (
        "reporting-fireworks",
        &[
            "Finished with a bang",
            "Lighting the fireworks",
            "Time to celebrate",
        ],
    ),
    (
        "reporting-balloon",
        &[
            "Up, up and away",
            "Floating on success",
            "Enjoying the view",
        ],
    ),
    (
        "idle-sleeping",
        &[
            "Having a nap",
            "Recharging",
            "Do not disturb",
            "Dreaming of clean diffs",
        ],
    ),
    (
        "idle-mug",
        &["Coffee break", "Sipping something warm", "Back in a minute"],
    ),
    (
        "idle-cloud",
        &["Head in the clouds", "Floating along", "On cloud nine"],
    ),
    (
        "idle-beach",
        &["Out of office", "Soaking up the sun", "Toes in the sand"],
    ),
    (
        "idle-campfire",
        &[
            "Toasting marshmallows",
            "Sitting by the fire",
            "Telling ghost stories",
        ],
    ),
    (
        "idle-reading",
        &[
            "One more chapter",
            "Curled up with a book",
            "Lost in a good story",
        ],
    ),
    (
        "idle-arcade",
        &["Going for the high score", "Insert coin", "One last game"],
    ),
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
    /// Whether the phrases for the pictures may be used while the agent works.
    phrases: bool,
    random: Random,
    current: String,
    star: &'static str,
    since: Millis,
    shown: Option<(Skin, &'static str)>,
    skin_since: Millis,
}

impl Verbs {
    pub fn new(custom: CustomVerbs, seed: u64) -> Self {
        let own = OWN.iter().map(|word| (*word).to_owned());
        let (words, phrases) = match custom {
            CustomVerbs::Replace(words) if !words.is_empty() => (words, false),
            CustomVerbs::Append(words) => (own.chain(words).collect(), true),
            CustomVerbs::None | CustomVerbs::Replace(_) => (own.collect(), true),
        };
        Self {
            words,
            phrases,
            random: Random::new(seed),
            current: String::new(),
            star: STARS[0],
            since: 0,
            shown: None,
            skin_since: 0,
        }
    }

    /// The words for now, fitting the picture. While nothing is being done they stay as long as it does.
    pub fn pick(&mut self, skin: Skin, scene: &'static str, now: Millis) -> &str {
        let old = skin.is_busy() && now.saturating_sub(self.since) >= KEEP_FOR;
        if self.shown != Some((skin, scene)) || old {
            if self.shown.is_none_or(|(shown, _)| shown != skin) {
                self.skin_since = now;
            }
            self.shown = Some((skin, scene));
            self.since = now;
            if let Some(next) = self.next(skin, scene, now) {
                self.current = next;
            }
            let others: Vec<_> = STARS
                .into_iter()
                .filter(|star| *star != self.star)
                .collect();
            self.star = self.random.choose(&others).copied().unwrap_or(self.star);
        }
        &self.current
    }

    /// The star that goes with the words. It only turns with them, for a turn alone would cost an update.
    pub const fn star(&self) -> &'static str {
        self.star
    }

    /// Never the words that are up already, unless there are no others.
    fn next(&mut self, skin: Skin, scene: &str, now: Millis) -> Option<String> {
        let phrases = PHRASES
            .iter()
            .find(|(name, _)| *name == scene)
            .map_or(&[][..], |(_, phrases)| phrases);
        let long = skin == Skin::Thinking && now.saturating_sub(self.skin_since) >= LONG_THOUGHT;
        let chosen = if !skin.is_busy() || (self.phrases && self.random.percent(PHRASES_PERCENT)) {
            Some(if long { DEEP } else { phrases })
        } else {
            None
        };
        let others: Vec<&str> = match chosen {
            Some(phrases) => phrases
                .iter()
                .copied()
                .filter(|words| *words != self.current)
                .collect(),
            None => self
                .words
                .iter()
                .map(String::as_str)
                .filter(|words| *words != self.current)
                .collect(),
        };
        self.random.choose(&others).map(|words| (*words).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presence::all_scenes;

    const SCENE: &str = "coding-laptop";

    #[test]
    fn words_stay_until_the_picture_or_the_time_changes() {
        let mut verbs = Verbs::new(CustomVerbs::None, 7);
        let first = verbs.pick(Skin::Coding, SCENE, 100_000).to_owned();
        assert_eq!(verbs.pick(Skin::Coding, SCENE, 114_999), first);
        let second = verbs.pick(Skin::Coding, SCENE, 115_000).to_owned();
        assert_ne!(second, first);
        assert_ne!(verbs.pick(Skin::Coding, "coding-bricks", 115_001), second);
    }

    #[test]
    fn the_star_turns_with_the_words() {
        let mut verbs = Verbs::new(CustomVerbs::None, 7);
        let mut stars: Vec<&str> = Vec::new();
        for n in 1..=60 {
            verbs.pick(Skin::Coding, SCENE, n * KEEP_FOR);
            let star = verbs.star();
            verbs.pick(Skin::Coding, SCENE, n * KEEP_FOR + 1);
            assert_eq!(verbs.star(), star, "no update for a star alone");
            assert_ne!(stars.last(), Some(&star));
            stars.push(star);
        }
        assert!(STARS.iter().all(|star| stars.contains(star)));
    }

    #[test]
    fn a_break_keeps_its_words_and_they_fit() {
        let mut verbs = Verbs::new(CustomVerbs::Replace(vec!["Moonwalking".to_owned()]), 7);
        let first = verbs.pick(Skin::Idle, "idle-mug", 0).to_owned();
        assert_ne!(first, "Moonwalking");
        assert_eq!(verbs.pick(Skin::Idle, "idle-mug", 100_000), first);
    }

    #[test]
    fn a_long_thought_says_so() {
        let mut verbs = Verbs::new(CustomVerbs::None, 7);
        let mut said = |from: Millis| {
            (from..from + 100)
                .any(|n| DEEP.contains(&verbs.pick(Skin::Thinking, "thinking-duck", n * KEEP_FOR)))
        };
        assert!(said(0));
        let mut verbs = Verbs::new(CustomVerbs::None, 7);
        for n in 0..3 {
            assert!(!DEEP.contains(&verbs.pick(Skin::Thinking, "thinking-duck", n * KEEP_FOR)));
        }
    }

    #[test]
    fn the_users_words_are_added_or_replace_ours() {
        let words = || vec!["Moonwalking".to_owned()];
        let mut replaced = Verbs::new(CustomVerbs::Replace(words()), 1);
        for n in 0..20 {
            assert_eq!(
                replaced.pick(Skin::Coding, SCENE, n * KEEP_FOR),
                "Moonwalking"
            );
        }
        assert_eq!(
            Verbs::new(CustomVerbs::Append(words()), 1).words.len(),
            OWN.len() + 1
        );
        assert_eq!(
            Verbs::new(CustomVerbs::Replace(vec![]), 1).words.len(),
            OWN.len()
        );
    }

    #[test]
    fn every_picture_has_phrases_and_all_words_are_short_and_different() {
        let scenes: Vec<_> = PHRASES.iter().map(|(scene, _)| *scene).collect();
        assert_eq!(scenes, all_scenes());
        let phrases = PHRASES.iter().flat_map(|(_, phrases)| *phrases);
        let mut all: Vec<_> = OWN.iter().chain(DEEP).chain(phrases).copied().collect();
        assert!(
            all.iter()
                .all(|words| !words.is_empty() && words.chars().count() <= 30)
        );
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}
