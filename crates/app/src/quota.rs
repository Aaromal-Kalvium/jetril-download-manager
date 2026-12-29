//! Scheduler → Download limits: "Download no more than N MBytes every H hours". IDM "will
//! download the maximum it can under the quota, and then resume automatically at a later
//! time" [IDM-doc]. Bytes are counted from every download's progress over a sliding window.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The sentence around the limit's two boxes, in Options → Connection and Scheduler →
/// Download limits (`winui::sentence`; the `\n` is where the second box's line starts).
pub const LIMITS_SENTENCE: &str =
    // i18n: {mb} and {hours} are input boxes, drawn where they stand in the translation; keep the one line break: the second line sits under the first box
    crate::i18n::mark("Download no more than {mb} MBytes\nevery {hours} hours");

#[derive(Default)]
pub struct Quota {
    /// Bytes received, per second, oldest first.
    samples: VecDeque<(Instant, u64)>,
    /// Running sum, so an idle check only visits expired samples.
    total: u128,
    /// The limit was reached: downloads are held until the window has room again.
    pub blocked: bool,
    /// Downloads stopped (or not started) because of the limit, to resume later.
    pub held: Vec<u64>,
}

/// Fold into the existing row poll instead of hashing every id on every frame.
/// Previously downloaded bytes and a restart at a lower position are free.
pub fn delta(previous: &mut Option<u64>, bytes: u64) -> u64 {
    if *previous == Some(bytes) {
        return 0;
    }
    bytes.saturating_sub(previous.replace(bytes).unwrap_or(bytes))
}

impl Quota {
    pub fn record(&mut self, now: Instant, new: u64) {
        if new == 0 {
            return;
        }
        self.total += u128::from(new);
        if let Some((at, n)) = self.samples.back_mut()
            && now.duration_since(*at) < Duration::from_secs(1)
            && let Some(sum) = n.checked_add(new)
        {
            *n = sum;
        } else {
            self.samples.push_back((now, new));
        }
    }

    /// Bytes received within `window` before `now` (older samples are dropped).
    pub fn used(&mut self, now: Instant, window: Duration) -> u64 {
        while self
            .samples
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) >= window)
        {
            self.total -= u128::from(self.samples.pop_front().unwrap().1);
        }
        self.total.min(u128::from(u64::MAX)) as u64
    }

    /// `Some(true)` when the limit has just been reached, `Some(false)` when held downloads
    /// may go on again.
    pub fn check(&mut self, now: Instant, limit: u64, window: Duration) -> Option<bool> {
        let used = self.used(now, window);
        if !self.blocked && used >= limit {
            self.blocked = true;
            Some(true)
        } else if self.blocked && used < limit {
            self.blocked = false;
            Some(false)
        } else {
            None
        }
    }

    /// How long until enough old traffic leaves the window to go below `limit`.
    pub fn room_in(&mut self, now: Instant, limit: u64, window: Duration) -> Duration {
        self.used(now, window);
        let mut used = self.total;
        let limit = u128::from(limit);
        for (at, n) in &self.samples {
            if used < limit {
                break;
            }
            used -= u128::from(*n);
            if used < limit {
                return (*at + window).saturating_duration_since(now);
            }
        }
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: Duration = Duration::from_secs(3600);

    #[test]
    fn counts_new_bytes_across_downloads() {
        let mut q = Quota::default();
        let t = Instant::now();
        let (mut a, mut b) = (None, None);
        q.record(t, delta(&mut a, 100) + delta(&mut b, 50));
        assert_eq!(q.used(t, H), 0, "what was there before is not new");
        q.record(
            t + Duration::from_secs(1),
            delta(&mut a, 400) + delta(&mut b, 150),
        );
        assert_eq!(q.used(t + Duration::from_secs(1), H), 400);
        // Download 2 restarted from zero: nothing new from it.
        q.record(
            t + Duration::from_secs(2),
            delta(&mut a, 400) + delta(&mut b, 10),
        );
        assert_eq!(q.used(t + Duration::from_secs(2), H), 400);
    }

    #[test]
    fn idle_polls_and_expiring_coalesced_samples_keep_exact_totals() {
        let mut q = Quota::default();
        let t = Instant::now();
        let mut previous = None;
        for _ in 0..5000 {
            q.record(t, delta(&mut previous, 100));
        }
        assert!(q.samples.is_empty());
        q.record(t, delta(&mut previous, 123));
        q.record(t + Duration::from_millis(100), delta(&mut previous, 150));
        q.record(t + Duration::from_secs(1), delta(&mut previous, 10));
        q.record(t + Duration::from_secs(2), delta(&mut previous, 17));
        assert_eq!(q.samples.len(), 2);
        assert_eq!(q.used(t + Duration::from_secs(2), H), 57);
        assert_eq!(q.used(t + H, H), 7);
        assert_eq!(q.used(t + H + Duration::from_secs(2), H), 0);
    }

    #[test]
    fn blocks_at_the_limit_and_frees_when_old_traffic_leaves_the_window() {
        let mut q = Quota::default();
        let t = Instant::now();
        q.record(t, 0);
        q.record(t + Duration::from_secs(10), 1000);
        assert_eq!(q.check(t + Duration::from_secs(10), 1000, H), Some(true));
        assert_eq!(q.check(t + Duration::from_secs(20), 1000, H), None);
        let wait = q.room_in(t + Duration::from_secs(20), 1000, H);
        assert_eq!(wait, H - Duration::from_secs(10));
        assert_eq!(
            q.check(t + Duration::from_secs(10) + H, 1000, H),
            Some(false)
        );
    }
}
