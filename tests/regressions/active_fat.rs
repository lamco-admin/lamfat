//! With mirroring off (`BPB_ExtFlags` bit 7), the low four bits name the one FAT
//! in use. Nothing checked that it exists: 0x8F on a two-FAT volume put every FAT
//! write at sector `reserved + 15 * sectors_per_fat`, inside the data area, where
//! it overwrote a file.

use std::io::{Cursor, Read};

use lamfat::{Error, FatType, FileSystem, FsOptions, StdIoWrapper};

use crate::fixture::{format, mount};

const EXTENDED_FLAGS: usize = 40;
const MIRRORING_OFF: u16 = 0x80;

fn with_extended_flags(flags: u16) -> Vec<u8> {
    let mut image = format(FatType::Fat32, 512, 40);
    image[EXTENDED_FLAGS..EXTENDED_FLAGS + 2].copy_from_slice(&flags.to_le_bytes());
    image
}

#[test]
fn an_active_fat_that_does_not_exist_is_refused() {
    let image = with_extended_flags(MIRRORING_OFF | 0x0F);
    let mut disk = Cursor::new(image);
    let result = FileSystem::new(StdIoWrapper::from(&mut disk), FsOptions::new());
    assert!(
        matches!(result, Err(Error::CorruptedFileSystem)),
        "mounted a volume whose active FAT is 15 of 2"
    );
}

#[test]
fn the_active_fat_after_the_last_one_is_refused() {
    let image = with_extended_flags(MIRRORING_OFF | 2);
    let mut disk = Cursor::new(image);
    let result = FileSystem::new(StdIoWrapper::from(&mut disk), FsOptions::new());
    assert!(matches!(result, Err(Error::CorruptedFileSystem)));
}

// Bits 0 to 3 mean nothing while mirroring is on, so a value there is not an error.
#[test]
fn the_active_fat_field_is_ignored_while_mirroring_is_on() {
    let image = with_extended_flags(0x0F);
    let mut disk = Cursor::new(image);
    mount(&mut disk).root_dir().create_dir("ok").expect("write");
}

#[test]
fn the_second_fat_works_when_it_is_the_active_one() {
    use std::io::Write;

    let image = with_extended_flags(MIRRORING_OFF | 1);
    let mut disk = Cursor::new(image);
    {
        let volume = mount(&mut disk);
        let mut file = volume.root_dir().create_file("kept.bin").expect("create");
        file.write_all(&[7u8; 5000]).expect("write");
    }
    let volume = mount(&mut disk);
    let mut back = Vec::new();
    volume
        .root_dir()
        .open_file("kept.bin")
        .expect("open")
        .read_to_end(&mut back)
        .expect("read");
    assert_eq!(back, vec![7u8; 5000]);
}
