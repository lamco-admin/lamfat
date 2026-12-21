//! A rename that can't finish must leave the file where it was. The old code
//! deleted the source entries first and wrote the destination second, so a
//! destination that didn't fit (a full root directory, or a full volume when the
//! target directory needed another cluster) lost the file: `fsck.vfat` found an
//! orphaned long name and reclaimed the clusters.

use std::io::Cursor;

use lamfat::{Error, FatType, FormatVolumeOptions, Write};

use crate::fixture::{assert_fsck_clean, mount, run};

fn small_fat12(root_entries: u16) -> Cursor<Vec<u8>> {
    let mut image = lamfat::StdIoWrapper::from(Cursor::new(vec![0u8; 1 << 20]));
    let options = FormatVolumeOptions::new()
        .fat_type(FatType::Fat12)
        .bytes_per_cluster(512)
        .max_root_dir_entries(root_entries)
        .total_sectors(2048);
    lamfat::format_volume(&mut image, options).expect("format");
    image.into_inner()
}

fn read_back(image: &[u8], path: &str) -> Vec<u8> {
    let mut disk = Cursor::new(image.to_vec());
    let volume = mount(&mut disk);
    let mut content = Vec::new();
    std::io::Read::read_to_end(
        &mut volume.root_dir().open_file(path).expect("open"),
        &mut content,
    )
    .expect("read");
    content
}

// Sixteen root entries, fourteen used by seven files (each is a long-name entry
// and a short one). The new name needs six entries and four are free once the
// old file's two entries are counted.
#[test]
fn a_root_directory_too_full_for_the_new_name_keeps_the_file() {
    let mut disk = small_fat12(16);
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        for index in 1..=7 {
            let mut file = root.create_file(&format!("a{index}.txt")).unwrap();
            file.write_all(&[index as u8; 700]).unwrap();
        }
    }
    let image = disk.into_inner();
    let long_name = "a-new-name-that-needs-six-directory-entries-to-be-stored-here.txt";
    let (outcome, after) = run(&image, |root| root.rename("a1.txt", &root, long_name));
    assert!(
        matches!(outcome, Err(Error::NotEnoughSpace)),
        "got {outcome:?}"
    );
    assert_eq!(read_back(&after, "a1.txt"), vec![1u8; 700]);
    assert_eq!(after, image);
    assert_fsck_clean(&after);
}

// A full volume and a full target directory: Adding the entry needs a cluster
// that doesn't exist.
#[test]
fn a_full_volume_that_cannot_extend_the_target_directory_keeps_the_file() {
    let mut disk = small_fat12(512);
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        root.create_dir("src").unwrap();
        root.create_file("src/precious.conf")
            .unwrap()
            .write_all(&[0x42; 100])
            .unwrap();
        let target = root.create_dir("dst").unwrap();
        // `.` and `..` plus seven files fill the one 512-byte cluster of 16 entries.
        for index in 0..7 {
            target.create_file(&format!("f{index}.dat")).unwrap();
        }
        let mut filler = root.create_file("filler.bin").unwrap();
        let chunk = [0u8; 4096];
        while filler.write_all(&chunk).is_ok() {}
    }
    let image = disk.into_inner();
    let (outcome, after) = run(&image, |root| {
        root.rename("src/precious.conf", &root, "dst/precious.conf")
    });
    assert!(
        matches!(outcome, Err(Error::NotEnoughSpace)),
        "got {outcome:?}"
    );
    assert_eq!(read_back(&after, "src/precious.conf"), vec![0x42u8; 100]);
    assert_fsck_clean(&after);
}

#[test]
fn a_rename_that_fits_still_works() {
    let mut disk = small_fat12(512);
    {
        let volume = mount(&mut disk);
        volume
            .root_dir()
            .create_file("old.txt")
            .unwrap()
            .write_all(&[5; 2000])
            .unwrap();
    }
    let (outcome, after) = run(&disk.into_inner(), |root| {
        root.rename("old.txt", &root, "a rather longer new name.txt")
    });
    outcome.unwrap();
    assert_eq!(
        read_back(&after, "a rather longer new name.txt"),
        vec![5u8; 2000]
    );
    assert_fsck_clean(&after);
}
