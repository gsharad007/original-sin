//! What people do with the app, timed: opening a library, browsing,
//! editing, exporting, and looking at photos with the models.
//!
//! `cargo bench --bench workload -- [name...]` runs the tasks whose names
//! hold any of the words. The models are used where `scripts/models.sh`
//! says they are, and the photos of any folder `SIN_WORKLOAD_PHOTOS` names.

use std::error::Error;
use std::io::Write as _;
use std::time::Duration;

#[path = "workload/edits.rs"]
mod edits;
#[path = "workload/finding.rs"]
mod finding;
#[path = "workload/library.rs"]
mod library;
#[path = "workload/models.rs"]
mod models;
#[path = "workload/photos.rs"]
mod photos;
#[path = "workload/raw.rs"]
mod raw;
#[path = "workload/samples.rs"]
mod samples;
#[path = "workload/window.rs"]
mod window;

/// A step that may fail, which ends the run.
type Done<T = ()> = Result<T, Box<dyn Error>>;

/// How long each task is repeated for, and how often at least.
const LONG_ENOUGH: Duration = Duration::from_millis(500);
const FEWEST: usize = 3;

/// The tasks asked for, each timed and written down as it ends.
struct Bench {
    wanted: Vec<String>,
}

impl Bench {
    fn wants(&self, name: &str) -> bool {
        self.wanted.is_empty() || self.wanted.iter().any(|word| name.contains(word.as_str()))
    }

    /// Whether a task whose name holds one of these may be wanted, so that
    /// what they work on is made only for them.
    fn wants_any(&self, names: &[&str]) -> bool {
        let is_part = |name: &&str| self.wanted.iter().any(|word| word.contains(*name));
        names.iter().any(|name| self.wants(name) || is_part(name))
    }

    /// Repeats a task and tells its quickest and middle times.
    fn time<T>(&self, name: &str, mut task: impl FnMut() -> T) -> Done {
        if !self.wants(name) {
            return Ok(());
        }
        let began = sin_imaging::clock::instant();
        let mut times = Vec::new();
        while times.len() < FEWEST || began.elapsed() < LONG_ENOUGH {
            let start = sin_imaging::clock::instant();
            std::hint::black_box(task());
            times.push(start.elapsed());
        }
        times.sort_unstable();
        let least = times.first().copied().unwrap_or_default();
        let middle = times.get(times.len() / 2).copied().unwrap_or_default();
        let (least, middle) = (least.as_secs_f64() * 1e3, middle.as_secs_f64() * 1e3);
        let runs = times.len();
        writeln!(std::io::stdout(), "{name:<34} {least:>10.3} {middle:>10.3} ms {runs:>6}")?;
        Ok(())
    }
}

fn main() -> Done {
    let words = std::env::args().skip(1).filter(|word| !word.starts_with('-'));
    let bench = Bench { wanted: words.collect() };
    photos::run(&bench)?;
    edits::run(&bench)?;
    library::run(&bench)?;
    finding::run(&bench)?;
    models::run(&bench)?;
    window::run(&bench)
}
