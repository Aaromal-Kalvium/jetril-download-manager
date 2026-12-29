//! Profile the desktop queue algorithm without linking the Windows UI.
use model::PackagePriority::{self, *};
use queue::{Member, Queue};
use std::time::Duration;
use std::{collections::HashMap, hint::black_box, time::Instant};

#[allow(dead_code)]
#[path = "../../../crates/app/src/queue.rs"]
mod queue;

// Only the three priority variants and translation markers are needed by queue.rs.
mod model {
    #[derive(Default, Copy, Clone)]
    pub enum PackagePriority {
        High,
        #[default]
        Normal,
        Low,
    }
}
mod i18n {
    pub const fn mark(label: &'static str) -> &'static str {
        label
    }
}

#[cfg(feature = "heap")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

struct Batch {
    q: Queue,
    rows: Vec<(u64, (Member, PackagePriority))>,
    states: HashMap<u64, (Member, PackagePriority)>,
    now: Instant,
}

impl Batch {
    fn new(case: &str) -> Self {
        let mut q = Queue::new("profile", false);
        q.files_at_once = 4;
        q.items.extend(1..=5000);
        let rows: Vec<_> = q
            .items
            .iter()
            .map(|&id| {
                let state = match case {
                    "full" if id <= 4 => Member::Running,
                    "late" if id > 4997 => Member::Running,
                    _ => Member::Waiting,
                };
                let rank = match case {
                    "mixed" if id > 4998 => High,
                    "mixed" if id % 2 != 0 => Low,
                    _ => Normal,
                };
                (id, (state, rank))
            })
            .collect();
        Self {
            q,
            states: rows.iter().copied().collect(),
            rows,
            now: Instant::now(),
        }
    }
    fn select_from_rows(&self) -> Vec<u64> {
        let map: HashMap<_, _> = self.rows.iter().copied().collect();
        let active = queue::standalone(
            std::slice::from_ref(&self.q),
            self.rows
                .iter()
                .filter_map(|&(id, (state, _))| (state == Member::Running).then_some(id)),
        );
        queue::prioritized(&self.q, active.into_iter(), |id| map[&id], self.now)
    }

    fn tick(&self) -> Vec<u64> {
        queue::prioritized(&self.q, std::iter::empty(), |id| self.states[&id], self.now)
    }
}

fn main() {
    let cases = ["normal", "mixed", "late", "full"].map(|case| (case, Batch::new(case)));
    for ((_, batch), expected) in
        cases
            .iter()
            .zip([vec![1, 2, 3, 4], vec![4999, 5000, 2, 4], vec![1], vec![]])
    {
        assert_eq!(batch.tick(), expected);
        assert_eq!(batch.select_from_rows(), expected);
    }
    #[cfg(feature = "heap")]
    {
        let _profile = dhat::Profiler::builder()
            .file_name("queue-heap.json")
            .build();
        for (case, batch) in &cases {
            let before = dhat::HeapStats::get();
            for _ in 0..100 {
                black_box(batch.tick());
            }
            let after = dhat::HeapStats::get();
            println!(
                "{case} 100 ticks: {} allocations / {} bytes",
                after.total_blocks - before.total_blocks,
                after.total_bytes - before.total_bytes
            );
        }
    }
    #[cfg(feature = "trace")]
    {
        let client = tracy_client::Client::start();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !tracy_client::Client::is_connected() {
            assert!(
                Instant::now() < deadline,
                "Start tracy-capture on localhost"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        for _ in 0..300 {
            for (case, batch) in &cases {
                let zone = tracy_client::span!("schedule 5000");
                zone.emit_text(case);
                black_box(batch.tick());
            }
            client.frame_mark();
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if !cfg!(any(feature = "heap", feature = "trace")) {
        let mut c = criterion::Criterion::default()
            .without_plots()
            .sample_size(30)
            .warm_up_time(Duration::from_secs(1))
            .measurement_time(Duration::from_secs(3))
            .configure_from_args();
        for (case, batch) in &cases {
            c.bench_function(case, |b| b.iter(|| black_box(batch.tick())));
        }
        for (case, batch) in &cases {
            c.bench_function(&format!("rows-{case}"), |b| {
                b.iter(|| black_box(batch.select_from_rows()))
            });
        }
        c.final_summary();
    }
}
