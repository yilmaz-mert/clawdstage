//! The small round pictures in the corner of the card.

use crate::{canvas::Canvas, scenes::turn};

/// Three dots taking turns.
pub fn busy(frame: usize) -> Canvas {
    let mut canvas = Canvas::badge();
    for (n, (x, color)) in [(2, 'C'), (6, 'O'), (11, 'M')].into_iter().enumerate() {
        let hop = turn(&[0, 0, 0, 0, 0, 2, 3, 2], frame + 8 - 2 * n);
        canvas.rect(x, 7 - hop, 3, 3, color);
    }
    canvas
}

/// Three small ones going round.
pub fn team(frame: usize) -> Canvas {
    const RING: [(i32, i32); 12] = [
        (6, 1),
        (9, 2),
        (11, 4),
        (12, 6),
        (11, 9),
        (9, 11),
        (6, 12),
        (4, 11),
        (2, 9),
        (1, 6),
        (2, 4),
        (4, 2),
    ];
    let mut canvas = Canvas::badge();
    for (n, color) in ['C', 'O', 'M'].into_iter().enumerate() {
        if let Some((x, y)) = RING.get((frame + 4 * n) % 12) {
            canvas.rect(*x, *y, 3, 3, color);
        }
    }
    canvas
}

/// A tick with a glint running along it.
pub fn done(frame: usize) -> Canvas {
    const TICK: [(i32, i32); 9] = [
        (2, 7),
        (3, 8),
        (4, 9),
        (5, 10),
        (7, 9),
        (8, 7),
        (9, 6),
        (11, 4),
        (12, 3),
    ];
    let mut canvas = Canvas::badge();
    for (n, (x, y)) in TICK.into_iter().enumerate() {
        canvas.rect(x, y, 2, 3, if n == frame { 'W' } else { 'M' });
    }
    canvas
}
