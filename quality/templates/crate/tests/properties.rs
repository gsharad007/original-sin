//! Property tests: each contract of the crate checked on generated inputs.

use proptest::prelude::*;
use template_crate::add;

proptest! {
    #[test]
    fn add_agrees_with_wide_arithmetic(left: u32, right: u32) {
        let wide = u64::from(left) + u64::from(right);
        prop_assert_eq!(add(left, right), u32::try_from(wide).ok());
    }
}
