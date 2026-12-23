//! A path resolves with one nested call per component, so a long path overflows
//! the stack and aborts the process (it isn't a catchable panic). Kept in its own
//! test binary so the abort doesn't hide the other tests. UEFI firmware commonly
//! gives a boot application about 128 KiB of stack.

use std::{io::Cursor, sync::mpsc, time::Duration};

use lamfat::{FatType, FileSystem, FormatVolumeOptions, FsOptions, StdIoWrapper};

const UEFI_STACK: usize = 128 * 1024;

fn volume_with_a_directory_that_contains_itself() -> Vec<u8> {
    let sectors = 80_000u32;
    let mut formatted = StdIoWrapper::from(Cursor::new(vec![0u8; sectors as usize * 512]));
    let options = FormatVolumeOptions::new()
        .fat_type(FatType::Fat32)
        .bytes_per_cluster(512)
        .total_sectors(sectors);
    lamfat::format_volume(&mut formatted, options).expect("format");
    let mut disk = formatted.into_inner();
    {
        let fs = FileSystem::new(&mut disk, FsOptions::new().update_accessed_date(false)).unwrap();
        fs.root_dir()
            .create_dir("D")
            .unwrap()
            .create_dir("E")
            .unwrap();
    }
    let mut image = disk.into_inner();
    // Point D/E's first cluster at D's own cluster, so `D/E/E/E...` never ends.
    let (bps, spc, rsvd, fats) = (
        512usize,
        image[13] as usize,
        u16::from_le_bytes([image[14], image[15]]) as usize,
        image[16] as usize,
    );
    let spf = u32::from_le_bytes(image[36..40].try_into().unwrap()) as usize;
    let data = (rsvd + fats * spf) * bps;
    let root = u32::from_le_bytes(image[44..48].try_into().unwrap()) as usize;
    let at = |c: usize| data + (c - 2) * spc * bps;
    let find = |image: &[u8], dir: usize, name: &[u8; 11]| {
        (at(dir)..at(dir) + spc * bps)
            .step_by(32)
            .find(|&o| &image[o..o + 11] == name)
            .unwrap()
    };
    let d_entry = find(&image, root, b"D          ");
    let d = u16::from_le_bytes([image[d_entry + 26], image[d_entry + 27]]) as usize;
    let e_entry = find(&image, d, b"E          ");
    image[e_entry + 26..e_entry + 28].copy_from_slice(&(d as u16).to_le_bytes());
    image[e_entry + 20..e_entry + 22].fill(0);
    image
}

#[test]
fn a_path_of_a_thousand_components_doesnt_overflow_a_uefi_sized_stack() {
    let image = volume_with_a_directory_that_contains_itself();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(UEFI_STACK)
        .spawn(move || {
            let fs =
                FileSystem::new(StdIoWrapper::from(Cursor::new(image)), FsOptions::new()).unwrap();
            let path = format!("D{}", "/E".repeat(1000));
            let _ = tx.send(fs.root_dir().open_dir(&path).is_ok());
        })
        .unwrap();
    // The depth is bounded by the path, so a clean answer either way is fine; the
    // failure is the process aborting before this line is reached.
    assert!(rx.recv_timeout(Duration::from_secs(20)).is_ok());
}
