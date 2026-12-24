//! What Clawd does. The floor starts at row 27, so he stands at `y = 14`; the highest hats are 7 rows.

use crate::{
    canvas::Canvas,
    clawd::{
        Dress,
        Eyes::{self, Closed, Happy, Look},
        Outfit::{self, *},
        Pose, clawd, small_clawd,
    },
};

pub struct Scene {
    /// The activity it stands for, as the app calls it.
    pub skin: &'static str,
    pub name: &'static str,
    /// A multiple of 8, so that clothes that move come round as well.
    pub frames: usize,
    /// Hundredths of a second per frame.
    pub delay: u16,
    pub draw: fn(Dress) -> Canvas,
    pub outfits: &'static [Outfit],
}

const fn scene(
    skin: &'static str,
    name: &'static str,
    (frames, delay): (usize, u16),
    draw: fn(Dress) -> Canvas,
    outfits: &'static [Outfit],
) -> Scene {
    Scene {
        skin,
        name,
        frames,
        delay,
        draw,
        outfits,
    }
}

pub const SCENES: [Scene; 41] = [
    scene(
        "thinking",
        "hatching",
        (24, 12),
        hatching,
        &[Plain, Party, Dino, Propeller, Wizard, Crown, Flowers],
    ),
    scene(
        "thinking",
        "idea",
        (24, 12),
        idea,
        &[Plain, Graduate, Beanie, Golden],
    ),
    scene(
        "thinking",
        "duck",
        (24, 14),
        duck,
        &[Plain, Detective, Headphones, Cat],
    ),
    scene("thinking", "space", (24, 14), space, &[Astronaut]),
    scene(
        "thinking",
        "juggling",
        (24, 10),
        juggling,
        &[Plain, Party, TopHat, Propeller],
    ),
    scene(
        "thinking",
        "cauldron",
        (16, 12),
        cauldron,
        &[Wizard, Viking, Ghost],
    ),
    scene(
        "coding",
        "laptop",
        (24, 12),
        laptop,
        &[
            Plain, Headphones, Beanie, Sunglasses, Cat, Ninja, Propeller, Wizard, Santa, Pirate,
            Midnight,
        ],
    ),
    scene("coding", "cooking", (16, 11), cooking, &[Chef, Plain]),
    scene(
        "coding",
        "bricks",
        (32, 12),
        bricks,
        &[HardHat, Plain, Knight],
    ),
    scene(
        "coding",
        "knitting",
        (24, 13),
        knitting,
        &[Plain, Flowers, Nightcap, Santa],
    ),
    scene(
        "coding",
        "forging",
        (8, 12),
        forging,
        &[Viking, Knight, Plain],
    ),
    scene(
        "exploring",
        "magnifier",
        (24, 12),
        magnifier,
        &[Detective, Plain, Dino, Graduate],
    ),
    scene("exploring", "net", (16, 13), net, &[Flowers, Plain, Cowboy]),
    scene(
        "exploring",
        "diving",
        (32, 12),
        diving,
        &[Plain, Golden, Crown],
    ),
    scene(
        "exploring",
        "map",
        (24, 14),
        map,
        &[Pirate, Plain, Cowboy, Detective],
    ),
    scene("exploring", "mining", (8, 13), mining, &[Miner, HardHat]),
    scene(
        "exploring",
        "telescope",
        (24, 13),
        telescope,
        &[Wizard, Nightcap, Plain, Astronaut],
    ),
    scene(
        "terminal",
        "console",
        (16, 14),
        console,
        &[Plain, Headphones, Sunglasses, Cat, Ninja, Crown, Santa],
    ),
    scene(
        "terminal",
        "button",
        (16, 12),
        button,
        &[Plain, HardHat, Astronaut, Dino],
    ),
    scene(
        "terminal",
        "dumbbell",
        (16, 13),
        dumbbell,
        &[Sweatband, Plain, Viking],
    ),
    scene(
        "terminal",
        "rocket",
        (24, 11),
        rocket,
        &[Astronaut, HardHat, Plain, Sunglasses],
    ),
    scene(
        "terminal",
        "treadmill",
        (8, 10),
        treadmill,
        &[Sweatband, Ninja, Dino, Headphones],
    ),
    scene(
        "swarm",
        "crowd",
        (8, 14),
        crowd,
        &[Plain, HardHat, Party, Santa],
    ),
    scene("swarm", "herding", (24, 12), herding, &[Cowboy, Viking]),
    scene("swarm", "conga", (24, 11), conga, &[Party]),
    scene("swarm", "pyramid", (16, 13), pyramid, &[Plain, Crown]),
    scene("swarm", "conductor", (16, 13), conductor, &[TopHat, Wizard]),
    scene(
        "waiting",
        "question",
        (16, 14),
        question,
        &[
            Plain, Detective, Cat, Propeller, Crown, Beanie, Santa, Ghost,
        ],
    ),
    scene("waiting", "bell", (16, 12), bell, &[Plain, TopHat, Chef]),
    scene(
        "waiting",
        "fishing",
        (24, 15),
        fishing,
        &[Plain, Beanie, Cowboy, Pirate],
    ),
    scene(
        "waiting",
        "hourglass",
        (24, 16),
        hourglass,
        &[Wizard, Plain, Midnight],
    ),
    scene(
        "reporting",
        "report",
        (24, 10),
        report,
        &[Plain, Graduate, Sunglasses, TopHat, Chef, Golden, Santa],
    ),
    scene(
        "reporting",
        "trophy",
        (24, 10),
        trophy,
        &[Plain, Crown, Knight, Sweatband],
    ),
    scene("reporting", "gift", (24, 12), gift, &[Party, Plain, Santa]),
    scene(
        "reporting",
        "disco",
        (16, 12),
        disco,
        &[Sunglasses, Party, Headphones, Dino],
    ),
    scene(
        "reporting",
        "fireworks",
        (24, 12),
        fireworks,
        &[Plain, Crown, Viking],
    ),
    scene(
        "idle",
        "sleeping",
        (24, 20),
        sleeping,
        &[Nightcap, Plain, Cat, Dino, Santa],
    ),
    scene(
        "idle",
        "mug",
        (24, 15),
        mug,
        &[Plain, Scarf, Beanie, Graduate],
    ),
    scene(
        "idle",
        "cloud",
        (24, 20),
        cloud,
        &[Nightcap, Plain, Midnight],
    ),
    scene("idle", "beach", (24, 16), beach, &[Sunglasses, Flowers]),
    scene(
        "idle",
        "campfire",
        (24, 14),
        campfire,
        &[Cowboy, Scarf, Ghost],
    ),
];

/// The value for this frame, going round.
pub fn turn(table: &[i32], frame: usize) -> i32 {
    table
        .get(frame % table.len().max(1))
        .copied()
        .unwrap_or_default()
}

