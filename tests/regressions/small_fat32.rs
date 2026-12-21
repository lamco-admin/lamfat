//! A FAT32 volume with fewer than 65,525 clusters. The Microsoft specification
//! picks the type from the cluster count, but mkfs.vfat accepts `-F 32` with big
//! clusters on a small partition (it warns), and Linux, mtools and fsck.vfat all
//! go by the BPB layout, so such volumes exist. lamfat refused them, and with
//! them LamBoot's fallback for an XBOOTLDR partition it can't mount through the
//! firmware.

use std::io::{Cursor, Read, Write};

use lamfat::{Error, FatType, FileSystem, FsOptions, StdIoWrapper};

use crate::fixture::{assert_fsck_clean, format, mount};

const SECTORS_PER_CLUSTER: usize = 13;
const SECTORS_PER_FAT_16: usize = 22;

// A 40 MiB volume with 512-byte clusters has 80,000 clusters. Eight sectors per
// cluster makes it 10,000: Same sectors, same FAT, a FAT32 layout under the limit.
fn small_fat32() -> Vec<u8> {
    let mut image = format(FatType::Fat32, 512, 40);
    image[SECTORS_PER_CLUSTER] = 8;
    image
}

#[test]
fn a_fat32_layout_with_few_clusters_mounts_as_fat32() {
    let mut disk = Cursor::new(small_fat32());
    let volume = mount(&mut disk);
    assert_eq!(volume.fat_type(), FatType::Fat32);
    assert!(volume.stats().unwrap().total_clusters() < 65_525);
}

#[test]
fn a_small_fat32_volume_can_be_written_and_read_back() {
    let mut disk = Cursor::new(small_fat32());
    {
        let volume = mount(&mut disk);
        let dir = volume.root_dir().create_dir("loader").expect("create dir");
        let mut file = dir.create_file("entry.conf").expect("create file");
        file.write_all(&vec![0x5A; 40_000]).expect("write");
    }
    let image = disk.into_inner();
    assert_fsck_clean(&image);

    let mut disk = Cursor::new(image);
    let volume = mount(&mut disk);
    let mut back = Vec::new();
    volume
        .root_dir()
        .open_file("loader/entry.conf")
        .expect("open")
        .read_to_end(&mut back)
        .expect("read");
    assert_eq!(back, vec![0x5A; 40_000]);
}

// mkfs.vfat fills in the 16-bit sector count of a FAT32 volume under 32 MiB, which
// the specification says to leave 0. 40,960 sectors is 20 MiB, 40,000-odd clusters.
#[test]
fn a_fat32_volume_that_fills_in_the_16_bit_sector_count_mounts() {
    const TOTAL_SECTORS_16: usize = 19;
    const TOTAL_SECTORS_32: usize = 32;
    let mut image = small_fat32();
    image[SECTORS_PER_CLUSTER] = 1;
    image[TOTAL_SECTORS_16..TOTAL_SECTORS_16 + 2].copy_from_slice(&40_960u16.to_le_bytes());
    image[TOTAL_SECTORS_32..TOTAL_SECTORS_32 + 4].copy_from_slice(&40_960u32.to_le_bytes());
    let mut disk = Cursor::new(image);
    let volume = mount(&mut disk);
    assert_eq!(volume.fat_type(), FatType::Fat32);
    volume.root_dir().create_dir("loader").expect("write");
}

// The two counts must still agree.
#[test]
fn conflicting_sector_counts_are_still_refused() {
    const TOTAL_SECTORS_16: usize = 19;
    let mut image = small_fat32();
    image[TOTAL_SECTORS_16..TOTAL_SECTORS_16 + 2].copy_from_slice(&40_960u16.to_le_bytes());
    let mut disk = Cursor::new(image);
    let result = FileSystem::new(StdIoWrapper::from(&mut disk), FsOptions::new());
    assert!(matches!(result, Err(Error::CorruptedFileSystem)));
}

// The reverse still holds: a FAT12/16 layout can't hold this many clusters.
#[test]
fn a_fat16_layout_with_a_fat32_cluster_count_is_still_refused() {
    let mut image = small_fat32();
    image[SECTORS_PER_CLUSTER] = 1;
    // A nonzero 16-bit FAT size makes the layout FAT12/16; the count stays 80,000.
    image[SECTORS_PER_FAT_16..SECTORS_PER_FAT_16 + 2].copy_from_slice(&1u16.to_le_bytes());
    let mut disk = Cursor::new(image);
    let result = FileSystem::new(StdIoWrapper::from(&mut disk), FsOptions::new());
    assert!(matches!(result, Err(Error::CorruptedFileSystem)));
}
