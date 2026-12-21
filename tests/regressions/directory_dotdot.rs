//! A moved directory's `..` entry has to name its new parent. `rename` copied the
//! entry and left `..` alone, so `fsck.vfat` reported "Invalid '..' entry" for
//! every directory moved to another parent, and a walk up from it ended in the
//! old parent.

use std::io::Write;

use lamfat::FatType;

use crate::fixture::{assert_fsck_clean, format, mount, run};

fn volume() -> Vec<u8> {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_dir("old").unwrap();
        root.create_dir("old/child").unwrap();
        root.create_file("old/child/data.bin")
            .unwrap()
            .write_all(&[1; 900])
            .unwrap();
        root.create_dir("new").unwrap();
        root.create_file("new/marker.txt").unwrap();
    }
    disk.into_inner()
}

fn names_above(root: &crate::fixture::Root<'_, '_>, path: &str) -> Vec<String> {
    let parent = root.open_dir(&format!("{path}/..")).unwrap();
    parent
        .iter()
        .map(|entry| entry.unwrap().file_name())
        .collect()
}

#[test]
fn moving_a_directory_to_another_parent_updates_its_dot_dot() {
    let (outcome, after) = run(&volume(), |root| {
        root.rename("old/child", &root, "new/child")?;
        assert!(names_above(&root, "new/child").contains(&"marker.txt".to_string()));
        Ok(())
    });
    outcome.unwrap();
    assert_fsck_clean(&after);
}

#[test]
fn moving_a_directory_to_the_root_points_its_dot_dot_at_the_root() {
    let (outcome, after) = run(&volume(), |root| {
        root.rename("old/child", &root, "child")?;
        assert!(names_above(&root, "child").contains(&"old".to_string()));
        Ok(())
    });
    outcome.unwrap();
    assert_fsck_clean(&after);
}

#[test]
fn moving_a_directory_out_of_the_root_points_its_dot_dot_at_the_new_parent() {
    let (outcome, after) = run(&volume(), |root| {
        root.rename("old", &root, "new/old")?;
        assert!(names_above(&root, "new/old").contains(&"marker.txt".to_string()));
        Ok(())
    });
    outcome.unwrap();
    assert_fsck_clean(&after);
}

#[test]
fn renaming_a_directory_in_place_leaves_its_dot_dot_alone() {
    let (outcome, after) = run(&volume(), |root| {
        root.rename("old/child", &root, "old/renamed")
    });
    outcome.unwrap();
    assert_fsck_clean(&after);
}