fn blink(dress: Dress, at: usize, open: Eyes) -> Eyes {
    if dress.frame == at { Closed } else { open }
}

fn time(dress: Dress) -> i32 {
    i32::try_from(dress.frame).unwrap_or_default()
}

/// Colourful paper falling, round after 24 frames.
fn confetti(canvas: &mut Canvas, time: i32) {
    for (n, (x, color)) in (0..).zip([
        (3, 'M'),
        (8, 'O'),
        (13, 'b'),
        (17, 'W'),
        (27, 'N'),
        (29, 'O'),
        (23, 'M'),
    ]) {
        canvas.set(x + (time / 2 + n) % 2, (time + n * 5) % 24, color);
    }
}

fn stars(canvas: &mut Canvas, time: i32) {
    for (n, (x, y)) in (0..).zip([
        (4, 5),
        (9, 2),
        (15, 4),
        (21, 2),
        (28, 6),
        (2, 13),
        (29, 15),
        (25, 11),
        (12, 8),
    ]) {
        let color = if (time / 2 + n * 3) % 8 == 0 {
            'W'
        } else {
            'S'
        };
        canvas.set(x, y, color);
    }
}

/// He keeps coming out of the egg; whatever he wears sits where its lid was.
fn hatching(dress: Dress) -> Canvas {
    let up = turn(
        &[
            5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 4, 3, 2, 1, 1, 1, 1, 1, 1, 1, 2, 3, 4, 5,
        ],
        dress.frame,
    );
    let sway = turn(
        &[
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, 1, -1, 1, 0, 0, 0, 0, 0, 0,
        ],
        dress.frame,
    );
    let mut canvas = Canvas::stage();
    let y = 17 - up;
    let eyes = if up < 3 {
        Closed
    } else {
        blink(dress, 5, Look(0, 0))
    };
    clawd(&mut canvas, 8 + sway, y, Pose::new(eyes), dress);
    if dress.outfit == Plain {
        for (row, half) in (0..).zip([3, 5, 6, 7, 7]) {
            canvas.rect(16 - half + sway, y - 4 + row, 2 * half, 1, 'w');
            canvas.rect(14 + half + sway, y - 4 + row, 2, 1, 'u');
        }
        canvas.rect(12 + sway, y - 2, 2, 2, 'M');
    }
    // His legs stay inside.
    canvas.rect(7, 27, 18, 1, '3');
    canvas.rect(7, 28, 18, 3, '4');
    for (row, half) in (0..).zip([10, 10, 10, 9, 9, 8, 7]) {
        for x in -half..half {
            // The broken edge.
            if row > 0 || (x + 20) % 4 < 2 {
                canvas.set(
                    16 + x + sway,
                    20 + row,
                    if x >= half - 2 { 'u' } else { 'w' },
                );
            }
        }
    }
    canvas.rect(10 + sway, 22, 3, 2, 'M');
    canvas.rect(19 + sway, 23, 2, 2, 'M');
    canvas
}

/// A bulb that flickers, then lights up.
fn idea(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let lit = matches!(dress.frame, 7 | 10..=21);
    let eyes = if lit {
        Look(1, -1)
    } else {
        blink(dress, 3, Look(1, 0))
    };
    let arm = if lit { 3 } else { 0 };
    clawd(&mut canvas, 3, 14, Pose::new(eyes).arms(0, arm), dress);
    let glass = [
        "  ###  ", " ##### ", "#######", "#######", " ##### ", "  ###  ",
    ];
    canvas.stamp(22, 4, &glass, if lit { 'Y' } else { 's' });
    canvas.rect(24, 5, 1, 2, if lit { 'W' } else { 'S' });
    canvas.rect(24, 10, 3, 1, 'S');
    canvas.rect(24, 11, 3, 1, 'K');
    if lit && dress.frame % 4 < 3 {
        for ray in [
            (25, 1),
            (20, 2),
            (30, 2),
            (19, 7),
            (31, 7),
            (20, 11),
            (30, 11),
        ] {
            canvas.set(ray.0, ray.1, 'Y');
        }
    }
    canvas
}

/// Explaining it to a rubber duck, which has thoughts of its own.
fn duck(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let talks = dress.frame < 12;
    let arm = if talks {
        turn(&[0, 1, 2, 1], dress.frame)
    } else {
        0
    };
    clawd(
        &mut canvas,
        2,
        14,
        Pose::new(blink(dress, 15, Look(1, 1))).arms(0, arm),
        dress,
    );
    let nod = i32::from(!talks && dress.frame % 4 < 2);
    canvas.art(21, 20 + nod, &["  YYY   ", "  eYY   ", "OOYYY  Y"]);
    canvas.art(21, 23, &["  YYY YY", " YYYYYYY", " YYYYYY ", "  yyyy  "]);
    if !talks {
        canvas.rect(20, 11, 10, 5, 'W');
        canvas.rect(24, 16, 2, 1, 'W');
        for dot in 0..time(dress) / 3 - 3 {
            canvas.rect(22 + 3 * dot, 13, 1, 1, 'e');
        }
    }
    canvas
}

/// Adrift between the stars.
fn space(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '1');
    stars(&mut canvas, time(dress));
    for (row, half) in (0..).zip([2, 4, 5, 5, 4, 2]) {
        canvas.rect(25 - half, 23 + row, 2 * half, 1, 'P');
    }
    canvas.line((18, 28), (31, 24), 'p');
    let bob = turn(&[0, 0, 1, 1, 2, 2, 2, 1, 1, 0, 0, 0], dress.frame);
    let wave = turn(&[2, 3, 4, 3, 2, 1], dress.frame);
    clawd(
        &mut canvas,
        6,
        8 + bob,
        Pose::new(blink(dress, 9, Look(0, 0))).arms(1, wave),
        dress,
    );
    canvas
}

/// Three balls.
fn juggling(dress: Dress) -> Canvas {
    const PATH: [(i32, i32); 12] = [
        (25, 16),
        (25, 11),
        (23, 6),
        (20, 3),
        (16, 2),
        (12, 3),
        (8, 6),
        (6, 11),
        (6, 16),
        (11, 21),
        (16, 22),
        (21, 21),
    ];
    let mut canvas = Canvas::stage();
    let look = turn(&[1, 0, -1, 0], dress.frame);
    let arm = turn(&[0, 1, 2, 1], dress.frame);
    clawd(
        &mut canvas,
        8,
        14,
        Pose::new(Look(look, -1)).arms(arm, 2 - arm),
        dress,
    );
    for (n, color) in ['M', 'O', 'b'].into_iter().enumerate() {
        if let Some((x, y)) = PATH.get((dress.frame + 4 * n) % 12) {
            canvas.rect(x - 1, y - 1, 3, 3, color);
            canvas.set(x - 1, y - 1, 'W');
        }
    }
    canvas
}

