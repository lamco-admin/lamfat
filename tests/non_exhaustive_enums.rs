//! `FatType` and `Extent` are `#[non_exhaustive]`, so adding a variant or a field isn't a
//! breaking change.
//!
//! This is an external crate, so for an exhaustive enum the wildcard arm below
//! would be unreachable, and `deny(unreachable_patterns)` would fail the build.
//! `Extent`'s half is the `compile_fail` doctest on the struct.

#![deny(unreachable_patterns)]

use lamfat::FatType;

#[test]
fn a_downstream_match_on_fat_type_needs_a_wildcard_arm() {
    let known = |t: FatType| match t {
        FatType::Fat12 | FatType::Fat16 | FatType::Fat32 => "known",
        _ => "future",
    };
    assert_eq!(
        [
            known(FatType::Fat12),
            known(FatType::Fat16),
            known(FatType::Fat32)
        ],
        ["known"; 3]
    );
}
