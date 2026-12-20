// Copyright 2026 Lamco Development LLC
//
// Licensed under the MIT license <LICENSE-MIT or
// https://opensource.org/licenses/MIT>.

//! Shared pieces of the lamfat fuzz targets.

use std::io::{Cursor, Read};

use lamfat::{Dir, FileSystem, FsOptions, StdIoWrapper};

/// A fixed-size image. A Cursor over a slice never grows, so a hostile boot
/// sector that places data far past the end fails with an error instead of
/// making the harness allocate gigabytes.
pub type Image<'a> = StdIoWrapper<Cursor<&'a mut [u8]>>;

pub type Volume<'a> = FileSystem<Image<'a>>;

pub fn mount(image: &mut [u8], update_accessed_date: bool) -> Option<Volume<'_>> {
    let options = FsOptions::new().update_accessed_date(update_accessed_date);
    FileSystem::new(Image::from(Cursor::new(image)), options).ok()
}

// A hostile image can describe an unbounded tree and directory loops; the
// budget keeps one input fast while still walking until it runs out.
const MAX_ENTRIES: usize = 512;
const MAX_READ_BYTES: u64 = 64 * 1024;

/// What LamBoot does with a FAT volume: list, open, read. Read-only, so nothing
/// the image describes can reach a write path.
pub fn walk_read_only(volume: &Volume<'_>) {
    let _ = volume.fat_type();
    let _ = volume.volume_label();
    let _ = volume.stats();
    let mut budget = MAX_ENTRIES;
    walk_directory(volume.root_dir(), &mut budget);
}

fn walk_directory(directory: Dir<'_, Image<'_>, impl lamfat::TimeProvider, impl lamfat::OemCpConverter>, budget: &mut usize) {
    for entry in directory.iter() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let Ok(entry) = entry else {
            continue;
        };
        let _ = (entry.file_name(), entry.short_file_name(), entry.attributes());
        if entry.is_dir() {
            if matches!(entry.file_name().as_str(), "." | "..") {
                continue;
            }
            walk_directory(entry.to_dir(), budget);
        } else {
            let mut file = entry.to_file();
            let mut buf = Vec::new();
            let _ = (&mut file as &mut dyn std::io::Read)
                .take(MAX_READ_BYTES)
                .read_to_end(&mut buf);
        }
    }
}