/// Something is brewing.
fn cauldron(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let stir = turn(&[0, 1, 2, 2, 2, 1, 0, 0], dress.frame);
    clawd(
        &mut canvas,
        7,
        9,
        Pose::new(blink(dress, 11, Look(0, 1))).arms(0, stir),
        dress,
    );
    canvas.line((24 - stir, 10), (22 - stir, 19), 't');
    canvas.rect(6, 19, 20, 2, 'S');
    canvas.rect(8, 19, 16, 1, 'M');
    for (row, half) in (0..).zip([9, 10, 10, 9, 8]) {
        canvas.rect(16 - half, 21 + row, 2 * half, 1, 'K');
    }
    canvas.rect(8, 22, 1, 3, 'S');
    canvas.rect(9, 26, 2, 1, 'K');
    canvas.rect(21, 26, 2, 1, 'K');
    for (n, x) in (0..).zip([3, 28, 5, 26]) {
        let rise = (time(dress) + 4 * n) % 16;
        let size = if rise < 8 { 2 } else { 1 };
        canvas.rect(x, 18 - rise, size, size, 'M');
    }
    canvas.set(11 + stir, 18, 'M');
    canvas.set(18 - stir, 18, 'M');
    canvas
}

/// Code flies up from the screen.
fn laptop(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    for (n, (x, width, color)) in (0..).zip([
        (5, 4, 'b'),
        (12, 6, 'M'),
        (20, 3, 'O'),
        (24, 4, 'b'),
        (9, 3, 'W'),
    ]) {
        canvas.rect(x, 10 - (time(dress) + n * 5) % 12, width, 1, color);
    }
    let tap = i32::from(dress.frame.is_multiple_of(2));
    clawd(
        &mut canvas,
        8,
        11,
        Pose::new(blink(dress, 7, Look(0, 1))),
        dress,
    );
    canvas.rect(8, 18, 16, 8, 'S');
    canvas.rect(8, 18, 16, 1, 's');
    canvas.rect(15, 21, 2, 2, 'W');
    canvas.rect(6, 26, 20, 1, 's');
    canvas.rect(5, 22 + tap, 3, 3, dress.hand());
    canvas.rect(24, 23 - tap, 3, 3, dress.hand());
    canvas
}

/// Tossing braces in the pan.
fn cooking(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let height = turn(&[0, 0, 4, 8, 10, 11, 10, 6], dress.frame);
    let tilt = i32::from((1..4).contains(&(dress.frame % 8)));
    clawd(
        &mut canvas,
        2,
        14,
        Pose::new(blink(dress, 9, Look(1, -i32::from(height > 3)))).arms(0, tilt),
        dress,
    );
    let (open, close) = (
        [" ##", " # ", "#  ", " # ", " ##"],
        ["## ", " # ", "  #", " # ", "## "],
    );
    let turned = (3..11).contains(&dress.frame);
    let (left, right) = if turned { (close, open) } else { (open, close) };
    canvas.stamp(23, 14 - height, &left, 'M');
    canvas.stamp(27, 14 - height, &right, 'O');
    canvas.rect(20, 18 - tilt, 3, 1, 't');
    canvas.rect(22, 19 - tilt, 9, 2, 's');
    canvas.rect(22, 19 - tilt, 9, 1, 'S');
    let flame = if dress.frame.is_multiple_of(2) {
        "O Y O Y"
    } else {
        "Y O Y O"
    };
    canvas.art(23, 22, &[flame]);
    canvas.rect(22, 23, 9, 4, 'S');
    canvas.rect(24, 24, 5, 2, 's');
    canvas
}

/// A wall of code, brick by brick.
fn bricks(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let laid = dress.frame / 2;
    let finished = laid >= 12;
    let eyes = if finished { Happy } else { Look(1, 0) };
    let lift = if finished {
        3
    } else {
        turn(&[3, 0], dress.frame)
    };
    clawd(&mut canvas, 1, 14, Pose::new(eyes).arms(0, lift), dress);
    for (n, brick) in (0..12).enumerate() {
        if n <= laid {
            let falling = 3 * i32::from(n == laid && dress.frame.is_multiple_of(2));
            let shift = (brick / 3) % 2;
            let color = ['M', 'b', 'O', 'p', 'N']
                .get(n * 7 % 5)
                .copied()
                .unwrap_or('M');
            canvas.rect(
                19 + 4 * (brick % 3) - shift,
                25 - 3 * (brick / 3) - falling,
                3,
                2,
                color,
            );
        }
    }
    canvas
}

/// A scarf in stripes, and the ball of wool it comes from.
fn knitting(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let click = i32::from(dress.frame.is_multiple_of(2));
    canvas.rect(6, 7, 20, 20, 'g');
    canvas.rect(7, 6, 18, 1, 'g');
    clawd(
        &mut canvas,
        8,
        9,
        Pose::new(blink(dress, 13, Look(0, 0))),
        dress,
    );
    canvas.rect(3, 18, 4, 9, 'G');
    canvas.rect(25, 18, 4, 9, 'G');
    let length = 1 + time(dress) / 8;
    for row in 0..length {
        let stripe = if (row - length).rem_euclid(4) < 2 {
            'M'
        } else {
            'w'
        };
        canvas.rect(12, 24 + row, 8, 1, stripe);
    }
    canvas.line((9, 20 + click), (17, 23), 'W');
    canvas.line((22, 21 - click), (14, 23), 'W');
    canvas.rect(6, 19 + click, 3, 3, dress.hand());
    canvas.rect(23, 20 - click, 3, 3, dress.hand());
    canvas.line((20, 24), (24, 25), 'N');
    canvas.art(23, 23, &[" NNN ", "NNwNN", "NwNNN", "NNNwN", " NNN "]);
    canvas
}

/// The arm, the tool and whether it hits, for one blow in 8 frames.
fn blow(frame: usize) -> (i32, bool) {
    (
        turn(&[7, 7, 7, 4, 0, 0, 3, 5], frame),
        matches!(frame % 8, 4 | 5),
    )
}

fn sparks(canvas: &mut Canvas, x: i32, y: i32, frame: usize) {
    if let Some(way) = i32::try_from(frame % 8)
        .ok()
        .and_then(|n| n.checked_sub(3))
        .filter(|way| (1..4).contains(way))
    {
        for (dx, dy) in [(-2, -1), (-1, -2), (1, -2), (2, -1)] {
            canvas.set(x + dx * way, y + dy * way, if way < 3 { 'Y' } else { 'O' });
        }
    }
}

/// At the anvil.
fn forging(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let (lift, hit) = blow(dress.frame);
    let eyes = if hit { Closed } else { Look(1, 1) };
    clawd(&mut canvas, 1, 14, Pose::new(eyes).arms(0, lift), dress);
    canvas.art(
        19,
        22,
        &[
            "SSSSSSSSSSS",
            " SSSSSSSSS ",
            "   sssss   ",
            "   sssss   ",
            "  sssssss  ",
        ],
    );
    canvas.rect(22, 21, 6, 1, if hit { 'Y' } else { 'O' });
    canvas.line((19, 19 - lift), (24, 19 - lift), 't');
    canvas.rect(24, 17 - lift, 3, 4, 'S');
    sparks(&mut canvas, 25, 19, dress.frame);
    canvas
}

