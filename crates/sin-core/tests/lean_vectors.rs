//! The judge gives the verdicts the Lean model gives on the same files.
#![expect(
    clippy::indexing_slicing,
    reason = "a vector line that is too short stops the test, as a broken expectation does"
)]
use std::path::{Path, PathBuf};

use sin_core::{
    Camera, ContentHash, Dimensions, Doubt, Facts, Fraction, LocalSecond, MediaKind, Tier, Verdict,
    VisualHash, judge,
};

const VECTORS: &str = include_str!("../../../proofs/vectors.txt");

fn field<T: std::str::FromStr>(text: &str) -> Option<T> {
    (text != "-").then(|| text.parse().ok()).flatten()
}

fn facts(prefix: &str, encoded: &str) -> Facts {
    let parts: Vec<&str> = encoded.split(',').collect();
    let id: u32 = parts[0].parse().unwrap_or_default();
    let photo = parts[2] == "1";
    let extension = if photo { "jpg" } else { "mp4" };
    let scale: u32 = parts[7].parse().unwrap_or_default();
    let aspect: u32 = parts[4].parse().unwrap_or(1000);
    let (width, height) = (aspect * (1 + scale), 1000 * (1 + scale));
    Facts {
        bytes: 1,
        local: field::<u32>(parts[3])
            .and_then(|s| LocalSecond::parse_exif(&format!("2024:03:15 10:20:{s:02}"))),
        shape: Dimensions::try_new(width, height),
        camera: field::<u32>(parts[5]).and_then(|k| Camera::parse(&format!("cam{k}"))),
        visual: field::<u32>(parts[6]).map(|v| VisualHash::from_bits((1u64 << v) - 1)),
        fraction: field::<u16>(parts[8]).map(Fraction::from_thousandths),
        ..Facts::bare(
            PathBuf::from(format!("{prefix}/{id:03}.{extension}")),
            if photo { MediaKind::Photo } else { MediaKind::Video },
            ContentHash::from_bytes([parts[1].parse().unwrap_or_default(); 32]),
        )
    }
}

fn items(prefix: &str, encoded: &str) -> Vec<Facts> {
    encoded.split(';').filter(|item| !item.is_empty()).map(|item| facts(prefix, item)).collect()
}

fn id_of(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    stem.parse::<u32>().map(|id| id.to_string()).unwrap_or_default()
}

fn ids(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| id_of(p)).collect::<Vec<_>>().join("+")
}

fn encode(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Covered { by, tier: Tier::Exact } => format!("x{}", id_of(by)),
        Verdict::Covered { by, tier: Tier::Moment } => format!("m{}", id_of(by)),
        Verdict::Redundant { of } => format!("r{}", id_of(of)),
        Verdict::Import => "i".to_owned(),
        Verdict::Review { doubt: Doubt::Burst, candidates } => format!("b{}", ids(candidates)),
        Verdict::Review { doubt: Doubt::Lookalike, candidates } => format!("l{}", ids(candidates)),
        Verdict::Review { doubt: Doubt::Richer, candidates } => format!("h{}", ids(candidates)),
        Verdict::Review { doubt, .. } => format!("{doubt:?} is not in the model"),
    }
}

#[test]
fn rust_judge_agrees_with_the_lean_model_on_every_vector() {
    let scenarios: Vec<&str> = VECTORS.lines().filter(|line| !line.starts_with('#')).collect();
    assert!(scenarios.len() >= 3000);
    for (number, line) in scenarios.iter().enumerate() {
        let [library, takeout, expected]: [&str; 3] =
            line.split('|').collect::<Vec<_>>().try_into().expect("three segments");
        let actual: Vec<String> =
            judge(&items("lib", library), &items("Photos from 2024", takeout))
                .iter()
                .map(|j| encode(&j.verdict))
                .collect();
        assert_eq!(actual.join(";"), expected, "scenario {number}: {line}");
    }
}
