//! Appending to a file whose chain has a link the FAT marks free. The allocator
//! looks for a free cluster, finds the file's own last one, and linked it to
//! itself: Every byte of the file then read as the appended data.

use std::io::Read;

use lamfat::{Error, FatType, Seek, SeekFrom, Write};

use crate::fixture::{format, mount, run, Fat32Layout};

const ORIGINAL: [u8; 100] = [0xC3; 100];

fn volume_with_a_free_marked_cluster() -> (Vec<u8>, u32) {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        volume
            .root_dir()
            .create_file("log.txt")
            .unwrap()
            .write_all(&ORIGINAL)
            .unwrap();
    }
    let mut image = disk.into_inner();
    let layout = Fat32Layout::of(&image);
    let cluster = layout.first_cluster_of(&image, layout.root_cluster, b"LOG     TXT");
    layout.set_fat_entry(&mut image, cluster, 0);
    layout.forget_free_count(&mut image);
    layout.forget_next_free_hint(&mut image);
    (image, cluster)
}

#[test]
fn appending_after_a_free_marked_cluster_is_refused_and_leaves_the_data() {
    let (image, cluster) = volume_with_a_free_marked_cluster();
    let layout = Fat32Layout::of(&image);
    let (outcome, after) = run(&image, |root| {
        let mut file = root.open_file("log.txt")?;
        file.seek(SeekFrom::End(0))?;
        file.write_all(&[0x11; 2000])?;
        Ok(())
    });
    assert!(
        matches!(outcome, Err(Error::CorruptedFileSystem)),
        "got {outcome:?}"
    );
    let start = layout.cluster_start(cluster);
    assert_eq!(
        after[start..start + ORIGINAL.len()],
        ORIGINAL,
        "the original bytes were overwritten"
    );
    assert_eq!(
        layout.fat_entry(&after, cluster),
        0,
        "the cluster was linked to itself"
    );
}

#[test]
fn a_healthy_file_still_grows() {
    let mut disk = std::io::Cursor::new(format(FatType::Fat32, 512, 40));
    {
        let volume = mount(&mut disk);
        let mut file = volume.root_dir().create_file("log.txt").unwrap();
        file.write_all(&ORIGINAL).unwrap();
        file.write_all(&[0x11; 2000]).unwrap();
    }
    let volume = mount(&mut disk);
    let mut back = Vec::new();
    volume
        .root_dir()
        .open_file("log.txt")
        .unwrap()
        .read_to_end(&mut back)
        .unwrap();
    assert_eq!(back.len(), 2100);
    assert_eq!(back[..100], ORIGINAL);
}
