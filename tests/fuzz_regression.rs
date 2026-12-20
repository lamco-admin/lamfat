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
