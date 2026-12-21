//! Moving a directory under itself. The old code returned `Ok`: The directory
//! entry left its parent for a place only reachable through the moved
//! directory, so nothing named it any more and `fsck.vfat` reclaimed the whole
//! subtree.

use std::io::Write;

use lamfat::{Error, FatType};

use crate::fixture::{assert_fsck_clean, format, mount, run, Outcome, Root};

fn volume() -> Vec<u8> {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_dir("a").unwrap();
        root.create_dir("a/b").unwrap();
        root.create_dir("a/b/c").unwrap();
        root.create_file("a/b/c/data.bin")
            .unwrap()
            .write_all(&[9; 3000])
            .unwrap();
        root.create_dir("sibling").unwrap();
    }
    disk.into_inner()
}

fn assert_refused(operation: impl FnOnce(Root<'_, '_>) -> Outcome) {
    let image = volume();
    let (outcome, after) = run(&image, operation);
    assert!(
        matches!(outcome, Err(Error::InvalidInput)),
        "got {outcome:?}"
    );
    assert_eq!(after, image, "the refused move changed the volume");
    assert_fsck_clean(&after);
}

#[test]
fn a_directory_cannot_move_into_itself() {
    assert_refused(|root| root.rename("a", &root, "a/inside"));
}

#[test]
fn a_directory_cannot_move_into_a_descendant() {
    assert_refused(|root| root.rename("a", &root, "a/b/c/inside"));
}

#[test]
fn a_subdirectory_cannot_move_into_its_own_subtree() {
    assert_refused(|root| root.rename("a/b", &root, "a/b/c/inside"));
}

#[test]
fn a_directory_can_still_move_to_a_sibling_and_to_an_ancestor() {
    let image = volume();
    let (outcome, after) = run(&image, |root| {
        root.rename("a/b/c", &root, "sibling/c")?;
        root.rename("sibling/c", &root, "back-at-the-top")
    });
    outcome.expect("moves that don't enter the moved directory");
    assert_fsck_clean(&after);
}
