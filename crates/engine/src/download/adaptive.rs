use std::time::{Duration, Instant};

#[derive(Default)]
struct Lane {
    weight: u8,
    active: usize,
    sample: Option<Instant>,
    bytes: u64,
    rate: u64,
    until: Option<Instant>,
    losses: u8,
    recovered_bytes: u64,
}

#[derive(Default)]
pub(super) struct Control {
    lanes: Vec<Lane>,
    max: usize,
    limit: usize,
    next_change: Option<Instant>,
    slow_writes: u8,
}

impl Control {
    pub(super) fn configure(&mut self, count: usize, max: usize) {
        *self = Self {
            max,
            limit: max,
            ..Self::default()
        };
        self.lanes.resize_with(count, Lane::default);
    }
    pub(super) fn weights(&mut self, weights: &[u8]) {
        for (lane, w) in self.lanes.iter_mut().zip(weights) {
            lane.weight = (*w).clamp(1, 10);
        }
    }
    pub(super) fn enter(&mut self, i: usize) {
        let l = &mut self.lanes[i];
        if l.active == 0 {
            l.sample = Some(Instant::now());
            l.bytes = 0;
        }
        l.active += 1;
    }
    pub(super) fn leave(&mut self, i: usize) {
        self.lanes[i].active -= 1;
    }
    pub(super) fn record(&mut self, i: usize, n: u64, now: Instant) -> bool {
        let l = &mut self.lanes[i];
        let mut rejoined = false;
        // A late packet from a previous request must not clear a fresh cooldown.
        if l.losses > 0 && l.until.is_none_or(|end| now >= end) {
            l.recovered_bytes += n;
            if l.recovered_bytes >= 256 * 1024 {
                l.losses = 0;
                rejoined = true;
            }
        }
        let elapsed = now.saturating_duration_since(*l.sample.get_or_insert(now));
        l.bytes += n;
        if elapsed >= Duration::from_millis(300) {
            let sample = (l.bytes as f64 / elapsed.as_secs_f64()) as u64;
            l.rate = if l.rate == 0 {
                sample
            } else {
                (l.rate * 3 + sample) / 4
            };
            l.sample = Some(now);
            l.bytes = 0;
        }
        rejoined
    }
    pub(super) fn blocked(&self, i: usize, now: Instant) -> bool {
        self.lanes[i].until.is_some_and(|t| t > now)
    }
    pub(super) fn disconnect(&mut self, i: usize, now: Instant) -> bool {
        let l = &mut self.lanes[i];
        // Multiple sockets can fail together. Count one outage per cooldown,
        // preserve Retry-After, and back off only if the route keeps failing.
        if l.until.is_none_or(|end| now >= end) {
            l.losses = (l.losses + 1).min(4);
            l.until = Some(now + Duration::from_secs(1 << (l.losses - 1)));
            l.recovered_bytes = 0;
            l.rate = 0;
        }
        (0..self.lanes.len()).any(|j| !self.blocked(j, now))
    }
    pub(super) fn throttle(&mut self, i: usize, delay: Option<Duration>, now: Instant) {
        let end = now
            + delay
                .unwrap_or(Duration::from_secs(3))
                .clamp(Duration::from_millis(250), Duration::from_secs(300));
        let l = &mut self.lanes[i];
        l.until = Some(l.until.map_or(end, |old| old.max(end)));
        l.rate = 0;
    }
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        if self.lanes.iter().map(|l| l.active).sum::<usize>() >= self.limit {
            return Some(Duration::from_millis(40));
        }
        if (0..self.lanes.len()).any(|i| !self.blocked(i, now)) {
            return None;
        }
        self.lanes
            .iter()
            .filter_map(|l| l.until)
            .min()
            .map(|t| t.saturating_duration_since(now).min(Duration::from_secs(1)))
    }
    pub(super) fn pick(&self, preferred: usize, now: Instant) -> usize {
        self.pick_allowed(preferred, now, |_| true)
            .unwrap_or(preferred)
    }
    pub(super) fn pick_allowed(
        &self,
        preferred: usize,
        now: Instant,
        allowed: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        // Keep one stream per available network, then weight spare streams by
        // measured aggregate throughput divided by the new stream count.
        let eligible = |&i: &usize| allowed(i) && !self.blocked(i, now);
        let best = (0..self.lanes.len())
            .filter(eligible)
            .map(|i| self.lanes[i].rate)
            .max()
            .unwrap_or(0);
        (0..self.lanes.len()).filter(eligible).max_by_key(|&i| {
            let l = &self.lanes[i];
            let stale = l.active > 0
                && l.sample
                    .is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_secs(2));
            let estimate = if l.rate == 0 {
                if best == 0 {
                    1 << 20
                } else {
                    (best / 2).max(1)
                }
            } else {
                l.rate
            };
            let weight = estimate.saturating_mul(u64::from(l.weight.max(1)));
            (
                l.losses > 0 && l.active == 0,
                l.active == 0,
                !stale,
                l.losses == 0,
                weight / (1 + l.active as u64),
                i == preferred,
            )
        })
    }
    pub(super) fn disk(&mut self, elapsed: Duration, now: Instant) {
        if self.next_change.is_some_and(|t| t > now) {
            return;
        }
        if elapsed >= Duration::from_millis(120) {
            self.slow_writes += 1;
            if self.slow_writes < 2 {
                return;
            }
            self.limit = self.limit.div_ceil(2);
        } else {
            self.slow_writes = 0;
            if self.limit >= self.max || elapsed > Duration::from_millis(40) {
                return;
            }
            self.limit += 1;
        }
        self.slow_writes = 0;
        self.next_change = Some(now + Duration::from_secs(1));
    }
    pub(super) fn can_help(&self) -> bool {
        self.limit == self.max
            && self.max > 1
            && self.lanes.iter().map(|l| l.active).sum::<usize>() == 1
    }
}