/// With a magnifying glass, from side to side.
fn magnifier(dress: Dress) -> Canvas {
    let x = turn(
        &[
            17, 17, 17, 17, 17, 16, 14, 12, 9, 6, 4, 3, 3, 3, 3, 3, 3, 4, 6, 9, 12, 14, 16, 17,
        ],
        dress.frame,
    );
    let mut canvas = Canvas::stage();
    let look = (x - 10).signum();
    let walks = matches!(dress.frame, 5..=10 | 17..=22);
    let step = if walks {
        1 + turn(&[0, 1], dress.frame)
    } else {
        0
    };
    clawd(
        &mut canvas,
        8 + look,
        14,
        Pose::new(blink(dress, 2, Look(look, 0))).step(step),
        dress,
    );
    let ring = [
        "  ####  ", " #    # ", "#      #", "#      #", "#      #", "#      #", " #    # ",
        "  ####  ",
    ];
    canvas.stamp(x, 12, &ring, 'S');
    canvas.stamp(x + 1, 13, &[" ###", "##  ", "#   "], 'W');
    canvas.stamp(x + 7, 19, &["##  ", " ## ", "  ##", "   #"], 'o');
    canvas
}

/// One bug that got away.
fn net(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let down = matches!(dress.frame, 8..=10);
    let (hoop_x, hoop_y) = if down {
        (22, 19)
    } else {
        (20 + turn(&[0, 1], dress.frame / 2), 3)
    };
    let bug_x = turn(
        &[
            28, 27, 26, 26, 25, 25, 25, 25, 27, 29, 29, 28, 29, 28, 28, 28,
        ],
        dress.frame,
    );
    let bug_y = turn(
        &[
            14, 15, 16, 17, 18, 20, 21, 22, 18, 15, 13, 12, 13, 12, 13, 13,
        ],
        dress.frame,
    );
    let lift = if down { 0 } else { 5 };
    clawd(
        &mut canvas,
        2,
        14,
        Pose::new(Look(1, i32::from(bug_y > 16))).arms(0, lift),
        dress,
    );
    canvas.line((19, 19 - lift), (hoop_x + 2, hoop_y + 3), 't');
    canvas.art(
        hoop_x,
        hoop_y,
        &[
            " TTTTT ", "T w w T", "Tw w wT", " w w w ", "  w w  ", "   w   ",
        ],
    );
    canvas.rect(bug_x, bug_y, 3, 2, 'R');
    canvas.set(bug_x + 1, bug_y, 'e');
    if dress.frame.is_multiple_of(2) {
        canvas.set(bug_x - 1, bug_y - 1, 'W');
        canvas.set(bug_x + 3, bug_y - 1, 'W');
    }
    canvas
}

/// Down where the old files live.
fn diving(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('D', 'T');
    let time = time(dress);
    canvas.flood(0, 14, 32, 13, 'n');
    for (x, height) in [(3, 7), (6, 4), (28, 6)] {
        for row in 0..height {
            canvas.set(x + (row + time / 4) % 2, 26 - row, 'G');
        }
    }
    let swim = time - 5;
    canvas.art(swim, 4, &["O  OOO ", "OOOOeOO", "O  OOO "]);
    let back = 31 - (time + 14) % 32;
    canvas.art(back, 22, &[" NNN  N", "NeNNNNN", " NNN  N"]);
    let bob = turn(&[0, 0, 0, 1, 1, 1, 1, 0], dress.frame / 2);
    let paddle = turn(&[0, 1, 2, 1], dress.frame / 2);
    let (x, y) = (8, 11 + bob);
    clawd(
        &mut canvas,
        x,
        y,
        Pose::new(Look(0, 0))
            .arms(paddle, 2 - paddle)
            .step(1 + time / 2 % 2),
        dress,
    );
    canvas.rect(x, y + 3, 16, 1, 'r');
    canvas.rect(x + 1, y + 2, 14, 5, 'R');
    let ink = if dress.frame == 20 { 'b' } else { 'e' };
    for glass in [x + 2, x + 9] {
        canvas.rect(glass, y + 3, 5, 3, 'b');
        canvas.rect(glass + 1 + i32::from(dress.frame >= 16), y + 3, 2, 3, ink);
    }
    canvas.rect(x + 18, y - 4, 1, 10, 'R');
    canvas.rect(x + 16, y + 6, 3, 1, 'R');
    for n in 0..2 {
        let rise = (time + 8 * n) % 16;
        canvas.rect(
            x + 18 + rise % 3 / 2,
            y - 6 - rise,
            2 - rise / 8,
            2 - rise / 8,
            'b',
        );
    }
    canvas
}

/// The dotted line leads to a cross.
fn map(dress: Dress) -> Canvas {
    const TRAIL: [(i32, i32); 8] = [
        (8, 25),
        (10, 24),
        (11, 22),
        (13, 21),
        (15, 22),
        (17, 24),
        (19, 24),
        (20, 22),
    ];
    let mut canvas = Canvas::stage();
    let done = dress.frame / 2;
    let look = if done < 4 { -1 } else { i32::from(done > 6) };
    let eyes = if done > 9 { Happy } else { Look(look, 1) };
    clawd(&mut canvas, 8, 10, Pose::new(eyes), dress);
    canvas.rect(6, 19, 20, 8, 'w');
    canvas.rect(12, 19, 1, 8, 'u');
    canvas.rect(19, 19, 1, 8, 'u');
    canvas.art(7, 20, &["GG ", "GGG"]);
    canvas.art(14, 24, &["bb", "bbb"]);
    for (x, y) in TRAIL.into_iter().take(done) {
        canvas.set(x, y, 'o');
    }
    if done > 8 {
        canvas.art(22, 20, &["R R", " R ", "R R"]);
    }
    canvas.rect(4, 20, 3, 3, dress.hand());
    canvas.rect(25, 20, 3, 3, dress.hand());
    canvas
}

/// Digging for gems.
fn mining(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('4', '1');
    canvas.flood(0, 0, 32, 3, 's');
    canvas.art(4, 3, &["sss  ss     sssss   ss", " s    s      sss    s "]);
    for row in 0..24 {
        let edge = 25 - row / 6 + (row * 5 % 3) / 2;
        canvas.flood(edge, 3 + row, 32 - edge, 1, 's');
    }
    for (x, y, gem) in [(27, 8, 'M'), (28, 14, 'N'), (25, 23, 'Y'), (29, 19, 'M')] {
        canvas.rect(x, y, 2, 2, gem);
        canvas.set(x, y, if dress.frame == 2 { 'W' } else { gem });
    }
    let (lift, hit) = blow(dress.frame);
    let eyes = if hit { Closed } else { Look(1, 0) };
    clawd(&mut canvas, 1, 14, Pose::new(eyes).arms(0, lift), dress);
    canvas.line((19, 19 - lift), (22, 17 - lift), 't');
    canvas.stamp(
        20,
        14 - lift,
        &["###  ", "  ## ", "   # ", "   ##", "    #", "    #"],
        'S',
    );
    sparks(&mut canvas, 24, 17, dress.frame);
    canvas
}

