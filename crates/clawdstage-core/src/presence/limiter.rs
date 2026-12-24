//! Discord takes 5 presence updates in 20 seconds, from all of the user's apps together. Cards use at
//! most 4, the last one only for a change of skin. The fifth is for taking the card down: whoever pauses
//! or hides something
//! wants it gone now.

use std::{collections::VecDeque, time::Duration};

use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    Words,
    Skin,
    /// Takes down something that must not be seen any longer, with or without a new card in its place.
    Withdraw,
}

impl Update {
    /// How many updates the window may hold with this one, and the pause before it.
    const fn limits(self) -> (usize, Duration) {
        match self {
            Self::Words => (3, Duration::from_secs(4)),
            Self::Skin => (4, Duration::from_secs(1)),
            Self::Withdraw => (MAX, Duration::ZERO),
        }
    }
}

const MAX: usize = 5;

#[derive(Debug, Default)]
pub struct Limiter {
    sent: VecDeque<Instant>,
}

impl Limiter {
    /// When the next update may go out; a time in the past means now.
    pub fn ready_at(&self, now: Instant, update: Update) -> Instant {
        let (max, gap) = update.limits();
        let after_gap = self.sent.back().map(|last| *last + gap);
        let after_window = self
            .sent
            .len()
            .checked_sub(max)
            .and_then(|at| self.sent.get(at))
            .map(|old| *old + WINDOW);
        after_gap.max(after_window).unwrap_or(now)
    }

    pub fn record(&mut self, now: Instant) {
        self.sent.push_back(now);
        if self.sent.len() > MAX {
            self.sent.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends as early as allowed and returns the seconds it happened at.
    fn send(update: impl Fn(usize) -> Update, times: usize) -> Vec<u64> {
        let start = Instant::now();
        let mut now = start;
        let mut limiter = Limiter::default();
        (0..times)
            .map(|n| {
                now = now.max(limiter.ready_at(now, update(n)));
                limiter.record(now);
                (now - start).as_secs()
            })
            .collect()
    }

    #[test]
    fn never_more_than_five_in_any_window() {
        use Update::{Skin, Withdraw, Words};
        assert_eq!(send(|_| Words, 7), [0, 4, 8, 20, 24, 28, 40]);
        assert_eq!(send(|_| Skin, 6), [0, 1, 2, 3, 20, 21]);
        // After three ordinary ones a change of skin still gets through, and after four the end of it all.
        assert_eq!(
            send(|n| if n == 3 { Skin } else { Words }, 5),
            [0, 4, 8, 9, 24]
        );
        assert_eq!(
            send(|n| if n == 4 { Withdraw } else { Skin }, 6),
            [0, 1, 2, 3, 3, 21]
        );
        assert_eq!(send(|_| Withdraw, 6), [0, 0, 0, 0, 0, 20]);
    }
}
