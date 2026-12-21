//! In-memory FAT32 images, and the byte-level edits the tests make to them.

use std::{
    io::Cursor,
    process::{Command, Stdio},
};

use lamfat::{
    DefaultTimeProvider, Dir, Error, FatType, FileSystem, FormatVolumeOptions, FsOptions,
    LossyOemCpConverter, StdIoWrapper,
};

pub type Disk = Cursor<Vec<u8>>;
pub type Volume<'a> = FileSystem<StdIoWrapper<&'a mut Disk>>;

pub const ENTRY: usize = 32;
pub const END_OF_CHAIN: u32 = 0x0FFF_FFF8;

pub fn format(fat_type: FatType, bytes_per_cluster: u32, megabytes: u32) -> Vec<u8> {
    let total_bytes = megabytes * 1024 * 1024;
    let mut image = StdIoWrapper::from(Cursor::new(vec![0u8; total_bytes as usize]));
    let options = FormatVolumeOptions::new()
        .fat_type(fat_type)
        .bytes_per_cluster(bytes_per_cluster)
        .total_sectors(total_bytes / 512);
    lamfat::format_volume(&mut image, options).expect("format");
    image.into_inner().into_inner()
}

pub type Root<'v, 'd> =
    Dir<'v, StdIoWrapper<&'d mut Disk>, DefaultTimeProvider, LossyOemCpConverter>;
pub type Outcome = Result<(), Error<std::io::Error>>;

/// Mounts a copy of `image`, runs `operation` on its root directory, and returns
/// what it returned along with the volume as it ended up.
pub fn run(image: &[u8], operation: impl FnOnce(Root<'_, '_>) -> Outcome) -> (Outcome, Vec<u8>) {
    let mut disk = Cursor::new(image.to_vec());
    let outcome = {
        let volume = mount(&mut disk);
        operation(volume.root_dir())
    };
    (outcome, disk.into_inner())
}

pub fn mount(disk: &mut Disk) -> Volume<'_> {
    let options = FsOptions::new().update_accessed_date(false);
    disk.set_position(0);
    FileSystem::new(disk, options).expect("mount")
}

/// The BPB fields of a FAT32 image that the raw edits need.
pub struct Fat32Layout {
    pub bytes_per_sector: usize,
    pub cluster_bytes: usize,
    pub reserved_sectors: usize,
    pub fats: usize,
    pub sectors_per_fat: usize,
    pub root_cluster: u32,
    pub fs_info_sector: usize,
}

impl Fat32Layout {
    pub fn of(image: &[u8]) -> Self {
        let u16_at = |at: usize| usize::from(u16::from_le_bytes([image[at], image[at + 1]]));
        let u32_at = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
        let bytes_per_sector = u16_at(11);
        Self {
            bytes_per_sector,
            cluster_bytes: bytes_per_sector * usize::from(image[13]),
            reserved_sectors: u16_at(14),
            fats: usize::from(image[16]),
            sectors_per_fat: u32_at(36) as usize,
            root_cluster: u32_at(44),
            fs_info_sector: u16_at(48),
        }
    }

    fn first_data_sector(&self) -> usize {
        self.reserved_sectors + self.fats * self.sectors_per_fat
    }

    pub fn cluster_start(&self, cluster: u32) -> usize {
        let sectors_per_cluster = self.cluster_bytes / self.bytes_per_sector;
        (self.first_data_sector() + (cluster as usize - 2) * sectors_per_cluster)
            * self.bytes_per_sector
    }

