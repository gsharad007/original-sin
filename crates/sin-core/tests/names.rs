//! Dates read from any name at all.

use proptest::prelude::*;
use sin_core::Named;

proptest! {
    #[test]
    fn any_name_at_all_is_read_and_a_date_in_it_found(
        (before, after) in ("\\PC{0,9}[^0-9]", "[^0-9]\\PC{0,9}"),
        (year, month, day) in (1900..2100_u32, 1..=12_u32, 1..=28_u32),
    ) {
        let found = Named::by(&format!("{before}{year}{month:02}{day:02}{after}"));
        prop_assert!(found.is_some(), "{found:?}");
    }
}
