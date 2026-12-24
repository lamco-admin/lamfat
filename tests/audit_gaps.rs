//! Defects the 2026-12 audit found, each as a test that fails until the defect is
//! fixed. Real-image defects are in `real_images.rs`.

use std::io::{Cursor, Read as _, Seek as _, SeekFrom, Write as _};

use lamfat::{FatType, FileSystem, FormatVolumeOptions, FsOptions, StdIoWrapper};

const SECTORS: u32 = 80_000;

fn le16(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn le32(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

struct Layout {
    first_fat: usize,
    data: usize,
    cluster: usize,
    root: usize,
    fats: usize,
    sectors_per_fat: usize,
}

impl Layout {
    fn of(image: &[u8]) -> Self {
        let (spc, rsvd, fats, spf) = (
            image[13] as usize,
            le16(image, 14),
            image[16] as usize,
            le32(image, 36),
        );
        Self {
            first_fat: rsvd * 512,
            data: (rsvd + fats * spf) * 512,
            cluster: spc * 512,
            root: le32(image, 44),
            fats,
            sectors_per_fat: spf,
        }
    }
    fn at(&self, c: usize) -> usize {
        self.data + (c - 2) * self.cluster
    }
    fn set_fat(&self, image: &mut [u8], c: usize, v: u32) {
        for i in 0..self.fats {
            let o = self.first_fat + i * self.sectors_per_fat * 512 + c * 4;
            image[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    fn entry(&self, image: &[u8], name: &[u8; 11]) -> usize {
        let start = self.at(self.root);
        (start..start + self.cluster)
            .step_by(32)
            .find(|&o| &image[o..o + 11] == name)
            .expect("entry")
    }
}

/// A FAT32 image with `A.BIN` holding 40 KiB (ten 4 KiB clusters' worth of 512-byte clusters, 80 of them).
fn image_with_file() -> Vec<u8> {
    let mut formatted = StdIoWrapper::from(Cursor::new(vec![0u8; SECTORS as usize * 512]));
    let options = FormatVolumeOptions::new()
        .fat_type(FatType::Fat32)
        .bytes_per_cluster(512)
        .total_sectors(SECTORS);
    lamfat::format_volume(&mut formatted, options).expect("format");
    let mut disk = formatted.into_inner();
    {
        let fs = FileSystem::new(&mut disk, FsOptions::new().update_accessed_date(false)).unwrap();
        let data: Vec<u8> = (0..40 * 1024u32).map(|i| (i % 251) as u8).collect();
        fs.root_dir()
            .create_file("A.BIN")
            .unwrap()
            .write_all(&data)
            .unwrap();
    }
    disk.into_inner()
}

fn read_a(image: Vec<u8>) -> std::io::Result<Vec<u8>> {
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    let mut out = Vec::new();
    fs.root_dir()
        .open_file("A.BIN")
        .unwrap()
        .read_to_end(&mut out)?;
    Ok(out)
}

fn chain_of_a(image: &[u8], l: &Layout) -> (usize, Vec<usize>) {
    let at = l.entry(image, b"A       BIN");
    let mut c = le16(image, at + 26) | (le16(image, at + 20) << 16);
    let mut chain = vec![];
    while (2..0x0FFF_FFF7).contains(&c) {
        chain.push(c);
        c = le32(image, l.first_fat + c * 4) & 0x0FFF_FFFF;
    }
    (at, chain)
}

/// Linux answers EIO when a file's chain ends before its size. lamfat returned
/// the bytes it had, with no error, so a caller can't tell a truncated kernel
/// from a whole one.
#[test]
fn a_chain_that_ends_before_the_size_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 28..at + 32].copy_from_slice(&(80u32 * 1024).to_le_bytes());
    let got = read_a(image);
    assert!(
        got.is_err(),
        "read {} bytes of an 80 KiB file with no error",
        got.unwrap().len()
    );
}

/// A cluster the FAT marks bad (0x0FFFFFF7) inside a file's chain. Linux: EIO.
/// lamfat ended the file there with no error.
#[test]
fn a_bad_cluster_in_the_chain_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let (_, chain) = chain_of_a(&image, &l);
    l.set_fat(&mut image, chain[10], 0x0FFF_FFF7);
    let got = read_a(image);
    assert!(
        got.is_err(),
        "read {} bytes of a 40 KiB file with no error",
        got.unwrap().len()
    );
}

/// A link to a free cluster (0) inside a chain. Linux: EIO. lamfat ended the file.
#[test]
fn a_link_to_a_free_cluster_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let (_, chain) = chain_of_a(&image, &l);
    l.set_fat(&mut image, chain[10], 0);
    let got = read_a(image);
    assert!(
        got.is_err(),
        "read {} bytes of a 40 KiB file with no error",
        got.unwrap().len()
    );
}

/// A size above zero with first cluster 0. lamfat read 0 bytes of a 1,000-byte file.
#[test]
fn a_size_with_no_first_cluster_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 20..at + 22].fill(0);
    image[at + 26..at + 28].fill(0);
    image[at + 28..at + 32].copy_from_slice(&1000u32.to_le_bytes());
    let got = read_a(image);
    assert!(
        got.is_err(),
        "read {} bytes of a 1000-byte file with no error",
        got.unwrap().len()
    );
}

