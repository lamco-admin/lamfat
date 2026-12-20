// Copyright 2026 Lamco Development LLC
//
// Licensed under the MIT license <LICENSE-MIT or
// https://opensource.org/licenses/MIT>.

//! Create, write, truncate, rename and remove on an arbitrary image. LamBoot
//! never does these, but the crate is published and its other users do.
//!
//! Input layout: a fixed 32-byte header of 16 operations (two bytes each), then
//! the image. The header has a fixed size so that mutating it never shifts the
//! image and breaks its structure.

#![no_main]

use std::io::{Seek, SeekFrom, Write};

use libfuzzer_sys::fuzz_target;

const OPERATIONS_HEADER: usize = 32;

// Names a user program really gets: multi-byte first characters (a byte slice
// at index 1 aborts on those), empty, dots, separators and long ones.
const NAMES: [&str; 12] = [
    "a.txt",
    "é.txt",
    "日本語.txt",
    "",
    ".",
    "..",
    "dir/inner",
    "UPPER.TXT",
    "a long file name with spaces.and.dots",
    "x",
    "\u{1F600}.bin",
    "NOEXT",
];

fuzz_target!(|data: &[u8]| {
    if data.len() < OPERATIONS_HEADER {
        return;
    }
    let (operations, image) = data.split_at(OPERATIONS_HEADER);
    let mut image = image.to_vec();
    let Some(volume) = lamfat_fuzz::mount(&mut image, true) else {
        return;
    };
    {
    let root = volume.root_dir();

    for pair in operations.chunks(2) {
        let name = NAMES[usize::from(pair[0] >> 4) % NAMES.len()];
        let other = NAMES[usize::from(pair[0] & 0x0F) % NAMES.len()];
        let amount = usize::from(pair.get(1).copied().unwrap_or(0)) * 37;
        match pair[0] % 6 {
            0 => {
                if let Ok(mut file) = root.create_file(name) {
                    let _ = file.write_all(&vec![0xA5; amount]);
                }
            }
            1 => {
                if let Ok(mut file) = root.open_file(name) {
                    let _ = file.seek(SeekFrom::Start(amount as u64));
                    let _ = file.truncate();
                }
            }
            2 => {
                let _ = root.create_dir(name);
            }
            3 => {
                let _ = root.remove(name);
            }
            4 => {
                let _ = root.rename(name, &root, other);
            }
            _ => {
                if let Ok(mut file) = root.create_file(name) {
                    let _ = file.seek(SeekFrom::Start(amount as u64));
                    let _ = file.write_all(b"tail");
                }
            }
        }
    }
    }
    let _ = volume.unmount();
});
