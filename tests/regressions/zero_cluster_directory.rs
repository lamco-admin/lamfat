//! A directory entry whose first cluster is 0 is the root only when it is `..`.
//! `to_dir` treated any such entry as the root, so a single bad field made
//! `remove("evil/precious.conf")` delete a file from the root directory.

use std::io::Write;

use lamfat::{Error, FatType};

use crate::fixture::{format, mount, run, Fat32Layout};

fn volume_with_zeroed_directory() -> Vec<u8> {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_file("precious.conf")
            .unwrap()
            .write_all(b"keep me")
            .unwrap();
        root.create_dir("evil").unwrap();
    }
    let mut image = disk.into_inner();
    Fat32Layout::of(&image).set_first_cluster_of_root_entry(&mut image, b"EVIL       ", 0);
    image
}

#[test]
fn removing_inside_a_directory_with_cluster_zero_does_not_touch_the_root() {
    let image = volume_with_zeroed_directory();
    let (outcome, after) = run(&image, |root| root.remove("evil/precious.conf"));
    assert!(
        matches!(outcome, Err(Error::CorruptedFileSystem)),
        "got {outcome:?}"
    );
    assert_eq!(after, image);
}

#[test]
fn a_directory_with_cluster_zero_cannot_be_listed_or_written_to() {
    let image = volume_with_zeroed_directory();
    let (outcome, _) = run(&image, |root| {
        let evil = root.open_dir("evil")?;
        evil.iter().try_for_each(|entry| entry.map(drop))
    });
    assert!(
        matches!(outcome, Err(Error::CorruptedFileSystem)),
        "got {outcome:?}"
    );

    let (outcome, after) = run(&image, |root| root.create_file("evil/new.txt").map(drop));
    assert!(
        matches!(outcome, Err(Error::CorruptedFileSystem)),
        "got {outcome:?}"
    );
    assert_eq!(after, image);
}

// `..` is the one entry that names the root by cluster 0.
#[test]
fn dot_dot_of_a_top_level_directory_still_opens_the_root() {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    let volume = mount(&mut disk);
    let root = volume.root_dir();
    root.create_file("top.txt").unwrap();
    root.create_dir("sub").unwrap();
    let names: Vec<String> = root
        .open_dir("sub/..")
        .unwrap()
        .iter()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(names.contains(&"top.txt".to_string()), "{names:?}");
}
