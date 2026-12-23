//! Hostile images: every one must end as a typed error, a bounded read or a clean
//! refusal. No panic, no hang, no unbounded read. Each probe runs on a thread with
//! a 20 second limit; run the file under `memcap -m 4` to catch big allocations.

use std::{
    io::{Cursor, Read as _},
    sync::mpsc,
    time::Duration,
};

use lamfat::{FatType, FileSystem, FormatVolumeOptions, FsOptions, StdIoWrapper};

type Disk = StdIoWrapper<Cursor<Vec<u8>>>;

const READ_CAP: u64 = 256 << 20;

#[derive(Debug)]
enum Outcome {
    Refused(#[expect(dead_code, reason = "shown by the Debug output of a failed assert")] String),
    Read {
        entries: u32,
        errors: u32,
        bytes: u64,
    },
    Unbounded,
    Panicked(#[expect(dead_code, reason = "shown by the Debug output of a failed assert")] String),
    TimedOut,
}

impl Outcome {
    fn sound(&self) -> bool {
        matches!(self, Outcome::Refused(_) | Outcome::Read { .. })
    }
}

fn walk(image: Vec<u8>, strict: bool) -> Outcome {
    let options = FsOptions::new().update_accessed_date(false).strict(strict);
    let fs = match FileSystem::new(Disk::from(Cursor::new(image)), options) {
        Ok(fs) => fs,
        Err(e) => return Outcome::Refused(format!("{e:?}")),
    };
    let (mut entries, mut errors, mut bytes) = (0u32, 0u32, 0u64);
    let mut stack = vec![(fs.root_dir(), 0u32)];
    let mut sink = vec![0u8; 64 * 1024];
    while let Some((dir, depth)) = stack.pop() {
        for entry in dir.iter() {
            let Ok(entry) = entry else {
                errors += 1;
                break;
            };
            entries += 1;
            if entries > 50_000 {
                return Outcome::Read {
                    entries,
                    errors,
                    bytes,
                };
            }
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            if entry.is_dir() {
                if depth < 64 {
                    stack.push((entry.to_dir(), depth + 1));
                }
                continue;
            }
            let mut file = entry.to_file();
            loop {
                match file.read(&mut sink) {
                    Ok(0) => break,
                    Ok(n) => bytes += n as u64,
                    Err(_) => {
                        errors += 1;
                        break;
                    }
                }
                if bytes > READ_CAP {
                    return Outcome::Unbounded;
                }
            }
        }
    }
    Outcome::Read {
        entries,
        errors,
        bytes,
    }
}

fn probe(image: Vec<u8>) -> Outcome {
    probe_with(image, false)
}

fn probe_with(image: Vec<u8>, strict: bool) -> Outcome {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let r = std::panic::catch_unwind(|| walk(image, strict));
            let _ = tx.send(match r {
                Ok(o) => o,
                Err(p) => Outcome::Panicked(
                    p.downcast_ref::<String>()
                        .cloned()
                        .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_string()))
                        .unwrap_or_default(),
                ),
            });
        })
        .expect("thread");
    rx.recv_timeout(Duration::from_secs(20))
        .unwrap_or(Outcome::TimedOut)
}

fn format_fat32(sectors: u32) -> Vec<u8> {
    let mut disk = Disk::from(Cursor::new(vec![0u8; sectors as usize * 512]));
    let options = FormatVolumeOptions::new()
        .fat_type(FatType::Fat32)
        .bytes_per_cluster(512)
        .total_sectors(sectors);
    lamfat::format_volume(&mut disk, options).expect("format");
    disk.into_inner().into_inner()
}

/// A FAT32 image holding `A.BIN` (100 KiB), `D/` with `B.TXT`, and `D/E/F.TXT`.
fn base() -> Vec<u8> {
    use std::io::Write as _;
    let mut disk = Cursor::new(format_fat32(80_000));
    {
        let fs = FileSystem::new(&mut disk, FsOptions::new().update_accessed_date(false)).unwrap();
        let root = fs.root_dir();
        root.create_file("A.BIN")
            .unwrap()
            .write_all(&vec![7u8; 100 * 1024])
            .unwrap();
        let d = root.create_dir("D").unwrap();
        d.create_file("B.TXT").unwrap().write_all(b"bee").unwrap();
        d.create_dir("E")
            .unwrap()
            .create_file("F.TXT")
            .unwrap()
            .write_all(b"eff")
            .unwrap();
    }
    disk.into_inner()
}

