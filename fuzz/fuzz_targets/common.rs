use sin_core::{Action, Decisions, Layout, Plan, Roots};
use sin_engine::{Cancel, Rewritten, Scan, ScanOptions, Thoroughness, absolve, scan};

pub fn settle(roots: &Roots) -> Option<Scan> {
    let options = ScanOptions::new(Thoroughness::Deep);
    scan(roots, &options, &Cancel::default(), &|_| {}).ok()
}

pub fn import_everything(roots: &Roots, found: Scan) {
    let plan = Plan::new(&found.library, &found.takeout, found.judgements, Layout::YearDay);
    let jobs: Vec<_> = plan
        .actions(&Decisions::new())
        .into_iter()
        .filter_map(|action| if let Action::Copy(job) = action { Some(job) } else { None })
        .collect();
    drop(absolve(roots, (&jobs, &Rewritten::default(), &|_, _| Ok(false)), &Cancel::default(), &|_| {}));
}