/// A shooting star, just in time.
fn telescope(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '4');
    stars(&mut canvas, time(dress));
    let flight = time(dress) - 10;
    if (0..9).contains(&flight) {
        let (x, y) = (26 - 3 * flight, 1 + flight);
        canvas.line((x, y), (x + 5, y - 1), 'b');
        canvas.rect(x, y, 2, 1, 'W');
    }
    let eyes = if (10..20).contains(&dress.frame) {
        Look(0, -1)
    } else {
        blink(dress, 4, Look(1, 0))
    };
    clawd(&mut canvas, 1, 14, Pose::new(eyes).arms(0, 1), dress);
    canvas.line((24, 17), (21, 26), 't');
    canvas.line((24, 17), (24, 26), 't');
    canvas.line((24, 17), (27, 26), 't');
    canvas.art(
        19,
        9,
        &[
            "         YY ",
            "        yYYY",
            "       yyyYY",
            "     SSyyyY ",
            "    SSSSyy  ",
            "  ssSSSS    ",
            " sssSSS     ",
            " sss        ",
            "  s         ",
        ],
    );
    canvas
}

/// A console above him fills up line by line.
fn console(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    canvas.rect(3, 0, 26, 9, 's');
    canvas.rect(4, 2, 24, 6, 'd');
    for (x, color) in [(4, 'R'), (6, 'Y'), (8, 'G')] {
        canvas.set(x, 1, color);
    }
    let typed = time(dress) - 1;
    canvas.stamp(5, 2, &["# ", " #", "# "], 'M');
    canvas.rect(8, 3, typed.clamp(0, 8), 1, 'W');
    for (after, y, width) in [(10, 5, 16), (12, 7, 11)] {
        if typed >= after {
            canvas.rect(5, y, width, 1, 'S');
        }
    }
    if dress.frame.is_multiple_of(2) {
        canvas.rect(9 + typed.clamp(0, 8), 2, 2, 3, 'W');
    }
    let types = (0..8).contains(&typed);
    let arm = i32::from(types && dress.frame.is_multiple_of(2));
    let arms = (arm, i32::from(types) - arm);
    clawd(
        &mut canvas,
        8,
        14,
        Pose::new(blink(dress, 5, Look(0, -1))).arms(arms.0, arms.1),
        dress,
    );
    canvas
}

/// The big red one.
fn button(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let pressed = matches!(dress.frame, 8..=11);
    let lift = turn(
        &[0, 0, 2, 4, 6, 7, 7, 5, 0, 0, 0, 0, 2, 1, 0, 0],
        dress.frame,
    );
    let eyes = if pressed {
        Happy
    } else {
        blink(dress, 1, Look(1, 0))
    };
    clawd(&mut canvas, 1, 14, Pose::new(eyes).arms(0, lift), dress);
    canvas.rect(20, 22, 11, 5, 'S');
    canvas.rect(21, 24, 9, 1, 's');
    let top = if pressed { 20 } else { 18 };
    canvas.rect(22, top, 7, 1, 'N');
    canvas.rect(21, top + 1, 9, 21 - top, 'R');
    if pressed {
        canvas.rect(17, 18, 8, 2, dress.hand());
        let out = time(dress) - 8;
        for (dx, dy) in [(-3, -2), (0, -3), (3, -2)] {
            canvas.rect(25 + dx * (out + 4) / 3, 14 + dy * (out + 2) / 2, 2, 2, 'Y');
        }
    }
    canvas
}

/// Heavy lifting.
fn dumbbell(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let lift = turn(
        &[0, 0, 0, 1, 3, 5, 7, 9, 9, 9, 9, 9, 7, 5, 3, 1],
        dress.frame,
    );
    let eyes = match lift {
        0 => Look(0, 0),
        9 => Happy,
        _ => Closed,
    };
    clawd(&mut canvas, 8, 14, Pose::new(eyes).arms(lift, lift), dress);
    let y = 18 - lift;
    if lift > 4 {
        canvas.rect(2, y, 28, 1, 'S');
    } else {
        canvas.rect(2, y, 6, 1, 'S');
        canvas.rect(24, y, 6, 1, 'S');
    }
    for x in [2, 27] {
        canvas.rect(x, y - 3, 3, 7, 'R');
        canvas.rect(x + 1, y - 2, 1, 5, 'r');
    }
    canvas
}

/// Three, two, one.
fn rocket(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let climb = turn(
        &[
            0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 4, 7, 11, 16, 22, 30, 30, 30, 30, -12, -8, -4, -1, 0,
        ],
        dress.frame,
    );
    let burning = (4..19).contains(&dress.frame);
    let shake = i32::from(burning && dress.frame.is_multiple_of(2));
    let (x, y) = (22 + shake * i32::from(climb == 0), 14 - climb);
    canvas.art(
        x,
        y,
        &[
            "   R   ", "  RRR  ", "  WWW  ", " WWWWu ", " WbbWu ", " WbbWu ", " WWWWu ", " WWWWu ",
            "RWWWWuR", "RWWWWuR", "R sss R",
        ],
    );
    if burning {
        canvas.art(
            x + 2,
            y + 11,
            if shake == 0 {
                &["YYY", "OYO", " O "]
            } else {
                &["OYO", " Y ", "O O"]
            },
        );
    }
    canvas.flood(16, 27, 16, 5, '4');
    if (5..17).contains(&dress.frame) {
        let puff = (time(dress) - 4).min(7);
        for (side, size) in [(-6, 2), (5, 2), (-4, 3), (3, 3), (-2, 4), (1, 3)] {
            canvas.rect(25 + side * puff / 6, 27 - size, size, size, 'u');
            canvas.rect(25 + side * puff / 6, 27 - size, size - 1, 1, 'w');
        }
    }
    let eyes = if climb > 1 {
        Look(1, -1)
    } else {
        blink(dress, 2, Look(1, 0))
    };
    clawd(
        &mut canvas,
        1,
        14,
        Pose::new(eyes).arms(0, if climb > 3 { 4 } else { 0 }),
        dress,
    );
    canvas
}

