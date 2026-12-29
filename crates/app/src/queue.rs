//! Download queues (notes/ENGINE.md §5, IDM's scheduler help): a queue downloads N files at a
//! time in list order; a temporary failure moves to the end and retries with backoff (or up to
//! a retry limit); finished files leave download queues; a queue with nothing left to start or
//! running stops.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// IDM: "If the file that IDM cannot download is left alone in the queue, IDM will retry …
/// with 30 seconds interval".
pub const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub start_on_startup: bool,
    /// Daily start time (h, m, s) and the weekdays it applies to (Sunday first).
    pub start_at: Option<(u8, u8, u8)>,
    pub days: [bool; 7],
    pub stop_at: Option<(u8, u8, u8)>,
    /// "Number of retries for each file if downloading failed" (None = retry forever).
    pub retries: Option<u32>,
    /// "Once at" this date (year, month, day) instead of "Daily".
    pub once: Option<(i32, u32, u32)>,
    /// When the queue is done: open this file, hang up, exit, turn the computer off.
    pub open_when_done: Option<String>,
    pub hang_up: bool,
    pub exit_when_done: bool,
    pub turn_off: Option<TurnOff>,
    /// With `turn_off`: don't let other programs delay it.
    pub force_close: bool,
    /// "Wake the computer to run this queue" (#142): woken shortly before `start_at`, kept
    /// awake while the queue runs (wake.rs).
    pub wake: bool,
}

/// What happens when a queue, or one download, is done (besides opening a file).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WhenDone {
    pub hang_up: bool,
    pub exit: bool,
    pub turn_off: Option<TurnOff>,
    /// With `turn_off`: don't let other programs delay it.
    pub force: bool,
}

/// "Turn off computer when done" modes, in IDM's combo order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnOff {
    ShutDown,
    Sleep,
    Hibernate,
}

impl Schedule {
    pub fn when_done(&self) -> WhenDone {
        WhenDone {
            hang_up: self.hang_up,
            exit: self.exit_when_done,
            turn_off: self.turn_off,
            force: self.force_close,
        }
    }

    /// Whether the start time applies on this day: "Once at" its date, else "Daily" on the
    /// checked weekdays. `weekday` counts from Sunday = 0.
    pub fn starts_on(&self, date: (i32, u32, u32), weekday: usize) -> bool {
        match self.once {
            Some(d) => d == date,
            None => self.days[weekday % 7],
        }
    }
}

impl TurnOff {
    pub const ALL: [TurnOff; 3] = [TurnOff::ShutDown, TurnOff::Sleep, TurnOff::Hibernate];
    pub const LABELS: [&'static str; 3] = [
        // i18n: what the computer does when the queue is done (verb: shut down the computer)
        crate::i18n::mark("Shut down"),
        // i18n: what the computer does when the queue is done (verb: put it to sleep)
        crate::i18n::mark("Sleep"),
        // i18n: what the computer does when the queue is done (verb: hibernate it)
        crate::i18n::mark("Hibernate"),
    ];
}

