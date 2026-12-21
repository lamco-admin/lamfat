//! Renaming a file to the same name in another case. The destination lookup
//! ignores case, so it found the source itself and `rename` returned `Ok`
//! without changing anything.

use std::io::Write;

use lamfat::FatType;

use crate::fixture::{assert_fsck_clean, format, mount, run};

fn volume() -> Vec<u8> {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_file("entry.conf")
            .unwrap()
            .write_all(&[3; 1500])
            .unwrap();
        root.create_dir("loader").unwrap();
        root.create_file("loader/keep.txt").unwrap();
    }
    disk.into_inner()
}

fn names(image: &[u8]) -> Vec<String> {
    let mut disk = std::io::Cursor::new(image.to_vec());
    let volume = mount(&mut disk);
    let names = volume
        .root_dir()
        .iter()
        .map(|e| e.unwrap().file_name())
        .collect();
    names
}

#[test]
fn a_case_only_rename_changes_the_stored_name() {
    let image = volume();
    let (outcome, after) = run(&image, |root| {
        root.rename("entry.conf", &root, "ENTRY.CONF")
    });
    outcome.unwrap();
    let names = names(&after);
    assert!(names.contains(&"ENTRY.CONF".to_string()), "{names:?}");
    assert!(!names.contains(&"entry.conf".to_string()), "{names:?}");
    assert_eq!(names.len(), 2, "{names:?}");
    assert_fsck_clean(&after);

    let (outcome, after) = run(&after, |root| {
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut root.open_file("entry.conf")?, &mut content).unwrap();
        assert_eq!(content, vec![3u8; 1500]);
        Ok(())
    });
    outcome.unwrap();
    assert_fsck_clean(&after);
}

#[test]
fn a_case_only_rename_of_a_directory_keeps_its_contents() {
    let (outcome, after) = run(&volume(), |root| {
        root.rename("loader", &root, "LOADER")?;
        root.open_file("LOADER/keep.txt").map(drop)
    });
    outcome.unwrap();
    assert!(names(&after).contains(&"LOADER".to_string()));
    assert_fsck_clean(&after);
}

#[test]
fn renaming_to_the_identical_name_changes_nothing() {
    let image = volume();
    let (outcome, after) = run(&image, |root| {
        root.rename("entry.conf", &root, "entry.conf")
    });
    outcome.unwrap();
    assert_eq!(after, image);
}
