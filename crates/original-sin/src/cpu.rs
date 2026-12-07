const REQUIRED: [&str; 8] = ["avx", "avx2", "bmi1", "bmi2", "fma", "lzcnt", "movbe", "f16c"];

pub fn check() -> Result<(), String> {
    check_with(detected)
}

pub fn check_with(has: impl Fn(&str) -> bool) -> Result<(), String> {
    let missing: Vec<_> = REQUIRED.into_iter().filter(|feature| !has(feature)).collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "This processor lacks {}. Original Sin needs an x86-64-v3 processor (AVX2 class).",
            missing.join(", ")
        ))
    }
}

#[cfg(target_arch = "x86_64")]
fn detected(feature: &str) -> bool {
    match feature {
        "avx" => is_x86_feature_detected!("avx"),
        "avx2" => is_x86_feature_detected!("avx2"),
        "bmi1" => is_x86_feature_detected!("bmi1"),
        "bmi2" => is_x86_feature_detected!("bmi2"),
        "fma" => is_x86_feature_detected!("fma"),
        "lzcnt" => is_x86_feature_detected!("lzcnt"),
        "movbe" => is_x86_feature_detected!("movbe"),
        "f16c" => is_x86_feature_detected!("f16c"),
        _ => false,
    }
}

#[cfg(not(target_arch = "x86_64"))]
const fn detected(_: &str) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capable_processor_passes() {
        assert_eq!(check_with(|_| true), Ok(()));
    }

    #[test]
    fn every_missing_feature_is_named() {
        let reason = check_with(|_| false).expect_err("nothing present");
        for feature in REQUIRED {
            assert!(reason.contains(feature), "{feature}");
        }
    }

    #[test]
    fn only_the_missing_features_are_named() {
        let reason =
            check_with(|feature| feature != "avx2" && feature != "bmi2").expect_err("lacking");
        assert!(reason.contains("avx2, bmi2"));
        assert!(!reason.contains("fma"));
    }

    #[test]
    fn the_machine_running_the_tests_is_capable() {
        assert_eq!(check(), Ok(()));
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn unknown_features_are_never_reported_present() {
        assert!(!detected("avx9000"));
    }
}
