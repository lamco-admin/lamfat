//! A FAT directory holds at most 65,536 entries (2 MiB). The 0.4.3 code grew a
//! directory past that, and the first fix for the resulting hang, a 2 MiB cap on
//! every directory read, left a directory unlistable once it held more.

use std::io::Cursor;

use lamfat::Error;

use crate::fixture::{assert_fsck_clean, image_with_directory_of, mount, run};

const LIMIT: usize = 65_536;

fn count_entries(image: Vec<u8>, path: &str) -> Result<usize, String> {
    let mut disk = Cursor::new(image);
    let volume = mount(&mut disk);
    let dir = volume.root_dir().open_dir(path).expect("open dir");
    let mut count = 0;
    for entry in dir.iter() {
        entry.map_err(|error| format!("{error:?} after {count} entries"))?;
        count += 1;
    }
    Ok(count)
}

// A directory with room for two entries gets a name that needs three (two long
// name entries and the short one). The old code wrote the first two into the
// free slots and the short entry 32 bytes past the limit, then couldn't list it.
#[test]
fn a_name_that_does_not_fit_is_refused_before_anything_is_written() {
    let image = image_with_directory_of(LIMIT - 2);
    let (outcome, after) = run(&image, |root| {
        root.create_file("d/a name that needs a long entry.txt")
            .map(drop)
    });
    assert!(
        matches!(outcome, Err(Error::NotEnoughSpace)),
        "got {outcome:?}"
    );
    assert_eq!(after, image, "the refused create changed the volume");
    assert_eq!(count_entries(image, "d"), Ok(LIMIT - 2));
}

#[test]
fn a_full_directory_refuses_a_short_name_and_stays_listable() {
    let image = image_with_directory_of(LIMIT);
    let (outcome, after) = run(&image, |root| root.create_file("d/SHORT.TXT").map(drop));
    assert!(
        matches!(outcome, Err(Error::NotEnoughSpace)),
        "got {outcome:?}"
    );
    assert_eq!(after, image);
    assert_eq!(count_entries(image, "d"), Ok(LIMIT));
}

// Every name takes a long-name entry and a short one.
#[test]
fn the_last_two_slots_can_still_be_used() {
    let image = image_with_directory_of(LIMIT - 2);
    let (outcome, after) = run(&image, |root| root.create_file("d/LAST.TXT").map(drop));
    outcome.expect("fits in the last two slots");
    assert_fsck_clean(&after);
    // The listing merges a long name into its short entry.
    assert_eq!(count_entries(after, "d"), Ok(LIMIT - 1));
}

// Other tools write directories past the limit. They can still be read.
#[test]
fn a_directory_that_is_already_over_the_limit_is_listed_whole() {
    let image = image_with_directory_of(LIMIT + 100);
    assert_eq!(count_entries(image, "d"), Ok(LIMIT + 100));
}

#[test]
fn nothing_can_be_added_to_a_directory_that_is_over_the_limit() {
    let image = image_with_directory_of(LIMIT + 100);
    let (outcome, _) = run(&image, |root| root.create_file("d/NEW.TXT").map(drop));
    assert!(
        matches!(outcome, Err(Error::NotEnoughSpace)),
        "got {outcome:?}"
    );
}
