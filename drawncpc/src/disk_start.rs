//! What starts a disk, as WinAPE's autorun guesses it: the AMSDOS directory read from the image,
//! then a file named DISC or DISK, else a program named "-NAME" (a group's loader, listed first),
//! else a program named as a loader (LOADER, BOOT, START, MENU...), else the only BASIC file, else
//! the only file with no extension, else the only binary, else the
//! first program in alphabetical order; a notes or read-me program counts last. A disk with no
//! program gets CAT so the user can pick. A disk with no files boots with |cpm (CP/M, or a game that starts from
//! its first sector); one with several candidates gets CAT so the user can pick.

use std::path::PathBuf;

use drawncpc_core::system::bus::fdc::dsk_file::{Disk, Track};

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

/// The files on the disk in `image` (name, extension), or `None` when it has no AMSDOS directory.
pub fn files(image: &[u8]) -> Option<Vec<(String, String)>> {
    let disk = Disk::load(image.to_vec(), PathBuf::new()).ok()?;
    Some(directory(&disk)?.into_iter().map(|f| (f.name, f.ext)).collect())
}

/// A file of the directory: name and extension, spaces trimmed; `hidden` for a system file, one
/// CAT does not list.
#[derive(Debug, PartialEq)]
struct File {
    name: String,
    ext: String,
    hidden: bool,
}

#[derive(Debug, PartialEq)]
enum Pick {
    File(String),
    Cpm,
    Unsure,
}

/// A file named as notes or a read-me (NOTE, README, INFO, DOC, LISEZMOI…), punctuation aside.
fn reads_me(file: &File) -> bool {
    let name: String = file.name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
    ["NOTE", "README", "READ", "INFO", "DOC", "MANUAL", "HELP", "NOTICE", "LISEZ", "TEXT"].iter().any(|word| name.starts_with(word))
}

/// Names people read as "start me" among several programs.
const LOADERS: [&str; 9] = ["LOADER", "LOAD", "BOOT", "START", "RUN", "RUNME", "MENU", "AUTORUN", "MAIN"];

fn pick(all: &[File]) -> Pick {
    if all.is_empty() {
        return Pick::Cpm;
    }
    // Only what CAT lists, as people choose from it: a hidden file is never started (the CPC-Power
    // Ikari Warriors: a hidden .BIN beside ELITE.BAS and IKARI2.BAS). Nothing listed: CAT.
    let shown: Vec<File> = all.iter().filter(|f| !f.hidden).map(|f| File { name: f.name.clone(), ext: f.ext.clone(), hidden: false }).collect();
    let files = &shown[..];
    // The one file of a kind; a program that shows notes or a read-me does not count when the
    // disk has another (the 232425 maxidemo: -232425 and -NOTE, both programs).
    let only = |matches: &dyn Fn(&File) -> bool| {
        let found: Vec<&File> = files.iter().filter(|f| matches(f)).collect();
        let main: Vec<&File> = found.iter().copied().filter(|f| !reads_me(f)).collect();
        match (found.len(), main.len()) {
            (1, _) => Some(found[0]),
            (_, 1) => Some(main[0]),
            _ => None,
        }
    };
    let named = files.iter().find(|f| f.name == "DISC" || f.name == "DISK");
    // Programs: BASIC, binary, or no extension. A group's loader is often named "-NAME" so CAT
    // lists it first; else the first program in CAT's (alphabetical) order. Notes programs last.
    let programs = || {
        let mut list: Vec<&File> = files.iter().filter(|f| matches!(f.ext.as_str(), "" | "BAS" | "BIN")).collect();
        list.sort_by_key(|f| (reads_me(f), f.name.clone(), f.ext.clone()));
        list
    };
    let dashed = || programs().into_iter().find(|f| f.name.starts_with('-') && !reads_me(f));
    // A program named as the one that starts the rest (LOADER beside 3DRACING.BAS and .BIN).
    let loader = || programs().into_iter().find(|f| LOADERS.contains(&f.name.as_str()));
    let file = named
        .or_else(dashed)
        .or_else(loader)
        .or_else(|| only(&|f| f.ext == "BAS"))
        .or_else(|| only(&|f| f.ext.is_empty()))
        .or_else(|| only(&|f| f.ext == "BIN"))
        .or_else(|| programs().into_iter().next());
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
            // The second extension byte's top bit: a system file.
            let file = File { name: text(&entry[1..9]), ext: text(&entry[9..12]), hidden: entry[10] & 0x80 != 0 };
            // A name RUN" cannot type (control characters, NULs) is no program of anyone's.
            let typable = file.name.chars().chain(file.ext.chars()).all(|c| c >= ' ');
            if typable && !file.name.is_empty() && !files.contains(&file) {
                files.push(file);
            }
        }
    }
    Some(files)
}

