//! Discord takes 5 presence updates in 20 seconds, from all of the user's apps together. We use at most
//! 4, and keep the last one for a change of skin.

use std::{collections::VecDeque, time::Duration};

use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(20);
const MAX_URGENT: usize = 4;
const MAX_NORMAL: usize = 3;
const GAP_URGENT: Duration = Duration::from_secs(1);
const GAP_NORMAL: Duration = Duration::from_secs(4);

#[derive(Debug, Default)]
pub struct Limiter {
    sent: VecDeque<Instant>,
}

impl Limiter {
    /// When the next update may go out; a time in the past means now.
    pub fn ready_at(&self, now: Instant, urgent: bool) -> Instant {
        let (max, gap) = if urgent {
            (MAX_URGENT, GAP_URGENT)
        } else {
            (MAX_NORMAL, GAP_NORMAL)
        };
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
        if self.sent.len() > MAX_URGENT {
            self.sent.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends as early as allowed and returns the seconds it happened at.
    fn send(urgent: impl Fn(usize) -> bool, times: usize) -> Vec<u64> {
        let start = Instant::now();
        let mut now = start;
        let mut limiter = Limiter::default();
        (0..times)
            .map(|n| {
                now = now.max(limiter.ready_at(now, urgent(n)));
                limiter.record(now);
                (now - start).as_secs()
            })
            .collect()
    }

    #[test]
    fn never_more_than_four_in_any_window() {
        assert_eq!(send(|_| false, 7), [0, 4, 8, 20, 24, 28, 40]);
        assert_eq!(send(|_| true, 6), [0, 1, 2, 3, 20, 21]);
        // After three ordinary ones a change of skin still gets through.
        assert_eq!(send(|n| n == 3, 5), [0, 4, 8, 9, 24]);
    }
}
