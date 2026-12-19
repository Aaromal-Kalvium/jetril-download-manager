use std::time::{Duration, Instant};

#[derive(Default)]
struct Lane {
    active: usize,
    sample: Option<Instant>,
    bytes: u64,
    rate: u64,
    until: Option<Instant>,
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
    pub(super) fn record(&mut self, i: usize, n: u64, now: Instant) {
        let l = &mut self.lanes[i];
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
    }
    pub(super) fn blocked(&self, i: usize, now: Instant) -> bool {
        self.lanes[i].until.is_some_and(|t| t > now)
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
        // Keep one stream per available network, then weight spare streams by
        // measured aggregate throughput divided by the new stream count.
        let known = self.lanes.iter().all(|l| l.rate > 0);
        (0..self.lanes.len())
            .filter(|&i| !self.blocked(i, now))
            .max_by_key(|&i| {
                let l = &self.lanes[i];
                let weight = if known { l.rate } else { 1 << 20 };
                (
                    l.active == 0,
                    weight / (1 + l.active as u64),
                    i == preferred,
                )
            })
            .unwrap_or(preferred)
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
fn spare_workers_follow_rate_without_starving_a_lane() {
    let mut c = Control::default();
    c.configure(3, 8);
    for i in 0..3 {
        c.enter(i)
    }
    let now = Instant::now() + Duration::from_secs(1);
    for (i, n) in [1, 8, 2].into_iter().enumerate() {
        c.record(i, n << 20, now)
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
