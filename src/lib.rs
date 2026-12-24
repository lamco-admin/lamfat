//! A `no_std` FAT12/16/32 filesystem library implemented in Rust.
//!
//! It reads and writes. The reader is the part checked against Linux's vfat driver
//! on real volumes, and a volume it can't read exactly is refused with
//! [`Error::CorruptedFileSystem`], never read short: A file whose cluster chain
//! can't hold its size is an error from `read`, `seek` and `write`. Short names
//! decode as code page 437 (supply an [`OemCpConverter`] for another), and with
//! `FsOptions::strict(false)` a missing FSInfo sector is a warning. A directory
//! entry can name one of its own ancestors, so a recursive walker must bound its
//! depth. The README lists what is read, refused and not checked.
//!
//! # Usage
//!
//! This crate is [on crates.io](https://crates.io/crates/lamfat) and can be
//! used by adding `lamfat` to the dependencies in your project's `Cargo.toml`.
//!
//! ```toml
//! [dependencies]
//! lamfat = "0.5"
//! ```
//!
//! # Examples
//!
//! ```no_run
//! use std::io::prelude::*;
//!
//! # #[cfg(not(all(feature = "std", feature = "alloc")))]
//! # fn main() {}
//! # #[cfg(all(feature = "std", feature = "alloc"))]
//! fn main() -> std::io::Result<()> {
//!     # std::fs::copy("resources/fat16.img", "tmp/fat.img")?;
//!     // Initialize a filesystem object
//!     let img_file = std::fs::OpenOptions::new().read(true).write(true)
//!         .open("tmp/fat.img")?;
//!     let fs = lamfat::FileSystem::new(img_file, lamfat::FsOptions::new())?;
//!     let root_dir = fs.root_dir();
//!
//!     // Write a file
//!     root_dir.create_dir("foo")?;
//!     let mut file = root_dir.create_file("foo/hello.txt")?;
//!     file.truncate()?;
//!     file.write_all(b"Hello World!")?;
//!
//!     // Read a directory
//!     let dir = root_dir.open_dir("foo")?;
//!     for r in dir.iter() {
//!         let entry = r?;
//!         println!("{}", entry.file_name());
//!     }
//!     # std::fs::remove_file("tmp/fat.img")?;
//!     # Ok(())
//! }
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]
// Disable warnings to not clutter code with cfg too much
#![cfg_attr(
    not(all(feature = "alloc", feature = "lfn")),
    allow(dead_code, unused_imports)
)]

extern crate log;

#[cfg(all(not(feature = "std"), feature = "alloc"))]
extern crate alloc;

#[macro_use]
mod log_macros;

mod boot_sector;
mod dir;
mod dir_entry;
mod error;
mod file;
mod fs;
mod io;
mod table;
mod time;

pub use crate::{dir::*, dir_entry::*, error::*, file::*, fs::*, io::*, time::*};
