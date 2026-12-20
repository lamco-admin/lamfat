// Copyright 2026 Lamco Development LLC
//
// Licensed under the MIT license <LICENSE-MIT or
// https://opensource.org/licenses/MIT>.

//! Mounts arbitrary bytes as FAT the way LamBoot does (read-only, no access-date
//! stamping) and walks the whole volume.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut image = data.to_vec();
    let volume = lamfat_fuzz::mount(&mut image, false);
    if let Some(volume) = &volume {
        lamfat_fuzz::walk_read_only(volume);
    }
});