    pub fn set_fat_entry(&self, image: &mut [u8], cluster: u32, value: u32) {
        for fat in 0..self.fats {
            let start =
                (self.reserved_sectors + fat * self.sectors_per_fat) * self.bytes_per_sector;
            let at = start + cluster as usize * 4;
            image[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    /// The FSInfo free count is a hint that the raw edits would leave stale, and
    /// `fsck.vfat` flags a stale one; "unknown" is a value the format allows.
    pub fn forget_free_count(&self, image: &mut [u8]) {
        let at = self.fs_info_sector * self.bytes_per_sector + 488;
        image[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    }

    /// Points the root directory entry named `short_name` at `cluster`.
    pub fn set_first_cluster_of_root_entry(
        &self,
        image: &mut [u8],
        short_name: &[u8; 11],
        cluster: u32,
    ) {
        let start = self.cluster_start(self.root_cluster);
        for entry in image[start..start + self.cluster_bytes].chunks_mut(ENTRY) {
            if &entry[..11] == short_name {
                entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
                entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
                return;
            }
        }
        panic!("no entry {short_name:?}");
    }

    pub fn fat_entry(&self, image: &[u8], cluster: u32) -> u32 {
        let at = self.reserved_sectors * self.bytes_per_sector + cluster as usize * 4;
        u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) & 0x0FFF_FFFF
    }

    /// With no hint the allocator scans from the start of the FAT.
    pub fn forget_next_free_hint(&self, image: &mut [u8]) {
        let at = self.fs_info_sector * self.bytes_per_sector + 492;
        image[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    }

    pub fn first_cluster_of(&self, image: &[u8], dir_cluster: u32, short_name: &[u8; 11]) -> u32 {
        self.try_first_cluster_of(image, dir_cluster, short_name)
            .unwrap_or_else(|| panic!("no entry {short_name:?}"))
    }

    pub fn try_first_cluster_of(
        &self,
        image: &[u8],
        dir_cluster: u32,
        short_name: &[u8; 11],
    ) -> Option<u32> {
        let start = self.cluster_start(dir_cluster);
        for entry in image[start..start + self.cluster_bytes].chunks(ENTRY) {
            if &entry[..11] == short_name {
                let high = u32::from(u16::from_le_bytes([entry[20], entry[21]]));
                let low = u32::from(u16::from_le_bytes([entry[26], entry[27]]));
                return Some(high << 16 | low);
            }
        }
        None
    }
}

/// A FAT32 image with directory `d` in the root, `d` holding `.`, `..` and then
/// `used - 2` empty files named `N0000002`, `N0000003`, and so on, in a chain of
/// as many clusters as that takes. Building the directory through `create_file`
/// would rescan it for every name, which takes minutes for 65,536 entries.
pub fn image_with_directory_of(used: usize) -> Vec<u8> {
    let mut disk = Cursor::new(format(FatType::Fat32, 512, 40));
    mount(&mut disk)
        .root_dir()
        .create_dir("d")
        .expect("create d");
    let mut image = disk.into_inner();

    let layout = Fat32Layout::of(&image);
    let first = layout.first_cluster_of(&image, layout.root_cluster, b"D          ");
    let per_cluster = layout.cluster_bytes / ENTRY;
    let clusters = used.div_ceil(per_cluster).max(1);
    // A freshly formatted volume allocates upward, so d's cluster is followed by free ones.
    let chain: Vec<u32> = (first..first + clusters as u32).collect();
    for pair in chain.windows(2) {
        layout.set_fat_entry(&mut image, pair[0], pair[1]);
    }
    layout.set_fat_entry(&mut image, *chain.last().unwrap(), END_OF_CHAIN);

    let dot_entries =
        image[layout.cluster_start(first)..layout.cluster_start(first) + 2 * ENTRY].to_vec();
    for (index, cluster) in chain.iter().enumerate() {
        let start = layout.cluster_start(*cluster);
        image[start..start + layout.cluster_bytes].fill(0);
        for slot in 0..per_cluster {
            let entry_number = index * per_cluster + slot;
            if entry_number >= used {
                break;
            }
            let at = start + slot * ENTRY;
            if entry_number < 2 {
                image[at..at + ENTRY]
                    .copy_from_slice(&dot_entries[entry_number * ENTRY..][..ENTRY]);
                continue;
            }
            let name = format!("N{entry_number:07}   ");
            image[at..at + 11].copy_from_slice(name.as_bytes());
            image[at + 11] = 0x20;
        }
    }
    layout.forget_free_count(&mut image);
    image
}

/// Runs `fsck.vfat -n`; `None` when the tool isn't installed.
pub fn fsck(image: &[u8]) -> Option<String> {
    let path = std::env::temp_dir().join(format!(
        "lamfat-regression-{}-{:p}.img",
        std::process::id(),
        image
    ));
    std::fs::write(&path, image).expect("write image");
    let output = ["fsck.vfat", "/sbin/fsck.vfat", "/usr/sbin/fsck.vfat"]
        .iter()
        .find_map(|tool| {
            Command::new(tool)
                .arg("-n")
                .arg(&path)
                .stdin(Stdio::null())
                .output()
                .ok()
        });
    std::fs::remove_file(&path).ok();
    let output = output?;
    let report = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    Some(if output.status.success() {
        String::new()
    } else {
        report
    })
}

/// Fails the test with fsck's report if `fsck.vfat` finds anything wrong.
pub fn assert_fsck_clean(image: &[u8]) {
    if let Some(report) = fsck(image) {
        assert!(report.is_empty(), "fsck.vfat reports:\n{report}");
    }
}

/// Storage that logs every write call, so a test can rebuild the volume as a power
/// cut after any one of them would have left it.
pub struct Recorder {
    data: Vec<u8>,
    position: u64,
    writes: Vec<(usize, Vec<u8>)>,
}

impl std::io::Read for Recorder {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = self.position as usize;
        let count = buf.len().min(self.data.len().saturating_sub(start));
        buf[..count].copy_from_slice(&self.data[start..start + count]);
        self.position += count as u64;
        Ok(count)
    }
}

impl std::io::Write for Recorder {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let start = self.position as usize;
        if start + buf.len() > self.data.len() {
            return Ok(0);
        }
        self.data[start..start + buf.len()].copy_from_slice(buf);
        self.writes.push((start, buf.to_vec()));
        self.position += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl std::io::Seek for Recorder {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        self.position = match from {
            std::io::SeekFrom::Start(offset) => offset,
            std::io::SeekFrom::Current(delta) => (self.position as i64 + delta) as u64,
            std::io::SeekFrom::End(delta) => (self.data.len() as i64 + delta) as u64,
        };
        Ok(self.position)
    }
}

pub type RecordedRoot<'v, 'd> =
    Dir<'v, StdIoWrapper<&'d mut Recorder>, DefaultTimeProvider, LossyOemCpConverter>;

/// Every volume a power cut could leave while `operation` runs: The image as it
/// was, then after each write call, ending with the finished operation and the
/// unmount that follows it.
pub fn images_after_each_write(
    image: &[u8],
    operation: impl FnOnce(RecordedRoot<'_, '_>) -> Outcome,
) -> Vec<Vec<u8>> {
    let mut recorder = Recorder {
        data: image.to_vec(),
        position: 0,
        writes: Vec::new(),
    };
    {
        let options = FsOptions::new().update_accessed_date(false);
        let volume = FileSystem::new(&mut recorder, options).expect("mount");
        operation(volume.root_dir()).expect("the operation under test");
    }
    let mut current = image.to_vec();
    let mut images = vec![current.clone()];
    for (offset, bytes) in &recorder.writes {
        current[*offset..*offset + bytes.len()].copy_from_slice(bytes);
        images.push(current.clone());
    }
    images
}
