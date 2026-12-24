//! The judge's scenarios in `features/`.
#![expect(clippy::indexing_slicing, reason = "a test stops at the first broken expectation")]
#![expect(
    clippy::needless_pass_by_value,
    clippy::needless_pass_by_ref_mut,
    clippy::expect_used,
    clippy::panic,
    reason = "cucumber hands steps the world and their arguments in its own shapes, and a scenario stops at the first broken expectation"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use cucumber::gherkin::Step;
use cucumber::{World, given, then, when};
use sin_core::{
    Action, Camera, ContentHash, Decisions, Dimensions, Doubt, Facts, Fraction, Judgement, Layout,
    LocalSecond, MediaKind, Plan, Roots, RootsError, Tier, UtcSecond, Verdict, VisualHash,
    is_sidecar_for,
};
use time::PrimitiveDateTime;
use time::macros::format_description;

#[derive(Debug, Default, World)]
struct Scene {
    library: Vec<Facts>,
    takeout: Vec<Facts>,
    judgements: Vec<Judgement>,
    plan: Option<Plan>,
    decisions: Decisions,
    roots: Option<Result<Roots, RootsError>>,
}

type Row = BTreeMap<String, String>;

fn rows(step: &Step) -> Vec<Row> {
    let table = step.table.as_ref().expect("step needs a table");
    let (header, body) = table.rows.split_first().expect("table needs a header");
    body.iter().map(|cells| header.iter().cloned().zip(cells.iter().cloned()).collect()).collect()
}

fn cell<'a>(row: &'a Row, column: &str) -> Option<&'a str> {
    row.get(column).map(|text| text.trim()).filter(|text| !text.is_empty())
}

fn parse_unix(text: &str) -> i64 {
    let format = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    PrimitiveDateTime::parse(text, format).expect("test time").assume_utc().unix_timestamp()
}

fn facts(row: &Row) -> Facts {
    let label = cell(row, "content").expect("content column");
    let size = cell(row, "size").and_then(|text| text.split_once('x'));
    let kind = if cell(row, "kind") == Some("video") { MediaKind::Video } else { MediaKind::Photo };
    let hash_of = |text: &str| {
        ContentHash::from_bytes(std::array::from_fn(|i| {
            text.as_bytes().get(i).copied().unwrap_or_default()
        }))
    };
    Facts {
        bytes: cell(row, "bytes").map_or(1000, |text| text.parse().expect("bytes")),
        aliases: cell(row, "also").map(hash_of).into_iter().collect(),
        local: cell(row, "taken")
            .and_then(|text| LocalSecond::parse_exif(&text.replacen('-', ":", 2))),
        fraction: cell(row, "fraction").and_then(Fraction::parse_exif),
        utc: cell(row, "utc_taken").map(|text| UtcSecond::from_unix(parse_unix(text))),
        shape: size.and_then(|(w, h)| Dimensions::try_new(w.parse().ok()?, h.parse().ok()?)),
        camera: cell(row, "camera").and_then(Camera::parse),
        visual: cell(row, "visual").map(|text| VisualHash::from_bits(text.parse().expect("bits"))),
        ..Facts::bare(PathBuf::from(cell(row, "path").expect("path column")), kind, hash_of(label))
    }
}