/// Seeking inside the size but past a chain that stopped is the same break, and
/// returning a position short of the one asked for hid it.
#[test]
fn a_seek_past_the_end_of_a_short_chain_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 28..at + 32].copy_from_slice(&(80u32 * 1024).to_le_bytes());
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    for pos in [SeekFrom::Start(60 * 1024), SeekFrom::End(0)] {
        let mut file = fs.root_dir().open_file("A.BIN").unwrap();
        assert!(file.seek(pos).is_err(), "{pos:?}");
    }
    let mut file = fs.root_dir().open_file("A.BIN").unwrap();
    assert_eq!(file.seek(SeekFrom::Start(40 * 1024)).unwrap(), 40 * 1024);
}

/// A size with no first cluster can't be seeked into either.
#[test]
fn a_seek_into_a_size_with_no_first_cluster_is_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 20..at + 22].fill(0);
    image[at + 26..at + 28].fill(0);
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    let mut file = fs.root_dir().open_file("A.BIN").unwrap();
    assert!(file.seek(SeekFrom::Start(100)).is_err());
}

/// A write that follows a broken chain must not link a new cluster over the break.
#[test]
fn a_write_after_a_broken_link_is_an_error_and_leaves_the_fat_alone() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let (_, chain) = chain_of_a(&image, &l);
    l.set_fat(&mut image, chain[10], 0x0FFF_FFF7);
    let mut disk = Cursor::new(image);
    {
        let fs = FileSystem::new(&mut disk, FsOptions::new()).unwrap();
        let mut file = fs.root_dir().open_file("A.BIN").unwrap();
        file.seek(SeekFrom::Start(11 * 512)).unwrap();
        assert!(file.write_all(&[1u8; 512]).is_err());
    }
    let image = disk.into_inner();
    assert_eq!(le32(&image, l.first_fat + chain[10] * 4), 0x0FFF_FFF7);
}

/// Reading the whole of an intact file still ends with a zero-byte read, not an error.
#[test]
fn an_intact_file_reads_to_its_end_and_then_returns_zero() {
    let image = image_with_file();
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    let mut file = fs.root_dir().open_file("A.BIN").unwrap();
    let mut all = Vec::new();
    file.read_to_end(&mut all).unwrap();
    assert_eq!(all.len(), 40 * 1024);
    assert_eq!(file.read(&mut [0u8; 16]).unwrap(), 0);
    assert_eq!(file.read(&mut [0u8; 16]).unwrap(), 0);
}

fn names_in_root(image: Vec<u8>, strict: bool) -> Result<Vec<String>, String> {
    let fs = FileSystem::new(
        StdIoWrapper::from(Cursor::new(image)),
        FsOptions::new().strict(strict),
    )
    .map_err(|e| format!("{e:?}"))?;
    let names = fs
        .root_dir()
        .iter()
        .map(|e| e.unwrap().file_name())
        .collect();
    Ok(names)
}

/// A short name is OEM bytes. 0x82 is `é` in code page 437, the default Linux and
/// Windows (US) use; mtools writes such names, and so do some cameras. lamfat
/// showed U+FFFD, so two different names could look the same.
#[test]
fn a_short_name_with_oem_bytes_is_decoded_as_code_page_437() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at..at + 11].copy_from_slice(b"CAF\x82    TXT");
    let names = names_in_root(image.clone(), false).unwrap();
    assert!(names.iter().any(|n| n == "CAF\u{e9}.TXT"), "{names:?}");
    image[at..at + 11].copy_from_slice(b"\x8e\x99\x9a     BIN");
    let names = names_in_root(image, false).unwrap();
    assert!(
        names.iter().any(|n| n == "\u{c4}\u{d6}\u{dc}.BIN"),
        "{names:?}"
    );
}