struct Layout {
    bps: usize,
    spc: usize,
    fats: usize,
    spf: usize,
    first_fat: usize,
    data: usize,
    root: u32,
}

fn le16(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn le32(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

impl Layout {
    fn of(image: &[u8]) -> Self {
        let (bps, spc, rsvd, fats, spf) = (
            le16(image, 11),
            image[13] as usize,
            le16(image, 14),
            image[16] as usize,
            le32(image, 36),
        );
        Self {
            bps,
            spc,
            fats,
            spf,
            first_fat: rsvd * bps,
            data: (rsvd + fats * spf) * bps,
            root: le32(image, 44) as u32,
        }
    }
    fn cluster_at(&self, c: u32) -> usize {
        self.data + (c as usize - 2) * self.spc * self.bps
    }
    fn set_fat(&self, image: &mut [u8], c: u32, v: u32) {
        for i in 0..self.fats {
            let o = self.first_fat + i * self.spf * self.bps + c as usize * 4;
            image[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    fn cluster_bytes(&self) -> usize {
        self.spc * self.bps
    }
    /// Offset of the 32-byte entry whose short name is `name` (11 bytes), in the
    /// directory starting at cluster `dir` (first cluster only).
    fn entry(&self, image: &[u8], dir: u32, name: &[u8; 11]) -> usize {
        let start = self.cluster_at(dir);
        (start..start + self.cluster_bytes())
            .step_by(32)
            .find(|&o| &image[o..o + 11] == name)
            .expect("entry")
    }
}

fn put16(image: &mut [u8], o: usize, v: u16) {
    image[o..o + 2].copy_from_slice(&v.to_le_bytes());
}
fn put32(image: &mut [u8], o: usize, v: u32) {
    image[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn set_entry(image: &mut [u8], at: usize, first_cluster: u32, size: u32) {
    put16(image, at + 20, (first_cluster >> 16) as u16);
    put16(image, at + 26, first_cluster as u16);
    put32(image, at + 28, size);
}

#[test]
fn the_base_image_reads() {
    let Outcome::Read {
        entries,
        errors,
        bytes,
    } = probe(base())
    else {
        panic!("didn't read")
    };
    assert_eq!((errors, bytes), (0, 100 * 1024 + 6), "{entries} entries");
}

#[test]
fn truncated_images_are_refused_or_read_short() {
    let image = base();
    for len in [
        0,
        1,
        11,
        36,
        100,
        511,
        512,
        513,
        1024,
        4096,
        20_000,
        40_000,
        1 << 20,
        10 << 20,
    ] {
        let out = probe(image[..len.min(image.len())].to_vec());
        assert!(out.sound(), "length {len}: {out:?}");
    }
}

#[test]
fn zeroed_boot_sector_fields_are_refused() {
    let fields: [(&str, usize, usize); 6] = [
        ("bytes per sector", 11, 2),
        ("sectors per cluster", 13, 1),
        ("reserved sectors", 14, 2),
        ("fat count", 16, 1),
        ("sectors per FAT (32)", 36, 4),
        ("total sectors (32)", 32, 4),
    ];
    for (name, off, n) in fields {
        let mut image = base();
        image[off..off + n].fill(0);
        let out = probe(image);
        assert!(matches!(out, Outcome::Refused(_)), "{name} zero: {out:?}");
    }
}

#[test]
fn boot_sector_fields_at_their_extremes_are_refused_or_read() {
    let fields: [(&str, usize, usize); 7] = [
        ("bytes per sector", 11, 2),
        ("sectors per cluster", 13, 1),
        ("reserved sectors", 14, 2),
        ("fat count", 16, 1),
        ("sectors per FAT", 36, 4),
        ("total sectors", 32, 4),
        ("root cluster", 44, 4),
    ];
    for (name, off, n) in fields {
        for fill in [0xFFu8, 0x80, 0x01] {
            let mut image = base();
            image[off..off + n].fill(fill);
            let out = probe(image);
            assert!(out.sound(), "{name} filled with {fill:#x}: {out:?}");
        }
    }
}

#[test]
fn a_huge_cluster_on_a_tiny_image_with_the_largest_sector_count() {
    for (bps, spc) in [(4096u16, 128u8), (1024, 128), (512, 128), (4096, 255)] {
        let mut image = base();
        put16(&mut image, 11, bps);
        image[13] = spc;
        put32(&mut image, 32, u32::MAX);
        let out = probe(image);
        assert!(out.sound(), "{bps} x {spc}: {out:?}");
    }
}

#[test]
fn a_fat_size_that_points_past_the_image() {
    for spf in [0x00FF_FFFFu32, 0x0FFF_FFFF, u32::MAX, 0x1_0000, 79_000] {
        let mut image = base();
        put32(&mut image, 36, spf);
        let out = probe(image);
        assert!(out.sound(), "sectors per FAT {spf:#x}: {out:?}");
    }
}

#[test]
fn a_root_cluster_outside_the_volume() {
    for root in [0u32, 1, 79_990, 0x0FFF_FFF0, 0x0FFF_FFFF, u32::MAX] {
        let mut image = base();
        put32(&mut image, 44, root);
        let out = probe(image);
        assert!(out.sound(), "root cluster {root:#x}: {out:?}");
    }
}

#[test]
fn a_file_chain_that_loops_is_cut_off_by_the_declared_size() {
    let mut image = base();
    let l = Layout::of(&image);
    let at = l.entry(&image, l.root, b"A       BIN");
    let first = le16(&image, at + 26) as u32;
    // The chain of A.BIN, then a link from its last cluster back to its first.
    let mut chain = vec![first];
    loop {
        let next =
            le32(&image, l.first_fat + *chain.last().unwrap() as usize * 4) as u32 & 0x0FFF_FFFF;
        if next >= 0x0FFF_FFF8 {
            break;
        }
        chain.push(next);
    }
    l.set_fat(&mut image, *chain.last().unwrap(), first);
    set_entry(&mut image, at, first, 64 << 20);
    let out = probe(image);
    let Outcome::Read { bytes, .. } = out else {
        panic!("{out:?}")
    };
    assert!(bytes <= (64 << 20) + 6, "read {bytes}");
}

#[test]
fn a_four_gib_file_on_a_short_chain_ends_at_the_chain() {
    let mut image = base();
    let l = Layout::of(&image);
    let at = l.entry(&image, l.root, b"A       BIN");
    let first = le16(&image, at + 26) as u32;
    set_entry(&mut image, at, first, u32::MAX);
    let out = probe(image);
    let Outcome::Read { bytes, .. } = out else {
        panic!("{out:?}")
    };
    assert!(bytes <= 100 * 1024 + 6 + 512, "read {bytes}");
}

#[test]
fn a_directory_whose_chain_loops_is_an_error() {
    let mut image = base();
    let l = Layout::of(&image);
    let at = l.entry(&image, l.root, b"D          ");
    let d = le16(&image, at + 26) as u32;
    // Mark every free slot of D's cluster deleted, so a scan goes on to the
    // end of the chain instead of stopping at the first unused entry.
    let start = l.cluster_at(d);
    for o in (start..start + l.cluster_bytes()).step_by(32) {
        if image[o] == 0 {
            image[o] = 0xE5;
        }
    }
    l.set_fat(&mut image, d, d);
    let out = probe(image);
    let Outcome::Read { errors, .. } = out else {
        panic!("{out:?}")
    };
    assert!(errors >= 1, "{out:?}");
}

#[test]
fn a_directory_that_contains_itself_is_walked_to_the_depth_limit_only() {
    let mut image = base();
    let l = Layout::of(&image);
    let at = l.entry(&image, l.root, b"D          ");
    let d = le16(&image, at + 26) as u32;
    // `D/E` now names `D` itself, so `D/E/E/E...` never ends.
    let e = l.entry(&image, d, b"E          ");
    set_entry(&mut image, e, d, 0);
    let out = probe(image);
    assert!(out.sound(), "{out:?}");
}

fn lfn_run(name: &str, sum: u8, count: usize, last_flag: u8) -> Vec<[u8; 32]> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut entries = Vec::new();
    for seq in (1..=count).rev() {
        let mut e = [0u8; 32];
        e[0] = if seq == count {
            last_flag | seq as u8
        } else {
            seq as u8
        };
        e[11] = 0x0F;
        e[13] = sum;
        let slots = [1usize, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
        for (i, &o) in slots.iter().enumerate() {
            let u = units.get((seq - 1) * 13 + i).copied().unwrap_or(
                if (seq - 1) * 13 + i == units.len() {
                    0
                } else {
                    0xFFFF
                },
            );
            e[o..o + 2].copy_from_slice(&u.to_le_bytes());
        }
        entries.push(e);
    }
    entries
}

fn with_entries(entries: &[[u8; 32]], short: [u8; 11]) -> Vec<u8> {
    let mut image = base();
    let l = Layout::of(&image);
    let start = l.cluster_at(l.root);
    let end = start + l.cluster_bytes();
    let free = (start..end).step_by(32).find(|&o| image[o] == 0).unwrap();
    let mut at = free;
    for e in entries {
        image[at..at + 32].copy_from_slice(e);
        at += 32;
    }
    image[at..at + 11].copy_from_slice(&short);
    image[at + 11] = 0x20;
    set_entry(&mut image, at, 0, 0);
    image
}

#[test]
fn twenty_long_name_entries_with_a_wrong_checksum() {
    let name = "n".repeat(255);
    let image = with_entries(&lfn_run(&name, 0x42, 20, 0x40), *b"TWENTY~1TXT");
    let out = probe(image);
    assert!(out.sound(), "{out:?}");
}

#[test]
fn more_long_name_entries_than_the_limit_of_twenty() {
    for count in [21usize, 40, 63] {
        let name = "m".repeat(count * 13);
        let short = *b"MANY~1  TXT";
        let image = with_entries(&lfn_run(&name, 0x42, count, 0x40), short);
        let out = probe(image);
        assert!(out.sound(), "{count} entries: {out:?}");
    }
}

#[test]
fn long_name_entries_with_wrong_order_and_flags() {
    for flag in [0u8, 0x40, 0x80, 0xC0] {
        let mut run = lfn_run(&"q".repeat(60), 0x42, 5, flag);
        run.reverse();
        let out = probe(with_entries(&run, *b"ORDER~1 TXT"));
        assert!(out.sound(), "flag {flag:#x}: {out:?}");
    }
}

#[test]
fn a_deep_real_tree_is_walked_without_recursion_trouble() {
    let mut disk = Cursor::new(format_fat32(80_000));
    {
        let fs = FileSystem::new(&mut disk, FsOptions::new().update_accessed_date(false)).unwrap();
        let mut dir = fs.root_dir();
        for _ in 0..60 {
            dir = dir.create_dir("D").unwrap();
        }
    }
    let out = probe(disk.into_inner());
    let Outcome::Read {
        entries, errors, ..
    } = out
    else {
        panic!("{out:?}")
    };
    assert_eq!(errors, 0);
    assert!(entries >= 60);
}

#[test]
fn every_byte_of_the_boot_sector_flipped_one_at_a_time() {
    let image = base();
    for i in 0..512 {
        let mut bad = image.clone();
        bad[i] ^= 0xFF;
        let out = probe(bad);
        assert!(out.sound(), "byte {i}: {out:?}");
    }
}

#[test]
fn a_missing_boot_signature_is_refused_only_in_strict_mode() {
    let mut image = base();
    image[510..512].fill(0);
    assert!(matches!(
        probe_with(image.clone(), true),
        Outcome::Refused(_)
    ));
    assert!(matches!(probe_with(image, false), Outcome::Read { .. }));
}

/// Measurement helper: `AUDIT_PATH_DEPTH=n AUDIT_STACK=bytes cargo test ... path_depth_probe`.
/// A stack overflow aborts the whole test process, so the red test lives in `audit_gaps.rs`.
#[test]
fn path_depth_probe() {
    let (Some(depth), Some(stack)) = (
        std::env::var("AUDIT_PATH_DEPTH").ok(),
        std::env::var("AUDIT_STACK").ok(),
    ) else {
        return;
    };
    let (depth, stack): (usize, usize) = (depth.parse().unwrap(), stack.parse().unwrap());
    let mut image = base();
    let l = Layout::of(&image);
    let at = l.entry(&image, l.root, b"D          ");
    let d = le16(&image, at + 26) as u32;
    let e = l.entry(&image, d, b"E          ");
    set_entry(&mut image, e, d, 0);
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let fs = FileSystem::new(Disk::from(Cursor::new(image)), FsOptions::new()).unwrap();
            let path = format!("D{}", "/E".repeat(depth));
            let _ = tx.send(fs.root_dir().open_dir(&path).is_ok());
        })
        .unwrap();
    assert!(rx.recv_timeout(Duration::from_secs(20)).expect("timed out"));
}