/// Going nowhere, fast.
fn treadmill(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let time = time(dress);
    for (n, y) in (0..).zip([8, 13, 18]) {
        canvas.rect(1 + (8 - time + 3 * n) % 8 / 2, y, 3, 1, 'S');
    }
    canvas.rect(27, 10, 1, 15, 'S');
    canvas.rect(25, 9, 5, 4, 's');
    canvas.rect(26, 10, 3, 2, if time % 4 < 2 { 'M' } else { 'm' });
    let hop = turn(&[0, 1], dress.frame);
    let arm = turn(&[0, 1, 2, 1], dress.frame);
    clawd(
        &mut canvas,
        7,
        11 - hop,
        Pose::new(Look(1, 0)).arms(arm, 2 - arm).step(1 + time % 2),
        dress,
    );
    canvas.rect(3, 24, 26, 3, 's');
    for n in 0..7 {
        canvas.rect(3 + n * 4 + 3 - time % 4, 24, 1, 1, 'S');
    }
    canvas
}

/// Five of them, each at his own pace.
fn crowd(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let cap = match dress.outfit {
        HardHat => 'Y',
        Party => 'N',
        Santa => 'R',
        _ => ' ',
    };
    for (n, (x, y, color)) in [
        (6, 10, 'f'),
        (17, 10, 'f'),
        (1, 20, 'C'),
        (12, 19, 'C'),
        (22, 20, 'C'),
    ]
    .into_iter()
    .enumerate()
    {
        let hop = turn(&[0, 1, 2, 1], dress.frame + n);
        small_clawd(&mut canvas, x, y - hop, color, time(dress), cap);
    }
    canvas
}

/// Keeping the little ones together.
fn herding(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let time = time(dress);
    clawd(
        &mut canvas,
        6,
        8,
        Pose::new(blink(
            dress,
            9,
            Look(turn(&[-1, 0, 1, 0], dress.frame / 6), 1),
        ))
        .arms(0, 5),
        dress,
    );
    canvas.line((24, 7), (26, 5), 'T');
    let loops: &[&str] = match time % 4 {
        0 => &[" ##### ", "#     #", " ##### "],
        1 => &["  ###  ", " #   # ", "  ###  "],
        2 => &[" ##### ", "#     #", " ##### "],
        _ => &["###### ", "#     #", " ######"],
    };
    canvas.stamp(24, 2, loops, 'T');
    for n in 0..4 {
        let hop = i32::from((time + n) % 4 < 2);
        small_clawd(
            &mut canvas,
            n * 12 + time % 12 - 12,
            20 - hop,
            'C',
            time,
            ' ',
        );
    }
    canvas
}

/// Two lines, two directions.
fn conga(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let time = time(dress);
    let sway = turn(&[0, 1, 1, 0], dress.frame);
    for n in 0..6_i32 {
        let first = n % 2 == 0;
        small_clawd(
            &mut canvas,
            n * 12 + time - 24,
            10 - sway,
            'f',
            time,
            if first { 'M' } else { 'N' },
        );
        small_clawd(
            &mut canvas,
            n * 12 - time,
            19 + sway,
            'C',
            time,
            if first { 'Y' } else { 'b' },
        );
    }
    canvas
}

/// Standing on each other's shoulders.
fn pyramid(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let lean = turn(&[0, 0, 1, 1, 0, 0, -1, -1], dress.frame);
    for x in [1, 11, 21] {
        small_clawd(&mut canvas, x, 21, 'C', 0, ' ');
    }
    for x in [6, 16] {
        small_clawd(&mut canvas, x + lean, 15, 'O', 0, ' ');
    }
    let x = 11 + 2 * lean;
    small_clawd(&mut canvas, x, 9, 'C', 0, ' ');
    if dress.outfit == Crown {
        canvas.art(x + 1, 6, &["Y  Y  Y", "YYYYYYY", "yyyyyyy"]);
    }
    canvas.rect(x + 9, 2, 1, 10, 'S');
    let flag: &[&str] = if dress.frame % 4 < 2 {
        &["MMM  ", "MMMMM", "  MMM"]
    } else {
        &["  MMM", "MMMMM", "MMM  "]
    };
    canvas.art(x + 10, 2, flag);
    canvas
}

/// From the top, please.
fn conductor(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let beat = turn(&[0, 2, 4, 5, 5, 4, 2, 0], dress.frame);
    let eyes = if dress.frame < 8 { Closed } else { Look(0, 1) };
    clawd(
        &mut canvas,
        8,
        8,
        Pose::new(eyes).arms(5 - beat, beat),
        dress,
    );
    canvas.line((26, 12 - beat), (29, 9 - beat), 'W');
    for (n, (x, color)) in (0..).zip([(2, 'Y'), (28, 'b'), (4, 'N')]) {
        let y = 15 - (time(dress) + 5 * n) % 16;
        canvas.stamp(x, y, &[" #", " #", "##"], color);
    }
    for (n, x) in [1, 12, 22].into_iter().enumerate() {
        let hop = i32::from((dress.frame / 2 + n).is_multiple_of(2));
        small_clawd(&mut canvas, x, 20 - hop, 'C', 0, ' ');
    }
    canvas
}

/// A raised arm and a question.
fn question(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let wave = turn(&[5, 7, 9, 7, 9, 7, 5, 4], dress.frame);
    clawd(
        &mut canvas,
        3,
        14,
        Pose::new(blink(dress, 6, Look(1, -1))).arms(wave, 0),
        dress,
    );
    canvas.rect(21, 2, 9, 10, 'W');
    canvas.rect(20, 3, 11, 8, 'W');
    canvas.stamp(21, 12, &["##", "# "], 'W');
    let mark = [
        " ### ", "#   #", "    #", "  ## ", "  #  ", "     ", "  #  ",
    ];
    canvas.stamp(23, 3, &mark, if dress.frame % 8 < 6 { 'C' } else { 'O' });
    canvas
}

/// Service, please.
fn bell(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let lift = turn(
        &[0, 0, 0, 0, 3, 5, 5, 3, 0, 0, 3, 5, 0, 0, 0, 0],
        dress.frame,
    );
    let rings = matches!(dress.frame, 8 | 9 | 12 | 13);
    clawd(
        &mut canvas,
        1,
        14,
        Pose::new(blink(dress, 2, Look(1, 0))).arms(0, lift),
        dress,
    );
    canvas.rect(19, 23, 12, 1, 'T');
    canvas.rect(20, 24, 10, 3, 't');
    canvas.art(21, 19, &["   SS   ", " YYYYYY ", "YWYYYYYy", "ssssssss"]);
    if rings {
        canvas.rect(17, 17, 9, 2, dress.hand());
        let far = i32::from(dress.frame % 4 == 1);
        canvas.line((22 - far, 14 - far), (23 - far, 12 - far), 'W');
        canvas.line((26, 13 - far), (26, 11 - far), 'W');
        canvas.line((30 + far, 14 - far), (29 + far, 12 - far), 'W');
    }
    canvas
}

