//! Prints the tree of a FAT image in the audit's line format: `audit_fat IMAGE
//! [OFFSET [LENGTH [strict]]]`. The first line starts `V` and describes the
//! volume; the rest are sorted entries (see `tests/audit/mod.rs`).

#[path = "../tests/audit/mod.rs"]
mod audit;

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().expect("image path"));
    let base = args.next().map_or(0, |s| s.parse().expect("offset"));
    let len = args.next().map(|s| s.parse().expect("length"));
    let strict = args.next().is_some_and(|s| s == "strict");
    match audit::mount_and_walk(&path, base, len, strict) {
        Ok(m) => {
            println!("V\t{}", m.volume);
            for l in m.lines {
                println!("{l}");
            }
        }
        Err(e) => {
            println!("REFUSED\t{e}");
            std::process::exit(3);
        }
    }
}
