//! Images the fuzzer found that used to abort a read. Each must now fail with an
//! error or read, never panic.

use std::io::{Cursor, Read};

use lamfat::{Dir, FsOptions, StdIoWrapper};

type Image = StdIoWrapper<Cursor<Vec<u8>>>;

fn read_everything(dir: Dir<'_, Image, impl lamfat::TimeProvider, impl lamfat::OemCpConverter>, budget: &mut u32) {
    for entry in dir.iter() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        if entry.is_dir() {
            if name != "." && name != ".." {
                read_everything(entry.to_dir(), budget);
            }
        } else {
            let mut sink = Vec::new();
            let _ = entry.to_file().read_to_end(&mut sink);
        }
    }
}

// A directory entry named cluster 0 or 1, below the first data cluster (2). The
// offset calculation subtracted 2 from it and underflowed.
#[test]
fn directory_entry_pointing_below_the_first_data_cluster() {
    let image = include_bytes!("../fuzz/regression/fuzz_read_walk/cluster-below-two.bin").to_vec();
    let options = FsOptions::new().update_accessed_date(false);
    if let Ok(volume) = lamfat::FileSystem::new(Image::from(Cursor::new(image)), options) {
        read_everything(volume.root_dir(), &mut 512);
    }
}

// A boot sector whose FAT count times its sectors-per-FAT doesn't fit in 32 bits.
// The geometry check multiplied them unchecked before validating anything.
#[test]
fn boot_sector_geometry_that_overflows_32_bits_is_refused() {
    const FATS: usize = 16;
    const SECTORS_PER_FAT_32: usize = 36;

    let mut image = std::fs::read("resources/fat32.img").unwrap();
    image.truncate(1 << 20);
    image[FATS] = 255;
    image[SECTORS_PER_FAT_32..SECTORS_PER_FAT_32 + 4].copy_from_slice(&0x1000_0000u32.to_le_bytes());

    let options = FsOptions::new().update_accessed_date(false);
    assert!(lamfat::FileSystem::new(Image::from(Cursor::new(image)), options).is_err());
}

// The FSInfo sector's free-cluster count is a hint from the disk. Allocating
// subtracted 1 from it unchecked, so a count of 0 on a volume that still has free
// clusters underflowed the first time a file grew.
#[test]
fn allocating_with_a_zero_free_cluster_hint_does_not_underflow() {
    use std::io::Write;

    const FS_INFO_SECTOR: usize = 48;
    const BYTES_PER_SECTOR: usize = 11;
    const FREE_CLUSTER_COUNT: usize = 488;

    let mut image = std::fs::read("resources/fat32.img").unwrap();
    let bytes_per_sector = usize::from(u16::from_le_bytes([image[BYTES_PER_SECTOR], image[BYTES_PER_SECTOR + 1]]));
    let fs_info = usize::from(u16::from_le_bytes([image[FS_INFO_SECTOR], image[FS_INFO_SECTOR + 1]])) * bytes_per_sector;
    image[fs_info + FREE_CLUSTER_COUNT..fs_info + FREE_CLUSTER_COUNT + 4].copy_from_slice(&0u32.to_le_bytes());

    let volume = lamfat::FileSystem::new(Image::from(Cursor::new(image)), FsOptions::new()).unwrap();
    let mut file = volume.root_dir().create_file("grown.bin").unwrap();
    file.write_all(&[0xA5; 10_000]).unwrap();
}