/// Waiting for a bite.
fn fishing(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let bite = matches!(dress.frame, 15..=20);
    canvas.flood(0, 25, 32, 7, 'D');
    for n in 0..5 {
        canvas.flood(n * 8 + time(dress) / 3 - 8, 25, 3, 1, 'b');
    }
    canvas.rect(3, 26, 2, 5, 't');
    canvas.rect(15, 26, 2, 5, 't');
    canvas.flood(0, 24, 20, 2, 'T');
    let eyes = if bite {
        Look(1, 0)
    } else {
        blink(dress, 6, Look(1, 1))
    };
    let pull = i32::from(bite);
    clawd(&mut canvas, 1, 11, Pose::new(eyes).arms(0, pull), dress);
    canvas.line((19, 16 - pull), (27, 7 + 2 * pull), 't');
    let dip = if bite {
        turn(&[1, 2], dress.frame)
    } else {
        turn(&[0, 0, 1, 1], dress.frame / 2)
    };
    canvas.line((27, 8 + 2 * pull), (27, 22 + dip), 'w');
    canvas.rect(26, 22 + dip, 3, 1, 'R');
    canvas.rect(26, 23 + dip, 3, 1, 'W');
    if bite {
        canvas.rect(22, 2, 2, 4, 'O');
        canvas.rect(22, 7, 2, 2, 'O');
    }
    canvas
}

/// The sand runs out, and is turned over again.
fn hourglass(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    clawd(
        &mut canvas,
        1,
        14,
        Pose::new(blink(dress, 10, Look(1, 0))),
        dress,
    );
    canvas.rect(20, 10, 11, 1, 't');
    canvas.rect(20, 26, 11, 1, 't');
    let fallen = time(dress) / 4;
    for (row, half) in (0..).zip([4, 4, 4, 3, 2, 1, 0]) {
        let full = row > fallen;
        canvas.rect(
            25 - half,
            11 + row,
            2 * half + 1,
            1,
            if full { 'Y' } else { 'b' },
        );
        let full = row < fallen + 1 && row < 6;
        canvas.rect(
            25 - half,
            25 - row,
            2 * half + 1,
            1,
            if full { 'Y' } else { 'b' },
        );
    }
    canvas.rect(25, 17, 1, 9, 'Y');
    canvas.rect(25, 18, 1, 1, 'Y');
    canvas
}

/// Holding up the report.
fn report(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    confetti(&mut canvas, time(dress));
    let hop = turn(&[0, 0, 0, 0, 1, 2, 2, 1], dress.frame);
    clawd(&mut canvas, 2, 14 - hop, Pose::new(Happy).arms(0, 1), dress);
    canvas.rect(19, 9 - hop, 10, 13, 'w');
    canvas.rect(19, 21 - hop, 10, 1, 'u');
    canvas.rect(22, 8 - hop, 4, 2, 'S');
    canvas.stamp(
        20,
        11 - hop,
        &[
            "       #", "      ##", "#    ## ", "##  ##  ", " ####   ", "  ##    ",
        ],
        'M',
    );
    canvas.rect(21, 18 - hop, 6, 1, 'S');
    canvas.rect(21, 20 - hop, 4, 1, 'S');
    canvas.rect(18, 15 - hop, 3, 3, dress.hand());
    canvas
}

/// First place.
fn trophy(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    confetti(&mut canvas, time(dress));
    let hop = turn(&[0, 0, 0, 0, 1, 2, 2, 1], dress.frame);
    clawd(&mut canvas, 1, 14 - hop, Pose::new(Happy).arms(3, 0), dress);
    let shine = if dress.frame % 8 < 4 {
        "Y YWYYYY Y"
    } else {
        "Y YYYWYY Y"
    };
    canvas.art(
        20,
        8 - hop,
        &[
            "yYYYYYYYYy",
            shine,
            shine,
            " YYYYYYYY ",
            "  YYYYYY  ",
            "   YYYY   ",
            "    yy    ",
            "    yy    ",
            "  tttttt  ",
            "  tttttt  ",
        ],
    );
    canvas.rect(17, 18 - hop, 10, 2, dress.hand());
    canvas
}

/// It opens by itself.
fn gift(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let lid = turn(
        &[
            0, 0, 0, 0, 0, 0, 1, 0, 1, 3, 6, 8, 9, 9, 9, 9, 9, 9, 9, 8, 6, 4, 2, 0,
        ],
        dress.frame,
    );
    let open = lid > 1;
    let eyes = if open {
        Happy
    } else {
        blink(dress, 3, Look(1, 0))
    };
    clawd(
        &mut canvas,
        1,
        14,
        Pose::new(eyes).arms(if open { 4 } else { 0 }, if open { 4 } else { 0 }),
        dress,
    );
    if open {
        for (n, (dx, color)) in (0..).zip([(-4, 'Y'), (-2, 'M'), (0, 'N'), (2, 'b'), (4, 'O')]) {
            let rise = (time(dress) + 3 * n) % 8;
            canvas.rect(25 + dx * (rise + 4) / 8, 18 - 2 * rise, 1, 2, color);
        }
    }
    canvas.rect(20, 20, 11, 7, 'P');
    canvas.rect(25, 20, 2, 7, 'M');
    canvas.rect(19, 18 - lid, 13, 2, 'p');
    canvas.rect(25, 18 - lid, 2, 2, 'M');
    canvas.art(22, 16 - lid, &["MM   MM", " MMMMM "]);
    canvas
}

/// The floor lights up.
fn disco(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '4');
    let beat = dress.frame / 2;
    for (n, (side, color)) in [(-5, 'n'), (0, '3'), (5, 'r')].into_iter().enumerate() {
        if (beat + n).is_multiple_of(2) {
            for row in 0..22 {
                canvas.flood(
                    15 + side * row / 11 - row / 7,
                    5 + row,
                    2 + 2 * (row / 7),
                    1,
                    color,
                );
            }
        }
    }
    canvas.rect(15, 0, 1, 1, 'S');
    canvas.art(13, 1, &[" SWS ", "SWSSW", "WSSWS", " SWS "]);
    if beat.is_multiple_of(2) {
        canvas.set(11, 2, 'W');
        canvas.set(20, 4, 'W');
    }
    for (n, x) in (2..30).step_by(4).enumerate() {
        let color = ['P', 'D', 'm', 'r']
            .get((n + beat) % 4)
            .copied()
            .unwrap_or('P');
        canvas.flood(x, 28, 4, 3, color);
    }
    let sway = turn(&[0, 1, 1, 0, 0, -1, -1, 0], dress.frame);
    let up = if dress.frame % 8 < 4 { (0, 5) } else { (5, 0) };
    clawd(
        &mut canvas,
        8 + sway,
        14,
        Pose::new(Happy)
            .arms(up.0, up.1)
            .step(1 + turn(&[0, 1], beat)),
        dress,
    );
    canvas
}