/// A data format disk (40 tracks of 9 sectors of 512 bytes, sectors &C1 to &C9, the directory in
/// the first 4) holding `files` (name and bytes, an AMSDOS header in them when they have one), as
/// AMSDOS would have written them; `None` when they do not fit.
pub fn data_disk(files: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    const TRACKS: usize = 40;
    const SECTORS: usize = 9;
    const SECTOR: usize = 512;
    const BLOCK: usize = 1024;
    let blocks = TRACKS * SECTORS * SECTOR / BLOCK;
    let mut data = vec![0xE5u8; TRACKS * SECTORS * SECTOR];
    let mut directory: Vec<[u8; 32]> = Vec::new();
    // Blocks 0 and 1 hold the directory (64 entries).
    let mut next = 2;
    for (name, bytes) in files {
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let field = |text: &str, width: usize| {
            let mut out: Vec<u8> = text.to_uppercase().bytes().filter(|b| b.is_ascii_graphic()).take(width).collect();
            out.resize(width, b' ');
            out
        };
        let (stem, ext) = (field(stem, 8), field(ext, 3));
        // An extent: 16 blocks, 16 KB.
        for (extent, chunk) in bytes.chunks(16 * BLOCK).enumerate() {
            let mut entry = [0u8; 32];
            entry[1..9].copy_from_slice(&stem);
            entry[9..12].copy_from_slice(&ext);
            entry[12] = extent as u8;
            entry[15] = chunk.len().div_ceil(128) as u8;
            for (i, block) in chunk.chunks(BLOCK).enumerate() {
                if next >= blocks {
                    return None;
                }
                data[next * BLOCK..next * BLOCK + block.len()].copy_from_slice(block);
                entry[16 + i] = next as u8;
                next += 1;
            }
            directory.push(entry);
        }
    }
    if directory.len() > 64 {
        return None;
    }
    for (i, entry) in directory.iter().enumerate() {
        data[i * 32..i * 32 + 32].copy_from_slice(entry);
    }
    // The image: the disk header, then each track's header and sectors (laid out in order, &C1 first).
    let mut image = b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n".to_vec();
    image.extend(b"DrawnCPC      ");
    image.extend([TRACKS as u8, 1]);
    image.extend((((SECTORS * SECTOR) + 0x100) as u16).to_le_bytes());
    image.resize(0x100, 0);
    for track in 0..TRACKS {
        let start = image.len();
        image.extend(b"Track-Info\r\n");
        image.resize(start + 0x10, 0);
        image.extend([track as u8, 0, 0, 0, 2, SECTORS as u8, 0x4E, 0xE5]);
        for sector in 0..SECTORS {
            image.extend([track as u8, 0, 0xC1 + sector as u8, 2, 0, 0, 0, 0]);
        }
        image.resize(start + 0x100, 0);
        let at = track * SECTORS * SECTOR;
        image.extend(&data[at..at + SECTORS * SECTOR]);
    }
    Some(image)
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
        list.iter().map(|(n, e)| File { name: n.to_string(), ext: e.to_string(), hidden: false }).collect()
    }

    #[test]
    fn a_hidden_file_is_not_started_beside_the_ones_cat_lists() {
        let mut list = files(&[("SCREEN", "BIN"), ("WARRIORS", "BIN"), ("IKARI2", "BAS"), ("ELITE", "BAS"), ("LOADER", "BIN")]);
        list[4].hidden = true;
        assert_eq!(pick(&list), Pick::File("ELITE.BAS".into()));
        // Only hidden files: CAT, as a user sees nothing to start.
        let mut only = files(&[("GAME", "BIN")]);
        only[0].hidden = true;
        assert_eq!(pick(&only), Pick::Unsure);
    }

    #[test]
    fn a_notes_program_beside_the_main_one_is_not_started() {
        assert_eq!(pick(&files(&[("-232425", ""), ("-NOTE", "")])), Pick::File("-232425.".into()));
        assert_eq!(pick(&files(&[("GAME", "BAS"), ("README", "BAS")])), Pick::File("GAME.BAS".into()));
        assert_eq!(pick(&files(&[("PART2", ""), ("PART1", "")])), Pick::File("PART1.".into()), "two programs: the first in CAT's order");
        assert_eq!(pick(&files(&[("LOADER", "BAS"), ("-DEMO", "")])), Pick::File("-DEMO.".into()), "a -NAME loader first");
        assert_eq!(pick(&files(&[("SONG1", "128"), ("NOTES", "TXT")])), Pick::Unsure, "no program: CAT");
        assert_eq!(pick(&files(&[("-NOTE", "")])), Pick::File("-NOTE.".into()), "the only file starts, notes or not");
    }

    #[test]
    fn picks_the_starter_as_people_do() {
        // Nick's demo: the loader has no extension, its parts are .BI0-.BI5.
        let demo = files(&[("-202122", ""), ("202122", "BI0"), ("202122", "BI1"), ("202122", "BI5")]);
        assert_eq!(pick(&demo), Pick::File("-202122.".into()));
        assert_eq!(pick(&files(&[("BOULDER", "BAS"), ("BOULD", "BIN"), ("BOUL", "BIN")])), Pick::File("BOULDER.BAS".into()));
        assert_eq!(pick(&files(&[("GAME", "BIN"), ("DISC", "BAS"), ("INTRO", "BAS")])), Pick::File("DISC.BAS".into()));
        assert_eq!(pick(&files(&[("TWO", "BAS"), ("ONE", "BAS")])), Pick::File("ONE.BAS".into()), "several: the first in CAT's order");
        let racing = files(&[("3DRACING", "BAS"), ("3DRACING", "SCR"), ("3DRACING", "BIN"), ("LOADER", "BAS")]);
        assert_eq!(pick(&racing), Pick::File("LOADER.BAS".into()), "several: the one named as the loader");
        assert_eq!(pick(&[]), Pick::Cpm);
    }

    #[test]
    fn a_data_disk_of_loose_files_reads_back_and_starts_its_basic_file() {
        let header = |name: &[u8; 11], kind: u8, body: &[u8]| {
            let mut file = vec![0u8; 128];
            file[1..12].copy_from_slice(name);
            file[18] = kind;
            file.extend(body);
            file
        };
        let big = header(b"GAME    BAS", 0, &vec![0x2Au8; 20_000]);
        let image = data_disk(&[("GAME.BAS".into(), big.clone()), ("code.bin".into(), header(b"CODE    BIN", 2, &[1, 2, 3]))]).unwrap();
        let disk = Disk::load(image.clone(), PathBuf::new()).unwrap();
        assert_eq!(disk.tracks.len(), 40);
        assert_eq!(directory(&disk).unwrap(), files(&[("GAME", "BAS"), ("CODE", "BIN")]));
        assert_eq!(start_line(&image).as_deref(), Some("run\"GAME.BAS"));
        // The file's first block is block 2: track 0, sectors &C5 and &C6.
        let track0 = disk.tracks.iter().find(|t| t.track == 0).unwrap();
        assert_eq!(&sector(track0, 0xC5).unwrap()[..128], &big[..128]);
        // Too much for one disk.
        assert!(data_disk(&[("HUGE.BIN".into(), vec![0; 180 * 1024])]).is_none());
    }
}

#[cfg(test)]
mod real_disks {
    /// DRAWNCPC_DISKS=<file;file;...>: prints what starts each real image (a check by eye).
    #[test]
    fn real_disks() {
        let Ok(list) = std::env::var("DRAWNCPC_DISKS") else { return };
        for path in list.split(';') {
            let image = std::fs::read(path).unwrap();
            let why = drawncpc_core::system::bus::fdc::dsk_file::Disk::load(image.clone(), path.into()).err().map(|e| e.to_string());
            eprintln!("START {path}: {:?} {why:?}", super::start_line(&image));
        }
    }

}
