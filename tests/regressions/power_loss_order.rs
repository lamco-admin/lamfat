//! The order of writes in `remove`, `rename` and directory extension, checked by
//! cutting the power after each write call. `fsck.vfat` accepts some of the
//! states between writes and not others; these tests state what must hold in
//! every one of them instead.

use std::io::{Cursor, Write};

use lamfat::FatType;

use crate::fixture::{assert_fsck_clean, format, images_after_each_write, mount, Fat32Layout};

fn listing(image: &[u8], path: &str) -> Vec<String> {
    let mut disk = Cursor::new(image.to_vec());
    let volume = mount(&mut disk);
    let dir = volume.root_dir().open_dir(path).expect("open");
    let names = dir
        .iter()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name())
        .collect();
    names
}

fn root_listing(image: &[u8]) -> Vec<String> {
    let mut disk = Cursor::new(image.to_vec());
    let volume = mount(&mut disk);
    let names = volume
        .root_dir()
        .iter()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name())
        .collect();
    names
}

// The entry came out after the chain was freed, so a cut between them left an
// entry whose clusters any other write could take.
#[test]
fn remove_deletes_the_entry_before_it_frees_the_clusters() {
    let mut disk = Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        volume
            .root_dir()
            .create_file("doomed.bin")
            .unwrap()
            .write_all(&[1; 3000])
            .unwrap();
    }
    let image = disk.into_inner();
    let layout = Fat32Layout::of(&image);
    let images = images_after_each_write(&image, |root| root.remove("doomed.bin"));
    assert!(images.len() > 2);
    for (cut, image) in images.iter().enumerate() {
        if let Some(cluster) =
            layout.try_first_cluster_of(image, layout.root_cluster, b"DOOMED  BIN")
        {
            assert_ne!(
                layout.fat_entry(image, cluster),
                0,
                "after write {cut} the entry names a free cluster"
            );
        }
    }
}

// The old entry came out before the new one went in, so a cut between them lost
// the file's name.
#[test]
fn rename_never_leaves_the_file_without_a_name() {
    let mut disk = Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        volume
            .root_dir()
            .create_file("old-name.bin")
            .unwrap()
            .write_all(&[1; 3000])
            .unwrap();
    }
    let images = images_after_each_write(&disk.into_inner(), |root| {
        root.rename("old-name.bin", &root, "new-name.bin")
    });
    for (cut, image) in images.iter().enumerate() {
        let names = root_listing(image);
        assert!(
            names
                .iter()
                .any(|name| name == "old-name.bin" || name == "new-name.bin"),
            "after write {cut} the root holds {names:?}"
        );
    }
}

// A directory grew by linking the new cluster into the chain before zeroing it,
// so a cut between the two made whatever the cluster held last read as entries.
#[test]
fn extending_a_directory_zeroes_the_cluster_before_linking_it() {
    let mut disk = Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let root = volume.root_dir();
        let target = root.create_dir("d").unwrap();
        // `.` and `..` plus seven files fill the directory's 512-byte cluster.
        for index in 0..7 {
            target.create_file(&format!("f{index}.dat")).unwrap();
        }
        let mut leftovers = root.create_file("leftovers.bin").unwrap();
        let mut entry = [0u8; 32];
        entry[..11].copy_from_slice(b"GARBAGE ENT");
        entry[11] = 0x20;
        let cluster: Vec<u8> = entry.iter().copied().cycle().take(512 * 4).collect();
        leftovers.write_all(&cluster).unwrap();
        drop(leftovers);
        root.remove("leftovers.bin").unwrap();
    }
    let mut image = disk.into_inner();
    // With no hint the allocator starts at the beginning and takes the first
    // free cluster, which is one the removed file used.
    Fat32Layout::of(&image).forget_next_free_hint(&mut image);
    Fat32Layout::of(&image).forget_free_count(&mut image);

    let images = images_after_each_write(&image, |root| root.create_file("d/eighth.txt").map(drop));
    for (cut, image) in images.iter().enumerate() {
        let names = listing(image, "d");
        assert!(
            !names.iter().any(|name| name == "GARBAGE.ENT"),
            "after write {cut} the directory lists {names:?}"
        );
    }
    assert_fsck_clean(images.last().unwrap());
}
