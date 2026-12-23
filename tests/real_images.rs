//! Reads FAT images made by dosfstools and mtools, filled through Linux's vfat
//! driver or mtools, and compares every entry with what Linux's vfat driver
//! showed for the same image. Needs the directory named by `LAMFAT_REAL_IMAGES`,
//! which holds `manifest.tsv` (`IMAGE<TAB>ORACLE[<TAB>OFFSET<TAB>LENGTH]` per
//! line) and the files it names. Skips with a message when the variable is
//! unset.
//!
//! An oracle line is `d PATH ATTR`, `f PATH SIZE SHA256 ATTR` or `E PATH ERROR`
//! (see `tests/audit/mod.rs`). Where Linux reported an error for an entry,
//! lamfat must report one too or leave the entry out; it may not hand back bytes.

mod audit;

use std::{collections::BTreeMap, fs, path::PathBuf};

fn dir() -> Option<PathBuf> {
    let Some(dir) = std::env::var_os("LAMFAT_REAL_IMAGES") else {
        eprintln!("LAMFAT_REAL_IMAGES isn't set, skipping the real-image tests");
        return None;
    };
    Some(PathBuf::from(dir))
}

fn manifest(dir: &std::path::Path) -> Vec<(String, String, u64, Option<u64>)> {
    fs::read_to_string(dir.join("manifest.tsv"))
        .expect("manifest.tsv")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (
                f[0].to_string(),
                f[1].to_string(),
                f.get(2).map_or(0, |s| s.parse().unwrap()),
                f.get(3).map(|s| s.parse().unwrap()),
            )
        })
        .collect()
}

fn keyed(lines: impl Iterator<Item = String>) -> BTreeMap<String, String> {
    lines
        .filter(|l| matches!(l.split('\t').next(), Some("f" | "d" | "E")))
        .map(|l| (l.split('\t').nth(1).unwrap_or("").to_string(), l))
        .collect()
}

/// Differences between Linux's view and lamfat's, as lines. Empty means they agree.
fn differences(dir: &std::path::Path, image: &str) -> Vec<String> {
    let (_, oracle, offset, length) = manifest(dir)
        .into_iter()
        .find(|m| m.0 == image)
        .expect("image in manifest");
    let linux_text = fs::read_to_string(dir.join(&oracle)).expect("oracle");
    if linux_text.starts_with("REFUSED") {
        let got = audit::mount_and_walk(&dir.join(image), offset, length, false);
        return if got.is_err() {
            vec![]
        } else {
            vec![format!("{image}: Linux refused it and lamfat mounted it")]
        };
    }
    let linux = keyed(linux_text.lines().map(str::to_string));
    let got = match audit::mount_and_walk(&dir.join(image), offset, length, false) {
        Ok(m) => keyed(m.lines.into_iter()),
        Err(e) => {
            return vec![format!(
                "{image}: lamfat refused it ({e}) and Linux mounted it"
            )]
        }
    };
    let mut out = Vec::new();
    for (path, l) in &linux {
        match (l.starts_with("E\t"), got.get(path)) {
            (false, Some(g)) if g == l => {}
            (true, None) => {}
            (true, Some(g)) if g.starts_with("E\t") => {}
            (_, other) => out.push(format!(
                "{image}: Linux `{}`, lamfat `{}`",
                short(l),
                other.map_or("<absent>".to_string(), |g| short(g))
            )),
        }
    }
    for (path, g) in &got {
        if !linux.contains_key(path) && !g.starts_with("E\t") {
            out.push(format!(
                "{image}: lamfat lists `{}` that Linux doesn't",
                short(g)
            ));
        }
    }
    out
}

fn short(l: &str) -> String {
    l.chars().take(110).collect()
}

fn assert_agrees(images: &[&str]) {
    let Some(dir) = dir() else { return };
    let mut all = Vec::new();
    for image in images {
        if manifest(&dir).iter().any(|m| m.0 == *image) {
            all.extend(differences(&dir, image));
        }
    }
    assert!(
        all.is_empty(),
        "{} difference(s):\n{}",
        all.len(),
        all.join("\n")
    );
}

#[test]
fn every_image_matches_linux() {
    let Some(dir) = dir() else { return };
    let names: Vec<String> = manifest(&dir).into_iter().map(|m| m.0).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_agrees(&refs);
}

#[test]
fn short_names_with_oem_bytes_read_like_linux() {
    assert_agrees(&[
        "e32_oem_high_byte.img",
        "c16_oem_high_byte.img",
        "c12_oem_high_byte.img",
        "e32_e5_lead_byte.img",
    ]);
}

#[test]
fn a_chain_that_ends_early_is_an_error_as_in_linux() {
    assert_agrees(&[
        "e32_chain_shorter.img",
        "e32_chain_bad_cluster.img",
        "c16_chain_shorter.img",
        "e32_chain_to_free.img",
        "e32_size_4g_short_chain.img",
    ]);
}

#[test]
fn a_long_name_ends_at_its_terminator_as_in_linux() {
    assert_agrees(&["e32_lfn_junk_after_term.img"]);
}

#[test]
fn volumes_mkfs_fat_makes_read_exactly() {
    assert_agrees(&[
        "h12.img",
        "h16.img",
        "h16_r64.img",
        "h16_S4096.img",
        "h32_s8.img",
        "h32_S4096.img",
        "h32_4kn_260M.img",
        "h32_512e_512M.img",
        "frag2_32.img",
        "gpt512.img",
    ]);
}
