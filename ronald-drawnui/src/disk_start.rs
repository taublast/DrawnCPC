//! What starts a disk, as WinAPE's autorun guesses it: the AMSDOS directory read from the image,
//! then a file named DISC or DISK, else the only BASIC file, else the only file with no extension,
//! else the only binary. A disk with no files boots with |cpm (CP/M, or a game that starts from
//! its first sector); one with several candidates gets CAT so the user can pick.

use std::path::PathBuf;

use ronald_core::system::bus::fdc::dsk_file::{Disk, Track};

/// The line that starts the disk in `image`, or `None` when the image cannot be read.
pub fn start_line(image: &[u8]) -> Option<String> {
    let disk = Disk::load(image.to_vec(), PathBuf::new()).ok()?;
    let Some(files) = directory(&disk) else {
        // Not an AMSDOS format: it boots itself.
        return Some("|cpm".into());
    };
    Some(match pick(&files) {
        Pick::File(name) => format!("run\"{name}"),
        Pick::Cpm => "|cpm".into(),
        Pick::Unsure => "cat".into(),
    })
}

/// A file of the directory: name and extension, spaces trimmed.
#[derive(Debug, PartialEq)]
struct File {
    name: String,
    ext: String,
}

#[derive(Debug, PartialEq)]
enum Pick {
    File(String),
    Cpm,
    Unsure,
}

fn pick(files: &[File]) -> Pick {
    if files.is_empty() {
        return Pick::Cpm;
    }
    let only = |matches: &dyn Fn(&File) -> bool| {
        let found: Vec<&File> = files.iter().filter(|f| matches(f)).collect();
        (found.len() == 1).then(|| found[0])
    };
    let named = files.iter().find(|f| f.name == "DISC" || f.name == "DISK");
    let file = named
        .or_else(|| only(&|f| f.ext == "BAS"))
        .or_else(|| only(&|f| f.ext.is_empty()))
        .or_else(|| only(&|f| f.ext == "BIN"));
    match file {
        // A name without extension is run with a dot after it, or AMSDOS tries .BAS and .BIN.
        Some(f) if f.ext.is_empty() => Pick::File(format!("{}.", f.name)),
        Some(f) => Pick::File(format!("{}.{}", f.name, f.ext)),
        None => Pick::Unsure,
    }
}

/// The files of user 0 in the AMSDOS directory, or `None` when the disk has no AMSDOS format:
/// the DATA format keeps the directory in sectors C1-C4 of track 0, the SYSTEM format in 41-44 of
/// track 2.
fn directory(disk: &Disk) -> Option<Vec<File>> {
    let side0 = |number: u8| disk.tracks.iter().find(|t| t.track == number && t.side == 0);
    let (track, first) = match side0(0) {
        Some(t) if has_sector(t, 0xC1) => (t, 0xC1),
        _ => match side0(2) {
            Some(t) if has_sector(t, 0x41) => (t, 0x41),
            _ => return None,
        },
    };
    let mut files = Vec::new();
    for record in first..first + 4 {
        let Some(data) = sector(track, record) else { continue };
        for entry in data.chunks_exact(32) {
            // 0xE5: free; the first extent only (a long file has several entries).
            if entry[0] != 0 || entry[12] != 0 {
                continue;
            }
            let text = |bytes: &[u8]| bytes.iter().map(|b| (b & 0x7F) as char).collect::<String>().trim_end().to_owned();
            let file = File { name: text(&entry[1..9]), ext: text(&entry[9..12]) };
            if !file.name.is_empty() && !files.contains(&file) {
                files.push(file);
            }
        }
    }
    Some(files)
}

fn has_sector(track: &Track, record: u8) -> bool {
    track.sector_infos.iter().any(|s| s.chrn.record == record)
}

fn sector(track: &Track, record: u8) -> Option<&[u8]> {
    let i = track.sector_infos.iter().position(|s| s.chrn.record == record)?;
    track.sectors.get(i).map(Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> Vec<File> {
        list.iter().map(|(n, e)| File { name: n.to_string(), ext: e.to_string() }).collect()
    }

    #[test]
    fn picks_the_starter_as_people_do() {
        // Nick's demo: the loader has no extension, its parts are .BI0-.BI5.
        let demo = files(&[("-202122", ""), ("202122", "BI0"), ("202122", "BI1"), ("202122", "BI5")]);
        assert_eq!(pick(&demo), Pick::File("-202122.".into()));
        assert_eq!(pick(&files(&[("BOULDER", "BAS"), ("BOULD", "BIN"), ("BOUL", "BIN")])), Pick::File("BOULDER.BAS".into()));
        assert_eq!(pick(&files(&[("GAME", "BIN"), ("DISC", "BAS"), ("INTRO", "BAS")])), Pick::File("DISC.BAS".into()));
        assert_eq!(pick(&files(&[("ONE", "BAS"), ("TWO", "BAS")])), Pick::Unsure);
        assert_eq!(pick(&[]), Pick::Cpm);
    }
}

#[cfg(test)]
mod real_disks {
    /// RONALD_DISKS=<file;file;...>: prints what starts each real image (a check by eye).
    #[test]
    fn real_disks() {
        let Ok(list) = std::env::var("RONALD_DISKS") else { return };
        for path in list.split(';') {
            let image = std::fs::read(path).unwrap();
            let why = ronald_core::system::bus::fdc::dsk_file::Disk::load(image.clone(), path.into()).err().map(|e| e.to_string());
            eprintln!("START {path}: {:?} {why:?}", super::start_line(&image));
        }
    }
}
