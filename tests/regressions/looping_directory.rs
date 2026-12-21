//! A directory whose cluster chain loops has no end, and no size to stop at. The
//! scan has to end on its own: Bounding it by the volume's size isn't enough,
//! because the boot sector says how big the volume is and a hostile one says
//! billions of sectors. A fuzzed image took half a minute to reject a lookup.

use std::time::{Duration, Instant};

use lamfat::{Error, FatType};

use crate::fixture::{format, run, Fat32Layout};

const TOTAL_SECTORS_32: usize = 32;
const DELETED: u8 = 0xE5;

fn root_that_loops_on_a_volume_of_268_million_sectors() -> Vec<u8> {
    let mut image = format(FatType::Fat32, 512, 40);
    let layout = Fat32Layout::of(&image);
    let start = layout.cluster_start(layout.root_cluster);
    for entry in image[start..start + layout.cluster_bytes].chunks_mut(32) {
        entry.fill(0);
        entry[0] = DELETED;
    }
    layout.set_fat_entry(&mut image, layout.root_cluster, layout.root_cluster);
    image[TOTAL_SECTORS_32..TOTAL_SECTORS_32 + 4].copy_from_slice(&0x0FFF_0000u32.to_le_bytes());
    image
}

#[test]
fn a_lookup_in_a_looping_directory_fails_quickly_on_a_volume_that_claims_to_be_huge() {
    let image = root_that_loops_on_a_volume_of_268_million_sectors();
    let started = Instant::now();
    let (outcome, _) = run(&image, |root| root.open_file("missing.txt").map(drop));
    assert!(
        matches!(outcome, Err(Error::CorruptedFileSystem)),
        "got {outcome:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn creating_in_a_looping_directory_fails_quickly_too() {
    let image = root_that_loops_on_a_volume_of_268_million_sectors();
    let started = Instant::now();
    let (outcome, _) = run(&image, |root| root.create_file("new.txt").map(drop));
    assert!(outcome.is_err());
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}
