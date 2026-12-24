//! Shared by the audit harness: A cached window over an image file, and the
//! walk that prints one comparable line per entry. `scripts/real-images/ref.py` prints
//! the same lines from a Linux read-only mount of the same image.
//!
//! Lines: `d PATH ATTR` and `f PATH SIZE SHA256 ATTR [flags]`, tab separated,
//! names escaped for backslash, tab, newline and carriage return, attributes
//! masked to read-only, hidden, system and archive. Flags: `read=N` when the
//! bytes read differ from the entry's size, `SEEKBAD` when a seek and read
//! disagrees with the sequential read.

#![allow(dead_code, reason = "each user takes part of this module")]

use std::{
    fmt::Write as _,
    fs::File as StdFile,
    io::{self, Read as _, Seek as _, SeekFrom as StdSeekFrom},
    path::Path,
};

use lamfat::{DefaultTimeProvider, Dir, FileSystem, FsOptions, LossyOemCpConverter, StdIoWrapper};
use sha2::{Digest, Sha256};

const BLOCK: u64 = 64 * 1024;

/// A read-only view of `len` bytes of a file starting at `base`, with one cached
/// block, so a walk doesn't pay a system call per four-byte FAT read.
pub struct Window {
    file: StdFile,
    base: u64,
    len: u64,
    pos: u64,
    cache_at: u64,
    cache: Vec<u8>,
}

impl Window {
    pub fn open(path: &Path, base: u64, len: Option<u64>) -> io::Result<Self> {
        let file = StdFile::open(path)?;
        let file_len = file.metadata()?.len();
        let len = len.unwrap_or_else(|| file_len.saturating_sub(base));
        Ok(Self {
            file,
            base,
            len,
            pos: 0,
            cache_at: u64::MAX,
            cache: Vec::new(),
        })
    }
}

impl io::Read for Window {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let block = self.pos / BLOCK * BLOCK;
        if block != self.cache_at {
            let want = BLOCK.min(self.len - block) as usize;
            self.cache.clear();
            self.cache.resize(want, 0);
            self.file.seek(StdSeekFrom::Start(self.base + block))?;
            let mut got = 0;
            while got < want {
                let n = self.file.read(&mut self.cache[got..])?;
                if n == 0 {
                    break;
                }
                got += n;
            }
            self.cache.truncate(got);
            self.cache_at = block;
        }
        let within = (self.pos - block) as usize;
        if within >= self.cache.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.cache.len() - within);
        buf[..n].copy_from_slice(&self.cache[within..within + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl io::Write for Window {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the audit window is read-only",
        ))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl io::Seek for Window {
    fn seek(&mut self, to: StdSeekFrom) -> io::Result<u64> {
        let target = match to {
            StdSeekFrom::Start(n) => i128::from(n),
            StdSeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            StdSeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        let target = u64::try_from(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "negative seek"))?;
        self.pos = target;
        Ok(target)
    }
}

pub type Disk = StdIoWrapper<Window>;
type Folder<'a> = Dir<'a, Disk, DefaultTimeProvider, LossyOemCpConverter>;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn escape(name: &str) -> String {
    name.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub struct Mounted {
    pub volume: String,
    pub lines: Vec<String>,
}

/// Mounts the image and walks every directory, hashing every file. `Err` is a
/// mount failure, rendered with `Debug`.
pub fn mount_and_walk(
    path: &Path,
    base: u64,
    len: Option<u64>,
    strict: bool,
) -> Result<Mounted, String> {
    let window = Window::open(path, base, len).map_err(|e| format!("open: {e}"))?;
    let options = FsOptions::new().update_accessed_date(false).strict(strict);
    let fs = FileSystem::new(StdIoWrapper::from(window), options)
        .map_err(|e| format!("mount: {e:?}"))?;
    let stats = fs.stats().map_err(|e| format!("stats: {e:?}"))?;
    let flags = fs.read_status_flags().map_or_else(
        |e| format!("flags:{e:?}"),
        |f| format!("dirty={} io_error={}", f.dirty(), f.io_error()),
    );
    let root_label = fs
        .read_volume_label_from_root_dir()
        .map_or_else(|e| format!("err:{e:?}"), |l| format!("{l:?}"));
    let volume = format!(
        "fat={:?} cluster_size={} total_clusters={} free_clusters={} id={:08x} label={:?} root_label={} {}",
        fs.fat_type(),
        stats.cluster_size(),
        stats.total_clusters(),
        stats.free_clusters(),
        fs.volume_id(),
        fs.volume_label(),
        root_label,
        flags
    );
    let mut lines = Vec::new();
    walk(fs.root_dir(), &mut lines);
    lines.sort();
    Ok(Mounted { volume, lines })
}

const MAX_DEPTH: usize = 4096;

fn walk(root: Folder<'_>, out: &mut Vec<String>) {
    let mut stack = vec![(String::new(), root, 0usize)];
    while let Some((prefix, dir, depth)) = stack.pop() {
        for entry in dir.iter() {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    out.push(format!("E\t{}\t{e:?}", escape(&prefix)));
                    break;
                }
            };
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let path = format!("{prefix}/{}", escape(&name));
            let attr = entry.attributes().bits() & 0x27;
            if entry.is_dir() {
                out.push(format!("d\t{path}\t{attr:02x}"));
                if depth + 1 >= MAX_DEPTH {
                    out.push(format!("E\t{path}\tdepth limit {MAX_DEPTH}"));
                } else {
                    stack.push((path, entry.to_dir(), depth + 1));
                }
                continue;
            }
            out.push(file_line(&path, attr, &entry));
        }
    }
}

fn file_line(
    path: &str,
    attr: u8,
    entry: &lamfat::DirEntry<'_, Disk, DefaultTimeProvider, LossyOemCpConverter>,
) -> String {
    let size = entry.len();
    let mut file = entry.to_file();
    let mut data = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&chunk[..n]);
                // Stops a chain longer than the entry says from filling memory.
                if data.len() as u64 > size {
                    break;
                }
            }
            Err(e) => return format!("E\t{path}\tread: {e:?}"),
        }
    }
    let mut flags = String::new();
    if data.len() as u64 != size {
        let _ = write!(flags, "\tread={}", data.len());
    }
    let sha = hex(&Sha256::digest(&data));
    if !data.is_empty() && data.len() as u64 == size {
        for i in 0..6u64 {
            let off = size * i / 6;
            let want = (size - off).min(70_000) as usize;
            let mut got = vec![0u8; want];
            let ok = file.seek(StdSeekFrom::Start(off)).is_ok() && read_exact(&mut file, &mut got);
            if !ok || got[..] != data[off as usize..off as usize + want] {
                flags.push_str("\tSEEKBAD");
                break;
            }
        }
    }
    format!("f\t{path}\t{size}\t{sha}\t{attr:02x}{flags}")
}

fn read_exact<R: io::Read>(file: &mut R, buf: &mut [u8]) -> bool {
    let mut got = 0;
    while got < buf.len() {
        match file.read(&mut buf[got..]) {
            Ok(0) | Err(_) => return false,
            Ok(n) => got += n,
        }
    }
    true
}
