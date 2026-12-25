//! Clawd and his wardrobe. He is 16 pixels wide and 13 high; `(x, y)` is his upper left corner without
//! the arms. Clothes are drawn with him, so whatever he holds comes in front of them.

use crate::canvas::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outfit {
    Plain,
    Headphones,
    Wizard,
    Santa,
    Detective,
    HardHat,
    Chef,
    Beanie,
    Nightcap,
    Sunglasses,
    Party,
    Dino,
    Cat,
    Astronaut,
    Cowboy,
    Knight,
    Pirate,
    Miner,
    Ghost,
    Crown,
    Sweatband,
    Scarf,
    TopHat,
    Graduate,
    Flowers,
    Propeller,
    Ninja,
    Viking,
    Beret,
    Bunny,
    Frog,
    /// Not clothes but another coat of paint.
    Golden,
    Midnight,
}

impl Outfit {
    pub fn name(self) -> String {
        format!("{self:?}").to_lowercase()
    }
}

#[derive(Clone, Copy)]
pub enum Eyes {
    /// Shifted by so many pixels.
    Look(i32, i32),
    Closed,
    Happy,
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub eyes: Eyes,
    /// How far each arm is lifted.
    pub arms: (i32, i32),
    /// Not 0: walking, in one of two steps.
    pub step: i32,
}

impl Pose {
    pub const fn new(eyes: Eyes) -> Self {
        Self {
            eyes,
            arms: (0, 0),
            step: 0,
        }
    }
    pub const fn arms(self, left: i32, right: i32) -> Self {
        Self {
            arms: (left, right),
            ..self
        }
    }
    pub const fn step(self, step: i32) -> Self {
        Self { step, ..self }
    }
}

/// What he wears, and the frame, for clothes that move.
#[derive(Clone, Copy)]
pub struct Dress {
    pub outfit: Outfit,
    pub frame: usize,
}

impl Dress {
    /// Skin, its shade, and the eyes.
    const fn paint(self) -> (char, char, char) {
        match self.outfit {
            Outfit::Golden => ('Y', 'y', 'e'),
            Outfit::Midnight => ('D', 'n', 'W'),
            _ => ('C', 'c', 'e'),
        }
    }

    /// For hands that a scene draws in front of something.
    pub const fn hand(self) -> char {
        match self.outfit {
            Outfit::Ghost => 'W',
            _ => self.paint().0,
        }
    }
}

pub fn clawd(canvas: &mut Canvas, x: i32, y: i32, pose: Pose, dress: Dress) {
    let (skin, shade, ink) = dress.paint();
    for (n, leg) in (0..).zip([1, 4, 10, 13]) {
        let lifted = i32::from(pose.step != 0 && (n + pose.step) % 2 == 0);
        canvas.rect(x + leg, y + 10, 2, 3 - lifted, shade);
    }
    canvas.rect(x, y, 16, 10, skin);
    if dress.outfit == Outfit::Ghost {
        canvas.rect(x + 1, y - 2, 14, 1, 'W');
        canvas.rect(x - 1, y - 1, 18, 11, 'W');
        canvas.art(x - 1, y + 10, &["WWW WWWW WWWW WWWW", " W   WW   WW   WW "]);
    }
    // An arm lifted high gets longer instead of coming off.
    for (at, lift) in [(x - 2, pose.arms.0), (x + 16, pose.arms.1)] {
        canvas.rect(at, y + 4 - lift, 2, lift.max(3), dress.hand());
    }
    for eye in [x + 3, x + 11] {
        match pose.eyes {
            Eyes::Look(dx, dy) => canvas.rect(eye + dx, y + 3 + dy, 2, 3, ink),
            Eyes::Closed => canvas.rect(eye - 1, y + 5, 4, 1, ink),
            Eyes::Happy => canvas.stamp(eye - 1, y + 3, &[" ## ", "#  #"], ink),
        }
    }
    wear(canvas, x, y, dress);
}

/// A hat drawn so that its last row lies on `y + over`.
fn hat(canvas: &mut Canvas, x: i32, y: i32, over: i32, rows: &[&str]) {
    let height = i32::try_from(rows.len()).unwrap_or_default();
    canvas.art(x, y + over + 1 - height, rows);
}