/// The NT case flags lower what the name decodes to, not its bytes: mtools writes
/// 0x90 (E acute) with the base-name flag for `caf\u{e9}.txt`, and Linux shows the
/// lower case letter.
#[test]
fn nt_case_flags_lower_the_decoded_characters() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at..at + 11].copy_from_slice(b"CAF\x90    TXT");
    for (flags, want) in [
        (0x00u8, "CAF\u{c9}.TXT"),
        (0x08, "caf\u{e9}.TXT"),
        (0x10, "CAF\u{c9}.txt"),
        (0x18, "caf\u{e9}.txt"),
    ] {
        image[at + 12] = flags;
        let names = names_in_root(image.clone(), false).unwrap();
        assert!(names.iter().any(|n| n == want), "{flags:#x}: {names:?}");
    }
}

/// A volume label of eleven NUL bytes (Atari's mkfs writes it) comes back as
/// eleven NUL characters, so a caller sees a label that isn't empty.
#[test]
fn a_label_of_nul_bytes_is_empty() {
    let mut image = image_with_file();
    image[71..82].fill(0);
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    assert!(
        fs.volume_label().chars().all(|c| c != '\0'),
        "{:?}",
        fs.volume_label()
    );
}

/// Only a label with nothing in it is empty: Spaces and NULs alone, and nothing
/// else changes (a real label keeps its text, and its trailing padding goes).
#[test]
fn a_label_of_spaces_is_empty_and_a_real_label_is_kept() {
    for (bytes, want) in [
        (*b"           ", ""),
        (*b"\0          ", ""),
        (*b"LAMLABEL   ", "LAMLABEL"),
        (*b"MY DISK\0\0\0\0", "MY DISK\0\0\0\0"),
    ] {
        let mut image = image_with_file();
        image[71..82].copy_from_slice(&bytes);
        let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
        assert_eq!(fs.volume_label(), want, "{bytes:?}");
        assert_eq!(fs.volume_label_as_bytes().is_empty(), want.is_empty());
    }
}

fn lfn_checksum(short: &[u8; 11]) -> u8 {
    short.iter().fold(0u8, |s, &b| {
        ((s & 1) << 7).wrapping_add(s >> 1).wrapping_add(b)
    })
}

/// The name in a long-name entry ends at the first 0x0000; what follows is
/// padding (0xFFFF by the specification) and may hold anything. Linux stops at
/// the terminator. lamfat took the units after it.
#[test]
fn a_long_name_ends_at_its_terminator() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    let short = *b"JUNK~1  TXT";
    let mut lfn = [0u8; 32];
    lfn[0] = 0x41;
    lfn[11] = 0x0F;
    lfn[13] = lfn_checksum(&short);
    let mut units: Vec<u16> = "junk.txt".encode_utf16().collect();
    units.push(0);
    units.resize(13, 0x1234);
    let slots = [1usize, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
    for (u, o) in units.iter().zip(slots) {
        lfn[o..o + 2].copy_from_slice(&u.to_le_bytes());
    }
    let mut entry = [0u8; 32];
    entry.copy_from_slice(&image[at..at + 32]);
    entry[..11].copy_from_slice(&short);
    // Put the long-name entry where A.BIN's entry was, and the new short entry after it.
    image[at..at + 32].copy_from_slice(&lfn);
    image[at + 32..at + 64].copy_from_slice(&entry);
    let names = names_in_root(image, false).unwrap();
    assert!(names.iter().any(|n| n == "junk.txt"), "{names:?}");
}

/// A FAT32 volume whose FSInfo sector number is 0 or 0xFFFF (no FSInfo). Linux
/// mounts it and ignores the free count. lamfat's lenient mode refuses it, so
/// LamBoot (which asks for lenient parsing) can't read it.
#[test]
fn a_fat32_volume_without_an_fsinfo_sector_mounts_when_not_strict() {
    for sector in [0u16, 0xFFFF] {
        let mut image = image_with_file();
        image[48..50].copy_from_slice(&sector.to_le_bytes());
        let names = names_in_root(image, false);
        assert!(names.is_ok(), "FSInfo sector {sector:#x}: {names:?}");
    }
}

/// An FSInfo sector whose signatures are wrong, same situation.
#[test]
fn a_fat32_volume_with_a_damaged_fsinfo_mounts_when_not_strict() {
    let mut image = image_with_file();
    let fsinfo = le16(&image, 48) * 512;
    image[fsinfo..fsinfo + 4].fill(0);
    let names = names_in_root(image, false);
    assert!(names.is_ok(), "{names:?}");
}

/// Strict mode still refuses the same volumes.
#[test]
fn a_fat32_volume_without_a_usable_fsinfo_sector_is_refused_when_strict() {
    for sector in [0u16, 0xFFFF] {
        let mut image = image_with_file();
        image[48..50].copy_from_slice(&sector.to_le_bytes());
        assert!(
            names_in_root(image, true).is_err(),
            "FSInfo sector {sector:#x}"
        );
    }
    let mut image = image_with_file();
    let fsinfo = le16(&image, 48) * 512;
    image[fsinfo..fsinfo + 4].fill(0);
    assert!(names_in_root(image, true).is_err());
}