impl Default for Schedule {
    fn default() -> Self {
        // IDM's defaults: unchecked, 11:00:00 PM / 7:30:00 AM, all days, 10 retries when enabled.
        Schedule {
            start_on_startup: false,
            start_at: None,
            days: [true; 7],
            stop_at: None,
            retries: None,
            once: None,
            open_when_done: None,
            hang_up: false,
            exit_when_done: false,
            turn_off: None,
            force_close: false,
            wake: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    pub name: String,
    /// "Download N files at the same time".
    pub files_at_once: u32,
    /// Download ids in queue order.
    pub items: Vec<u64>,
    /// Synchronization queues keep finished files (they are re-checked, not removed).
    pub sync: bool,
    #[serde(default)]
    pub schedule: Schedule,
    #[serde(skip)]
    pub running: bool,
}

impl Queue {
    pub fn new(name: &str, sync: bool) -> Self {
        Queue {
            name: name.into(),
            // "Download 4 files at the same time", as the user's IDM shows (D-012).
            files_at_once: 4,
            items: Vec::new(),
            sync,
            schedule: Schedule::default(),
            running: false,
        }
    }
}

/// What a queue needs to know about one of its downloads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Member {
    /// Not started, or stopped: can start now.
    Waiting,
    /// Stopped by hand while the queue runs: left alone until started again (#341).
    Held,
    Running,
    Complete,
    /// Failed `tries` times, last at `at`.
    Failed {
        at: Instant,
        tries: u32,
    },
}

/// Delay queue-level retries after connection-level retries are exhausted.
pub fn retry_delay(tries: u32) -> Duration {
    (RETRY_DELAY * (1 << tries.saturating_sub(1).min(4))).min(Duration::from_secs(300))
}

/// The ids to start now: in queue order, up to `files_at_once` running at once. Failed files
/// wait at least `RETRY_DELAY` and are skipped after `retries` attempts.
#[cfg(test)]
pub fn to_start(q: &Queue, member: impl Fn(u64) -> Member, now: Instant) -> Vec<u64> {
    prioritized(
        q,
        std::iter::empty(),
        |id| (member(id), Default::default()),
        now,
    )
}

/// Preserve the download list order for ties. Files belonging to a saved
/// queue already count against that queue and must never be counted twice.
pub fn standalone(queues: &[Queue], candidates: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut ids: Vec<_> = candidates.collect();
    if ids.is_empty() {
        return ids;
    }
    let mut remaining: std::collections::HashSet<_> = ids.iter().copied().collect();
    for id in queues.iter().flat_map(|q| &q.items) {
        remaining.remove(id);
        if remaining.is_empty() {
            return Vec::new();
        }
    }
    ids.retain(|id| remaining.remove(id));
    ids
}

/// Read each membership record once. A later running file can shrink the
/// available slots, so trim candidates only after all occupied slots are known.
pub fn prioritized(
    q: &Queue,
    extra: impl Iterator<Item = u64>,
    lookup: impl Fn(u64) -> (Member, crate::model::PackagePriority),
    now: Instant,
) -> Vec<u64> {
    use crate::model::PackagePriority;
    let mut free = q.files_at_once.max(1) as usize;
    let mut high = Vec::new();
    let mut normal = Vec::new();
    let mut low = Vec::new();
    for id in q.items.iter().copied().chain(extra) {
        let (member, priority) = lookup(id);
        if member == Member::Running {
            free -= 1;
            if free == 0 {
                return Vec::new();
            }
            continue;
        }
        if high.len() >= free {
            continue;
        }
        let ready = match member {
            Member::Waiting => true,
            Member::Failed { at, tries } => {
                q.schedule.retries.is_none_or(|max| tries < max)
                    && now.saturating_duration_since(at) >= retry_delay(tries)
            }
            Member::Running | Member::Complete | Member::Held => false,
        };
        if ready {
            match priority {
                PackagePriority::High => high.push(id),
                PackagePriority::Normal if high.len() + normal.len() < free => normal.push(id),
                PackagePriority::Low if high.len() + normal.len() + low.len() < free => {
                    low.push(id)
                }
                _ => {}
            }
        }
    }
    let mut picks = Vec::new();
    for group in [high, normal, low] {
        if picks.is_empty() {
            picks = group;
            picks.truncate(free);
        } else {
            picks.extend(group.into_iter().take(free - picks.len()));
        }
        if picks.len() == free {
            break;
        }
    }
    picks
}

/// True when the queue has nothing running and nothing it may still start (now or after a
/// retry delay): processing is finished.
pub fn finished(q: &Queue, member: impl Fn(u64) -> Member) -> bool {
    q.items.iter().all(|id| match member(*id) {
        Member::Complete => true,
        Member::Failed { tries, .. } => q.schedule.retries.is_some_and(|max| tries >= max),
        Member::Waiting | Member::Held | Member::Running => false,
    })
}

/// A failed file goes to the end of the queue.
pub fn requeue_failed(q: &mut Queue, id: u64) {
    if let Some(i) = q.items.iter().position(|x| *x == id) {
        let v = q.items.remove(i);
        q.items.push(v);
    }
}

/// Did the clock pass `t` (h, m, s) between `prev` and `now` (seconds since midnight)?
pub fn crossed(t: (u8, u8, u8), prev: u32, now: u32) -> bool {
    let s = t.0 as u32 * 3600 + t.1 as u32 * 60 + t.2 as u32;
    if prev <= now {
        prev < s && s <= now
    } else {
        s > prev || s <= now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: u32, items: &[u64]) -> Queue {
        Queue {
            files_at_once: n,
            items: items.to_vec(),
            ..Queue::new("Main download queue", false)
        }
    }

    #[test]
    fn reads_each_queue_member_once_even_with_late_running_files() {
        use crate::model::PackagePriority::*;
        let queue = q(4, &(1..=4999).collect::<Vec<_>>());
        let reads = std::cell::Cell::new(0);
        let picks = prioritized(
            &queue,
            [5000].into_iter(),
            |id| {
                reads.set(reads.get() + 1);
                (
                    if id >= 4999 {
                        Member::Running
                    } else {
                        Member::Waiting
                    },
                    if id == 4998 { High } else { Normal },
                )
            },
            Instant::now(),
        );
        assert_eq!(picks, [4998, 1]);
        assert_eq!(reads.get(), 5000);
    }

    #[test]
    fn standalone_transfers_share_only_main_slots_and_keep_list_order() {
        let queues = [q(2, &[1, 2]), q(1, &[3])];
        let state = |id| {
            (
                if matches!(id, 3 | 4) {
                    Member::Running
                } else {
                    Member::Waiting
                },
                Default::default(),
            )
        };
        let now = Instant::now();
        let active = standalone(&queues, [3, 4].into_iter());
        assert_eq!(active, [4]);
        assert_eq!(prioritized(&queues[0], active.into_iter(), state, now), [1]);
        let selected = standalone(&queues, [9, 3, 4, 7, 1, 9].into_iter());
        assert_eq!(selected, [9, 4, 7]);
        let requested = |id| {
            if id <= 2 {
                (Member::Held, Default::default())
            } else {
                state(id)
            }
        };
        assert_eq!(
            prioritized(&queues[0], selected.into_iter(), requested, now),
            [9]
        );
    }

    #[test]
    fn stable_priorities_match_reference_with_late_occupancy() {
        use crate::model::PackagePriority::*;
        let now = Instant::now();
        let variants = [
            (Member::Waiting, High),
            (Member::Waiting, Normal),
            (Member::Waiting, Low),
            (Member::Held, High),
            (Member::Running, Low),
        ];
        // All five-entry combinations, with the last two outside the saved queue.
        for mut code in 0..variants.len().pow(5) {
            let entries: [_; 5] = std::array::from_fn(|_| {
                let entry = variants[code % variants.len()];
                code /= variants.len();
                entry
            });
            let lookup = |id: u64| entries[id as usize];
            let occupied = entries.iter().filter(|e| e.0 == Member::Running).count();
            let mut ready: Vec<_> = (0..5)
                .filter(|&id| lookup(id).0 == Member::Waiting)
                .collect();
            ready.sort_by_key(|&id| match lookup(id).1 {
                High => 0,
                Normal => 1,
                Low => 2,
            });
            for cap in 0..=5 {
                let expected = ready
                    .len()
                    .min((cap.max(1) as usize).saturating_sub(occupied));
                assert_eq!(
                    prioritized(&q(cap, &[0, 1, 2]), 3..5, lookup, now),
                    &ready[..expected]
                );
            }
        }
    }

    #[test]
    fn schedule_5000_links() {
        use crate::model::PackagePriority::*;
        let mut queue = q(6, &(1..=5000).collect::<Vec<_>>());
        let now = Instant::now();
        let state = |id| match id {
            1 => Member::Held,
            2 => Member::Failed { at: now, tries: 1 },
            5000 => Member::Running,
            _ => Member::Waiting,
        };
        let rank = |id| match id {
            1 | 2 | 4998 | 4999 => High,
            3 | 4 => Normal,
            _ => Low,
        };
        assert_eq!(
            prioritized(&queue, std::iter::empty(), |id| (state(id), rank(id)), now),
            vec![4998, 4999, 3, 4, 5]
        );
        queue.files_at_once = 1;
        assert!(
            prioritized(&queue, std::iter::empty(), |id| (state(id), rank(id)), now).is_empty()
        );
        queue.files_at_once = 2;
        assert!(
            prioritized(
                &queue,
                [5001].into_iter(),
                |id| (
                    if id == 5001 {
                        Member::Running
                    } else {
                        state(id)
                    },
                    rank(id)
                ),
                now
            )
            .is_empty()
        );
    }

    #[test]
    fn starts_in_order_up_to_the_limit() {
        let now = Instant::now();
        let st = |id| {
            if id == 1 {
                Member::Running
            } else {
                Member::Waiting
            }
        };
        assert_eq!(to_start(&q(2, &[1, 2, 3]), st, now), vec![2]);
        assert_eq!(to_start(&q(3, &[1, 2, 3]), st, now), vec![2, 3]);
        assert!(to_start(&q(1, &[1, 2, 3]), st, now).is_empty());
    }

    /// #341: Stop in a running queue is left alone, and the queue isn't over because of it.
    #[test]
    fn a_download_stopped_by_hand_is_not_started_again() {
        let st = |id| {
            if id == 1 {
                Member::Held
            } else {
                Member::Waiting
            }
        };
        let now = Instant::now();
        assert_eq!(to_start(&q(2, &[1, 2]), st, now), vec![2]);
        assert!(to_start(&q(2, &[1]), st, now).is_empty());
        assert!(!finished(&q(1, &[1]), st));
    }

    #[test]
    fn failed_files_wait_and_respect_the_retry_limit() {
        let t0 = Instant::now();
        let failed = |tries| move |_| Member::Failed { at: t0, tries };
        assert!(
            to_start(&q(1, &[7]), failed(1), t0).is_empty(),
            "30 s delay"
        );
        assert_eq!(to_start(&q(1, &[7]), failed(1), t0 + RETRY_DELAY), vec![7]);
        let mixed = q(1, &[7, 8]);
        let retrying = |id| {
            if id == 7 {
                failed(2)(id)
            } else {
                Member::Waiting
            }
        };
        assert_eq!(
            to_start(&mixed, retrying, t0 + Duration::from_secs(59)),
            vec![8]
        );
        assert_eq!(
            to_start(&mixed, retrying, t0 + Duration::from_secs(60)),
            vec![7]
        );
        let mut limited = q(1, &[7]);
        limited.schedule.retries = Some(2);
        assert!(to_start(&limited, failed(2), t0 + RETRY_DELAY).is_empty());
        assert!(finished(&limited, failed(2)));
        assert!(
            !finished(&q(1, &[7]), failed(9)),
            "no limit: keeps retrying"
        );
    }

    #[test]
    fn once_at_a_date_or_daily_on_checked_days() {
        let mut s = Schedule::default();
        s.days[0] = false; // not on Sundays
        assert!(!s.starts_on((2026, 11, 1), 0));
        assert!(s.starts_on((2026, 11, 2), 1));
        s.once = Some((2026, 11, 3));
        assert!(!s.starts_on((2026, 11, 2), 1), "only on its date");
        assert!(s.starts_on((2026, 11, 3), 2));
    }

    #[test]
    fn failed_file_moves_to_the_end() {
        let mut qq = q(1, &[1, 2, 3]);
        requeue_failed(&mut qq, 1);
        assert_eq!(qq.items, vec![2, 3, 1]);
    }

    #[test]
    fn schedule_time_crossing() {
        let eleven_pm = (23, 0, 0);
        assert!(crossed(eleven_pm, 82_799, 82_800));
        assert!(!crossed(eleven_pm, 82_800, 82_801));
        assert!(crossed((0, 0, 5), 86_398, 6), "across midnight");
    }
}

#[test]
fn retry_backoff_is_bounded() {
    assert_eq!(retry_delay(1).as_secs(), 30);
    assert_eq!(retry_delay(2).as_secs(), 60);
    assert_eq!(retry_delay(3).as_secs(), 120);
    assert_eq!(retry_delay(u32::MAX).as_secs(), 300);
}