fn wear(canvas: &mut Canvas, x: i32, y: i32, dress: Dress) {
    let beat = i32::from(dress.frame % 4 >= 2);
    match dress.outfit {
        Outfit::Plain | Outfit::Ghost | Outfit::Golden | Outfit::Midnight => {}
        Outfit::Headphones => {
            hat(
                canvas,
                x - 1,
                y,
                0,
                &[
                    "   MMMMMMMMMMMM   ",
                    " MMMmmmmmmmmmMMM ",
                    "MM              MM",
                ],
            );
            for cup in [x - 2, x + 15] {
                canvas.rect(cup, y + 1, 3, 5, 'M');
                canvas.rect(cup + 1, y + 2, 1, 3, 'm');
            }
        }
        Outfit::Wizard => hat(
            canvas,
            x - 1,
            y,
            0,
            &[
                "          PPP     ",
                "        PPPP      ",
                "       PPPPP      ",
                "      PPPPPPP     ",
                "     PPPPPPPP     ",
                "    SSSSSSSSSS    ",
                " PPPPPPPPPPPPPPPP ",
            ],
        ),
        Outfit::Santa => {
            hat(
                canvas,
                x - 1,
                y,
                0,
                &[
                    "      RRRRRR      ",
                    "    RRRRRRRRRR    ",
                    "   RRRRRRRRRRRRR  ",
                    "  RRRRRRRRRRR RRR ",
                    " wwwwwwwwwwwwww   ",
                ],
            );
            canvas.rect(x + 15, y - 1 + beat, 3, 2, 'w');
        }
        Outfit::Detective => hat(
            canvas,
            x - 1,
            y,
            0,
            &[
                "      vvvvvv      ",
                "    VVvVVvVVvV    ",
                "   VvVVvVVvVVvV   ",
                "  VVVvVVvVVvVVVV  ",
                "vvvvvvvvvvvvvvvvvv",
            ],
        ),
        Outfit::HardHat => hat(
            canvas,
            x - 1,
            y,
            0,
            &[
                "       YYYY       ",
                "    YYYYWWYYYY    ",
                "   YYYYYWWYYYYY   ",
                "   YYYYYWWYYYYY   ",
                " yyyyyyyyyyyyyyyy ",
            ],
        ),
        Outfit::Chef => hat(
            canvas,
            x,
            y,
            0,
            &[
                "   WWW WWWW WW  ",
                "  WWWWWWWWWWWWW ",
                "  WWWWuWWWuWWWW ",
                "   WWWuWWWuWWW  ",
                "   WWWWWWWWWWW  ",
                "   SSSSSSSSSSS  ",
            ],
        ),
        Outfit::Beanie => hat(
            canvas,
            x,
            y,
            0,
            &[
                "      wwww      ",
                "      wwww      ",
                "    MMMMMMMM    ",
                "  MMMMMMMMMMMM  ",
                "  MMMMMMMMMMMM  ",
                " mMmMmMmMmMmMmM ",
            ],
        ),
        Outfit::Nightcap => {
            hat(
                canvas,
                x,
                y,
                0,
                &[
                    "      PPPPPP      ",
                    "   PPPYPPPPPPPP   ",
                    "  PPPPPPPYPPPPPPP ",
                    "  PPYPPPPPPPYPPPPP",
                    " wwwwwwwwwwwwwww PP",
                ],
            );
            canvas.rect(x + 16, y + 1 + beat, 2, 2, 'w');
        }
        Outfit::Sunglasses => {
            canvas.rect(x, y + 2, 16, 1, 'K');
            for lens in [x + 1, x + 9] {
                canvas.rect(lens, y + 2, 6, 4, 'K');
                canvas.set(
                    lens + i32::try_from(dress.frame % 8).unwrap_or_default().min(5),
                    y + 3,
                    'W',
                );
            }
        }
        Outfit::Party => hat(
            canvas,
            x,
            y,
            0,
            &[
                "       YY       ",
                "       NN       ",
                "      bNNb      ",
                "      NNbb      ",
                "     NNbbNN     ",
                "     NbbNNb     ",
                "    bbbNNbbb    ",
            ],
        ),
        Outfit::Dino => {
            hat(
                canvas,
                x - 1,
                y,
                -2,
                &["    g   gg   g    ", "   ggg gggg ggg   "],
            );
            canvas.rect(x, y - 1, 16, 2, 'G');
            canvas.rect(x - 1, y, 3, 10, 'G');
            canvas.rect(x + 14, y, 3, 10, 'G');
            canvas.rect(x + 1, y + 9, 14, 1, 'G');
            for tooth in [3, 5, 7, 9, 11] {
                canvas.set(x + tooth, y + 1, 'W');
            }
            canvas.art(x + 17, y + 6, &["  g", " GG", "GG "]);
        }
        Outfit::Cat => {
            hat(
                canvas,
                x,
                y,
                0,
                &[
                    " S            S ",
                    "SSS          SSS",
                    "SNSS        SSNS",
                    "SNNSS      SSNNS",
                ],
            );
            let tip = y + 2 + beat;
            canvas.rect(x + 18, tip, 1, y + 8 - tip, 'S');
            canvas.rect(x + 16, y + 8, 3, 1, 'S');
            for whisker in [x - 1, x + 14] {
                canvas.rect(whisker, y + 6, 3, 1, 'K');
            }
        }
        Outfit::Astronaut => {
            canvas.rect(x + 1, y - 3, 14, 1, 'w');
            canvas.rect(x - 1, y - 2, 2, 1, 'w');
            canvas.rect(x + 15, y - 2, 2, 1, 'w');
            canvas.rect(x - 2, y - 1, 1, 9, 'w');
            canvas.rect(x + 17, y - 1, 1, 9, 'w');
            canvas.rect(x - 1, y + 8, 18, 2, 'S');
            canvas.rect(x + 6, y + 8, 4, 1, 'R');
            canvas.art(x + 11, y - 1, &["bbb ", "   b"]);
        }
        Outfit::Cowboy => {
            hat(
                canvas,
                x - 2,
                y,
                0,
                &[
                    "      TTT  TTT      ",
                    "     TTTTTTTTTT     ",
                    "     TTTTTTTTTT     ",
                    "TT   tttttttttt   TT",
                    " TTTTTTTTTTTTTTTTTT ",
                ],
            );
            canvas.rect(x + 3, y + 8, 10, 1, 'B');
            canvas.rect(x + 6, y + 9, 4, 1, 'B');
        }
        Outfit::Knight => {
            hat(
                canvas,
                x - 1,
                y,
                2,
                &[
                    "         GGG      ",
                    "        GGGGG     ",
                    "    SSSSSGSSSS    ",
                    "  SSSSSSSSSSSSSS  ",
                    " SSSSSSSSSSSSSSSS ",
                    " SSssssssssssssSS ",
                ],
            );
            canvas.rect(x, y + 2, 2, 6, 'S');
            canvas.rect(x + 14, y + 2, 2, 6, 'S');
            canvas.rect(x + 7, y + 2, 2, 5, 'S');
        }
        Outfit::Pirate => {
            hat(
                canvas,
                x - 1,
                y,
                0,
                &[
                    "      yyyyyy      ",
                    "    yyKWWWWKyy    ",
                    "  yyKKKWKKWKKKyy  ",
                    " yKKKKKKWWKKKKKKy ",
                    "KKKKKKKKKKKKKKKKKK",
                ],
            );
            canvas.rect(x + 10, y + 3, 4, 3, 'K');
            canvas.art(x + 8, y + 1, &["K ", " K"]);
        }
        Outfit::Miner => {
            hat(
                canvas,
                x - 1,
                y,
                0,
                &[
                    "      SSSSSS      ",
                    "    SSSSYYSSSS    ",
                    "   SSSSYWWYSSSS   ",
                    "  SSSSSSYYSSSSSS  ",
                    "  ssssssssssssss  ",
                ],
            );
            if beat == 0 {
                canvas.set(x + 5, y - 3, 'Y');
                canvas.set(x + 10, y - 3, 'Y');
            }
        }
        Outfit::Crown => {
            hat(
                canvas,
                x + 2,
                y,
                0,
                &[
                    "Y    YY    Y",
                    "YY  YYYY  YY",
                    "YYYYYRRYYYYY",
                    "yyyyyyyyyyyy",
                ],
            );
            if dress.frame % 8 < 2 {
                canvas.set(x + 2, y - 4, 'W');
            }
        }
        Outfit::Sweatband => {
            canvas.rect(x, y, 16, 2, 'B');
            canvas.rect(x + 6, y, 4, 2, 'W');
            let drop = i32::try_from(dress.frame % 8).unwrap_or_default();
            canvas.rect(x + 14, y + 2 + drop / 2, 1, 2, 'b');
        }
        Outfit::Scarf => {
            canvas.art(x - 1, y + 7, &["RRwRRRwRRRwRRRwRRR", "RRwRRRwRRRwRRRwRRR"]);
            canvas.art(x + 10 + beat, y + 9, &["RRwR", "RRwR", "R wR"]);
        }
        Outfit::TopHat => {
            hat(
                canvas,
                x,
                y,
                0,
                &[
                    "    KKKKKKKK    ",
                    "    KKKKKKKK    ",
                    "    KKKKKKKK    ",
                    "    RRRRRRRR    ",
                    "    KKKKKKKK    ",
                    "  KKKKKKKKKKKK  ",
                ],
            );
            canvas.art(x + 5, y + 7, &["RR RR ", "RRrRR ", "RR RR "]);
        }
        Outfit::Graduate => {
            hat(
                canvas,
                x - 1,
                y,
                0,
                &[
                    "      ssssss      ",
                    "   ssssssssssss   ",
                    "ssssssssssssssssss",
                    "   KKKKKKKKKKKK   ",
                    "    KKKKKKKKKK    ",
                ],
            );
            canvas.rect(x + 15, y - 2, 1, 4 + beat, 'Y');
        }
        Outfit::Flowers => hat(
            canvas,
            x - 1,
            y,
            0,
            &[
                "   N   W   Y   N  ",
                "  NYNgWYWgYOYgNYN ",
                " g N g W g Y g N g",
            ],
        ),
        Outfit::Propeller => {
            hat(
                canvas,
                x,
                y,
                0,
                &[
                    "       KK       ",
                    "     RRYYBB     ",
                    "   RRRRYYBBBB   ",
                    "  RRRRRYYBBBBB  ",
                ],
            );
            let blade = if dress.frame.is_multiple_of(2) { 5 } else { 2 };
            canvas.rect(x + 8 - blade, y - 4, 2 * blade, 1, 'O');
        }
        Outfit::Ninja => {
            canvas.rect(x, y, 16, 2, 'K');
            canvas.rect(x, y + 7, 16, 3, 'K');
            canvas.rect(x + 6, y, 4, 2, 'S');
            canvas.art(x + 16, y - 1 + beat, &[" KK", "KK ", " KK"]);
        }
        Outfit::Viking => hat(
            canvas,
            x - 2,
            y,
            0,
            &[
                "w                  w",
                "ww    SSSSSSSS    ww",
                " ww SSSSSyySSSSS ww ",
                "  wwSSSSSyySSSSSww  ",
                "   yyyyyyyyyyyyyy   ",
            ],
        ),
        Outfit::Beret => hat(
            canvas,
            x,
            y,
            0,
            &[
                "         rr     ",
                "    RRRRRRRRR   ",
                "  RRNRRRRRRRRRR ",
                " RRRRRRRRRRRRRRr",
                "   rrrrrrrrrrr  ",
            ],
        ),
        Outfit::Bunny => {
            // One ear listens to something else for a moment.
            let ears: &[&str] = if dress.frame % 8 < 5 {
                &[
                    "   WW      WW   ",
                    "  WNNW    WNNW  ",
                    "  WNNW    WNNW  ",
                    "  WNNW    WNNW  ",
                    "  WNNW    WNNW  ",
                    "   WWWWWWWWWW   ",
                ]
            } else {
                &[
                    "   WW           ",
                    "  WNNW          ",
                    "  WNNW     WWWW ",
                    "  WNNW    WNNNNW",
                    "  WNNW    WNWWW ",
                    "   WWWWWWWWWW   ",
                ]
            };
            hat(canvas, x, y, 0, ears);
            canvas.rect(x + 7, y + 6, 2, 1, 'N');
            canvas.rect(x + 16, y + 8, 2, 2, 'W');
        }
        Outfit::Frog => {
            hat(
                canvas,
                x,
                y,
                1,
                &[
                    "  GGG      GGG  ",
                    " GWWWG    GWWWG ",
                    " GWeWG    GWeWG ",
                    " GGGGGGGGGGGGGG ",
                    "GGGGGGGGGGGGGGGG",
                    "GgggggggggggggGG",
                ],
            );
            canvas.rect(x + 1, y + 6, 2, 1, 'N');
            canvas.rect(x + 13, y + 6, 2, 1, 'N');
        }
    }
}

/// For crowds: 9 pixels wide, 6 high, with a cap in one colour or none.
pub fn small_clawd(canvas: &mut Canvas, x: i32, y: i32, color: char, step: i32, cap: char) {
    let body = [" ####### ", " ####### ", "#########", " ####### "];
    canvas.stamp(x, y, &body, color);
    canvas.set(x + 2, y + 1, 'e');
    canvas.set(x + 6, y + 1, 'e');
    for (n, leg) in (0..).zip([1, 3, 5, 7]) {
        canvas.rect(x + leg, y + 4, 1, 2 - (n + step) % 2, color);
    }
    if cap != ' ' {
        canvas.rect(x + 3, y - 2, 3, 1, cap);
        canvas.rect(x + 2, y - 1, 5, 1, cap);
    }
}