fn shown(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn describe(verdict: &Verdict) -> (&'static str, String) {
    match verdict {
        Verdict::Covered { by, tier: Tier::Exact } => ("covered exact", shown(by)),
        Verdict::Covered { by, tier: Tier::Moment } => ("covered moment", shown(by)),
        Verdict::Redundant { of } => ("redundant", shown(of)),
        Verdict::Import => ("import", String::new()),
        Verdict::Review { doubt: Doubt::Burst, candidates } => {
            ("review burst", shown(&candidates[0]))
        }
        Verdict::Review { doubt: Doubt::Lookalike, candidates } => {
            ("review lookalike", shown(&candidates[0]))
        }
        Verdict::Review { doubt: Doubt::Richer, candidates } => {
            ("review richer", shown(&candidates[0]))
        }
    }
}

fn layout_named(name: &str) -> Layout {
    match name {
        "year-day" => Layout::YearDay,
        "year-month" => Layout::YearMonth,
        "year" => Layout::Year,
        other => panic!("unknown layout {other}"),
    }
}

#[given("the library holds")]
fn library_holds(scene: &mut Scene, step: &Step) {
    scene.library.extend(rows(step).iter().map(facts));
}

#[given("the Takeout holds")]
fn takeout_holds(scene: &mut Scene, step: &Step) {
    scene.takeout.extend(rows(step).iter().map(facts));
}

#[when("the Takeout is judged")]
fn judged(scene: &mut Scene) {
    scene.judgements = sin_core::judge(&scene.library, &scene.takeout);
}

#[when(expr = "the plan is made with the {word} layout")]
fn planned(scene: &mut Scene, layout: String) {
    judged(scene);
    let judgements = scene.judgements.clone();
    scene.plan = Some(Plan::new(&scene.library, &scene.takeout, judgements, layout_named(&layout)));
}

#[when(expr = "the reviewer imports {string} and keeps the original for {string}")]
fn reviewed(scene: &mut Scene, import: String, keep: String) {
    scene.decisions.insert(PathBuf::from(import), sin_core::Choice::ImportTakeout);
    scene.decisions.insert(PathBuf::from(keep), sin_core::Choice::KeepOriginal);
}

#[then("the verdicts are")]
fn verdicts_are(scene: &mut Scene, step: &Step) {
    let actual: Vec<_> = scene
        .judgements
        .iter()
        .map(|j| (shown(&j.takeout), describe(&j.verdict)))
        .map(|(path, (verdict, detail))| [path, verdict.to_owned(), detail])
        .collect();
    assert_eq!(
        actual,
        expected(step, ["takeout", "verdict", "detail"]),
        "each takeout gets the verdict in the table"
    );
}

#[then("the plan is")]
fn plan_is(scene: &mut Scene, step: &Step) {
    let actions = scene.plan.as_ref().expect("plan").actions(&scene.decisions);
    let actual: Vec<_> = actions
        .iter()
        .map(|action| match action {
            Action::Copy(job) => [shown(&job.from), "copy".into(), shown(&job.to)],
            Action::Skip { path, .. } => [shown(path), "skip".into(), String::new()],
            Action::Decide { path, .. } => [shown(path), "decide".into(), String::new()],
        })
        .collect();
    assert_eq!(
        actual,
        expected(step, ["takeout", "action", "destination"]),
        "each takeout gets the action in the table"
    );
}

fn expected(step: &Step, columns: [&str; 3]) -> Vec<[String; 3]> {
    let pick =
        |row: &Row, column: &str| row.get(column).map(|c| c.trim().to_owned()).unwrap_or_default();
    rows(step).iter().map(|row| columns.map(|column| pick(row, column))).collect()
}

#[then(expr = "{string} is the sidecar for {string}")]
fn is_sidecar(_: &mut Scene, json: String, media: String) {
    assert!(is_sidecar_for(&media, &json), "the JSON file belongs to the photo");
}

#[then(expr = "{string} is not the sidecar for {string}")]
fn is_not_sidecar(_: &mut Scene, json: String, media: String) {
    assert!(!is_sidecar_for(&media, &json), "the JSON file does not belong to the photo");
}

#[when(expr = "roots are chosen with library {string} and takeout {string}")]
fn roots_chosen(scene: &mut Scene, library: String, takeout: String) {
    scene.roots = Some(Roots::try_new(library.into(), takeout.into()));
}

#[then(expr = "the roots are {word}")]
fn roots_outcome(scene: &mut Scene, outcome: String) {
    let accepted = scene.roots.as_ref().is_some_and(Result::is_ok);
    assert_eq!(
        accepted,
        outcome == "accepted",
        "the folders are accepted or refused as the table says"
    );
}

fn main() {
    futures::executor::block_on(Scene::cucumber().fail_on_skipped().run_and_exit("features"));
}