/// One left, one right.
fn fireworks(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '4');
    for (late, x, y, color) in [(0, 6, 7, 'N'), (8, 25, 6, 'M'), (16, 15, 4, 'Y')] {
        let age = (time(dress) + 24 - late) % 24;
        match age {
            0..=3 => canvas.rect(x, y + 4 * (4 - age), 1, 2, 'w'),
            4..=10 => {
                let far = (age - 2).min(6);
                for (dx, dy) in [
                    (0, -4),
                    (3, -3),
                    (4, 0),
                    (3, 3),
                    (0, 4),
                    (-3, 3),
                    (-4, 0),
                    (-3, -3),
                ] {
                    canvas.set(
                        x + dx * far / 5,
                        y + dy * far / 5,
                        if age < 9 { color } else { 'S' },
                    );
                    canvas.set(
                        x + dx * far / 9,
                        y + dy * far / 9,
                        if age < 7 { 'W' } else { '1' },
                    );
                }
            }
            _ => {}
        }
    }
    let hop = turn(&[0, 0, 0, 0, 0, 1, 2, 1], dress.frame);
    clawd(
        &mut canvas,
        8,
        14 - hop,
        Pose::new(if hop > 0 { Happy } else { Look(0, -1) }).arms(2 * hop, 2 * hop),
        dress,
    );
    canvas
}

/// Asleep, breathing.
fn sleeping(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let breath = i32::from(dress.frame % 12 >= 6);
    clawd(
        &mut canvas,
        7,
        17 + breath,
        Pose::new(Closed).arms(-2, -2),
        dress,
    );
    canvas.flood(0, 27, 32, 5, '4');
    canvas.rect(7, 27, 18, 1, '3');
    snore(&mut canvas, 22, 12, time(dress));
    canvas
}

fn snore(canvas: &mut Canvas, x: i32, y: i32, time: i32) {
    for n in 0..2 {
        let rise = (time + n * 6) % 12;
        let z: &[&str] = if rise < 5 {
            &["###", " # ", "###"]
        } else {
            &["####", "  # ", " #  ", "####"]
        };
        canvas.stamp(x + rise / 3, y - rise, z, 'b');
    }
}

/// Something warm.
fn mug(dress: Dress) -> Canvas {
    let mut canvas = Canvas::stage();
    let sip = matches!(dress.frame, 12..=17);
    let lift = if sip { 2 } else { 0 };
    let eyes = if sip {
        Closed
    } else {
        blink(dress, 5, Look(i32::from(dress.frame < 8), 0))
    };
    clawd(&mut canvas, 4, 14, Pose::new(eyes).arms(0, lift), dress);
    let (x, y) = (22, 16 - lift);
    canvas.rect(x, y, 6, 6, 'M');
    canvas.rect(x, y, 6, 1, 't');
    canvas.rect(x + 5, y + 1, 1, 5, 'm');
    canvas.stamp(x + 6, y + 1, &["##", " #", " #", "##"], 'm');
    canvas.rect(x - 2, y + 2, 3, 3, dress.hand());
    for n in 0..2 {
        let drift = turn(&[0, 1, 1, 0], (dress.frame + 2 * n) / 2);
        let at = i32::try_from(n).unwrap_or_default();
        canvas.rect(x + 1 + 3 * at + drift, y - 4, 1, 2, 'w');
        canvas.rect(x + 2 + 3 * at - drift, y - 7, 1, 2, 'S');
    }
    canvas
}

/// The softest bed there is.
fn cloud(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '1');
    stars(&mut canvas, time(dress));
    canvas.art(24, 2, &[" YYY ", "  YYY", "  YYY", "  YYY", " YYY "]);
    let float = turn(&[0, 0, 0, 1, 1, 2, 2, 2, 2, 1, 1, 0], dress.frame);
    clawd(
        &mut canvas,
        8,
        11 + float,
        Pose::new(Closed).arms(-2, -2),
        dress,
    );
    for (row, (from, to)) in (0..).zip([(7, 12), (5, 15), (3, 28), (3, 29), (4, 28), (6, 25)]) {
        canvas.rect(
            from,
            19 + float + row,
            to - from,
            1,
            if row > 3 { 'u' } else { 'W' },
        );
    }
    canvas.rect(18, 20 + float, 8, 1, 'W');
    snore(&mut canvas, 3, 13, time(dress));
    canvas
}

/// Out of office.
fn beach(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('b', 'T');
    canvas.art(3, 2, &[" YYY ", "YYYYY", "YYYYY", "YYYYY", " YYY "]);
    canvas.flood(0, 18, 32, 9, 'D');
    for n in 0..6 {
        canvas.flood(n * 8 + time(dress) / 3 - 8, 20 + 2 * (n % 2), 4, 1, 'b');
    }
    let tide = turn(&[0, 0, 1, 1, 1, 0], dress.frame / 4);
    canvas.flood(0, 25 - tide, 32, 1, 'W');
    canvas.flood(0, 26 - tide, 32, 1 + tide, 'T');
    canvas.rect(26, 7, 1, 21, 't');
    canvas.art(
        20,
        4,
        &[
            "     RRR     ",
            "  RRWWRWWRR  ",
            " RRWWRRRWWRR ",
            "RRRWWRRRWWRRR",
        ],
    );
    clawd(
        &mut canvas,
        5,
        17,
        Pose::new(blink(dress, 11, Look(0, 0))),
        dress,
    );
    canvas.flood(0, 28, 32, 4, 'T');
    canvas.rect(23, 20, 3, 4, 'O');
    canvas.line((24, 19), (26, 17), 'W');
    canvas.rect(21, 21, 3, 3, dress.hand());
    canvas
}

/// Marshmallows.
fn campfire(dress: Dress) -> Canvas {
    let mut canvas = Canvas::backdrop('1', '4');
    stars(&mut canvas, time(dress));
    clawd(
        &mut canvas,
        1,
        14,
        Pose::new(blink(dress, 13, Look(1, 0))),
        dress,
    );
    let flames: [&[&str]; 4] = [
        &["   O   ", "  OO   ", " OOYO  ", " OYYOO ", "OOYWYO "],
        &["    O  ", "   OO  ", "  OYOO ", " OOYYO ", " OYWYOO"],
        &["  O    ", "  OO O ", " OOYOO ", "OOYYO  ", "OYYWYO "],
        &["   O   ", " O OO  ", " OOYO  ", "  OYYO ", " OYWYOO"],
    ];
    if let Some(flame) = flames.get(dress.frame / 2 % 4) {
        canvas.art(23, 20, flame);
    }
    canvas.rect(22, 25, 9, 1, 't');
    canvas.rect(23, 26, 7, 1, 'T');
    for n in 0..2 {
        let rise = (time(dress) + 6 * n) % 12;
        canvas.set(25 + 2 * n + rise % 2, 18 - rise, 'O');
    }
    canvas.line((19, 19), (24, 17), 't');
    canvas.rect(24, 16, 3, 2, 'w');
    canvas
}
