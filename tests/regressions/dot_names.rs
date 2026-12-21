//! `.` and `..` are the entries every directory carries for itself and its
//! parent. They aren't names a caller can create, remove or rename to. The old
//! code created an entry called `~1` for `create_file("..")`, and
//! `remove("sub/.")` passed the emptiness check and freed `sub`'s cluster while
//! the parent still pointed at it.

use std::io::Write;

use lamfat::{Error, FatType};

use crate::fixture::{assert_fsck_clean, format, mount, run};

fn volume_with_sub() -> Vec<u8> {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_dir("sub").unwrap();
        root.create_file("sub/inner.txt")
            .unwrap()
            .write_all(b"x")
            .unwrap();
        root.create_file("plain.txt").unwrap();
    }
    disk.into_inner()
}

fn assert_refused(operation: impl FnOnce(crate::fixture::Root<'_, '_>) -> crate::fixture::Outcome) {
    let image = volume_with_sub();
    let (outcome, after) = run(&image, operation);
    assert!(
        matches!(outcome, Err(Error::InvalidInput)),
        "got {outcome:?}"
    );
    assert_eq!(after, image, "the refused operation changed the volume");
    assert_fsck_clean(&after);
}

#[test]
fn creating_a_file_named_dot_dot_in_the_root_is_refused() {
    assert_refused(|root| root.create_file("..").map(drop));
}

#[test]
fn creating_a_directory_named_dot_in_the_root_is_refused() {
    assert_refused(|root| root.create_dir(".").map(drop));
}

#[test]
fn removing_dot_is_refused() {
    assert_refused(|root| root.remove("sub/."));
}

#[test]
fn removing_dot_dot_is_refused() {
    assert_refused(|root| root.remove("sub/.."));
}

#[test]
fn renaming_dot_is_refused() {
    assert_refused(|root| root.rename("sub/.", &root, "elsewhere"));
}

#[test]
fn renaming_a_file_to_dot_dot_is_refused() {
    assert_refused(|root| root.rename("plain.txt", &root, ".."));
}

#[test]
fn the_dot_entries_can_still_be_opened_to_walk_a_path() {
    let image = volume_with_sub();
    let (outcome, _) = run(&image, |root| {
        root.open_dir("sub/./../sub")?;
        root.open_file("sub/./inner.txt").map(drop)
    });
    outcome.expect("paths through . and .. keep working");
}