/// Writing to a volume with no FSInfo sector must not write one: The BPB says
/// sector 0 or 0xFFFF, and sector 0 is the boot sector.
#[test]
fn writing_to_a_volume_without_fsinfo_leaves_the_boot_sector_alone() {
    for sector in [0u16, 0xFFFF] {
        let mut image = image_with_file();
        image[48..50].copy_from_slice(&sector.to_le_bytes());
        let boot_before = image[..512].to_vec();
        let mut disk = Cursor::new(image);
        {
            let fs = FileSystem::new(&mut disk, FsOptions::new().strict(false)).unwrap();
            let mut file = fs.root_dir().create_file("NEW.BIN").unwrap();
            file.write_all(&[7u8; 3000]).unwrap();
            drop(file);
            assert!(fs.stats().is_ok());
            fs.unmount().unwrap();
        }
        let image = disk.into_inner();
        assert_eq!(&image[..512], &boot_before[..], "FSInfo sector {sector:#x}");
        let fs = FileSystem::new(
            StdIoWrapper::from(Cursor::new(image)),
            FsOptions::new().strict(false),
        )
        .unwrap();
        let mut out = Vec::new();
        fs.root_dir()
            .open_file("NEW.BIN")
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, vec![7u8; 3000]);
    }
}

fn extents_of_a(image: Vec<u8>) -> Vec<Result<lamfat::Extent, lamfat::Error<std::io::Error>>> {
    let fs = FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
    let mut file = fs.root_dir().open_file("A.BIN").unwrap();
    file.extents().collect()
}

/// `File::extents` ended its list at the chain's end with no error, so a caller
/// that maps a kernel's clusters got a short map and no sign of it.
#[test]
fn extents_of_a_chain_that_ends_before_the_size_end_in_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 28..at + 32].copy_from_slice(&(80u32 * 1024).to_le_bytes());
    let got = extents_of_a(image);
    assert_eq!(got.len(), 81, "80 extents then the error");
    assert!(got[..80].iter().all(Result::is_ok));
    assert!(matches!(got[80], Err(lamfat::Error::CorruptedFileSystem)));
}

#[test]
fn extents_of_a_chain_broken_by_a_free_cluster_end_in_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let (_, chain) = chain_of_a(&image, &l);
    l.set_fat(&mut image, chain[10], 0);
    let got = extents_of_a(image);
    assert_eq!(got.len(), 12, "eleven extents then the error");
    assert!(got[..11].iter().all(Result::is_ok));
    assert!(matches!(got[11], Err(lamfat::Error::CorruptedFileSystem)));
}

#[test]
fn extents_of_a_chain_broken_by_a_bad_cluster_end_in_an_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let (_, chain) = chain_of_a(&image, &l);
    l.set_fat(&mut image, chain[10], 0x0FFF_FFF7);
    let got = extents_of_a(image);
    assert_eq!(got.len(), 12, "eleven extents then the error");
    assert!(got[..11].iter().all(Result::is_ok));
    assert!(matches!(got[11], Err(lamfat::Error::CorruptedFileSystem)));
}

#[test]
fn extents_of_an_intact_file_cover_its_size_with_no_error() {
    let got = extents_of_a(image_with_file());
    assert_eq!(got.len(), 80);
    let total: u32 = got.iter().map(|e| e.as_ref().unwrap().size).sum();
    assert_eq!(total, 40 * 1024);
}

#[test]
fn extents_of_a_file_that_ends_exactly_at_the_chain_end_have_no_error() {
    let mut image = image_with_file();
    let l = Layout::of(&image);
    let at = l.entry(&image, b"A       BIN");
    image[at + 28..at + 32].copy_from_slice(&(79u32 * 512 + 1).to_le_bytes());
    let got = extents_of_a(image);
    assert_eq!(got.len(), 80);
    assert!(got.iter().all(Result::is_ok));
    assert_eq!(got[79].as_ref().unwrap().size, 1);
}

#[test]
fn extents_of_a_zero_size_file_are_empty() {
    let mut formatted = StdIoWrapper::from(Cursor::new(vec![0u8; SECTORS as usize * 512]));
    let options = FormatVolumeOptions::new()
        .fat_type(FatType::Fat32)
        .total_sectors(SECTORS);
    lamfat::format_volume(&mut formatted, options).unwrap();
    let fs = FileSystem::new(formatted, FsOptions::new()).unwrap();
    let mut file = fs.root_dir().create_file("A.BIN").unwrap();
    assert_eq!(file.extents().count(), 0);
}