#[test]
fn cooldown_respects_throttles_and_recovers_without_a_retry_storm() {
    let mut c = Control::default();
    c.configure(3, 8);
    let now = Instant::now();
    c.throttle(1, Some(Duration::from_secs(10)), now);
    assert!(c.disconnect(0, now));
    c.disconnect(0, now);
    c.disconnect(1, now);
    assert_eq!(c.pick(0, now), 2);
    assert_eq!(c.pick_allowed(0, now, |i| i != 2), None);
    let later = now + Duration::from_secs(1);
    assert_eq!(c.pick(2, later), 0);
    c.enter(0);
    assert_eq!(c.pick(0, later), 2);
    c.leave(0);
    c.disconnect(0, later);
    assert!(c.blocked(0, later + Duration::from_secs(1)));
    assert!(c.blocked(1, later + Duration::from_secs(8)));
    let back = later + Duration::from_secs(2);
    assert!(!c.record(0, 128 * 1024, back));
    assert!(c.record(0, 128 * 1024, back));
    assert!(!c.record(0, 256 * 1024, back));
    c.disconnect(0, back);
    assert!(!c.blocked(0, back + Duration::from_secs(1)));
}

#[test]
fn spare_workers_follow_rate_without_starving_a_lane() {
    let mut c = Control::default();
    c.configure(3, 8);
    for i in 0..3 {
        c.enter(i)
    }
    let now = Instant::now() + Duration::from_secs(1);
    for (i, n) in [1, 8, 2].into_iter().enumerate() {
        c.record(i, n << 20, now);
    }
    assert_eq!(c.pick(0, now), 1);
    c.leave(0);
    assert_eq!(c.pick(1, now), 0);
}
#[test]
fn throttles_are_independent_and_expire() {
    let mut c = Control::default();
    c.configure(2, 8);
    let now = Instant::now();
    c.throttle(0, Some(Duration::from_secs(5)), now);
    c.throttle(0, None, now);
    assert_eq!(c.pick(0, now), 1);
    assert_eq!(c.wait(now), None);
    c.throttle(1, None, now);
    assert!(c.wait(now).is_some());
    assert!(c.blocked(0, now + Duration::from_secs(4)));
    assert!(!c.blocked(1, now + Duration::from_secs(4)));
    assert_eq!(c.pick(0, now + Duration::from_secs(5)), 0);
}
#[test]
fn disk_pressure_parks_then_restores_workers() {
    let mut c = Control::default();
    c.configure(2, 4);
    c.enter(0);
    c.enter(1);
    let now = Instant::now();
    for _ in 0..2 {
        c.disk(Duration::from_millis(150), now);
    }
    assert!(c.wait(now).is_some());
    assert_eq!(c.limit, 2);
    for n in 1..=2 {
        c.disk(Duration::from_millis(1), now + Duration::from_secs(n));
    }
    assert_eq!(c.limit, 4);
    assert_eq!(c.wait(now), None);
}

#[test]
fn stalled_and_unmeasured_lanes_preserve_known_capacity() {
    let mut c = Control::default();
    c.configure(3, 8);
    for i in 0..3 {
        c.enter(i);
    }
    let now = Instant::now() + Duration::from_secs(1);
    c.record(0, 2 << 20, now);
    c.record(1, 8 << 20, now);
    assert_eq!(c.pick(0, now), 1);
    c.weights(&[8, 1, 1]);
    assert_eq!(c.pick(1, now), 0);
    let later = now + Duration::from_secs(3);
    c.record(1, 24 << 20, later);
    assert_eq!(c.pick(0, later), 1);
    c.throttle(1, None, later);
    assert_ne!(c.pick(1, later), 1);
}
