//! What starts a disk, as WinAPE's autorun guesses it: the AMSDOS directory read from the image,
//! then a file named DISC or DISK, else a program named "-NAME" (a group's loader, listed first),
//! else a program named as a loader (LOADER, BOOT, START, MENU...), else the BASIC program whose
//! lines RUN, LOAD or CHAIN another file of the disk (and that no other one runs), else the only
//! BASIC file, else the only file with no extension, else the only binary; a notes or read-me
//! program counts last. No single starter (several programs of one kind, two loaders): CAT, the
//! user picks. A disk with no program gets CAT too. A disk with no files boots with |cpm (CP/M, or a game that starts from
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
    let listing = |file: &File| listing(&file_bytes(&disk, file)?);
    Some(match pick_reading(&files, &listing) {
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

/// The one file in `found`; none when there are several (the user picks from CAT).
fn single<T>(found: Vec<T>) -> Option<T> {
    let mut found = found.into_iter();
    match (found.next(), found.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

/// Names people read as "start me" among several programs.
const LOADERS: [&str; 9] = ["LOADER", "LOAD", "BOOT", "START", "RUN", "RUNME", "MENU", "AUTORUN", "MAIN"];

#[cfg(test)]
fn pick(all: &[File]) -> Pick {
    pick_reading(all, &|_| None)
}

/// `listing`: a BASIC file's lines as LIST shows them, `None` when it cannot be read.
fn pick_reading(all: &[File], listing: &dyn Fn(&File) -> Option<String>) -> Pick {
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
    // One alone: two programs named as loaders leave the choice to the user.
    let loader = || single(programs().into_iter().filter(|f| LOADERS.contains(&f.name.as_str())).collect());
    // A BASIC program that starts or loads another file of the disk, as LIST shows a person; of
    // several, the one no other program runs (the first of a chain).
    let runner = || {
        let basic: Vec<&File> = programs().into_iter().filter(|f| f.ext == "BAS").collect();
        let runs: Vec<(&File, Vec<&File>)> = basic
            .iter()
            .filter_map(|&f| {
                let text = listing(f)?;
                let named: Vec<&File> = loads(&text).iter().filter_map(|name| all.iter().find(|other| same_file(name, other) && *other != f)).collect();
                (!named.is_empty()).then_some((f, named))
            })
            .collect();
        let run_by_another = |f: &File| runs.iter().any(|(from, named)| *from != f && named.iter().any(|n| n.name == f.name && n.ext == f.ext));
        single(runs.iter().map(|(f, _)| *f).filter(|f| !run_by_another(f)).collect())
    };
    let file = named
        .or_else(dashed)
        .or_else(loader)
        .or_else(runner)
        .or_else(|| only(&|f| f.ext == "BAS"))
        .or_else(|| only(&|f| f.ext.is_empty()))
        // A binary beside BASIC programs is what they load, not a choice of its own.
        .or_else(|| if programs().iter().any(|f| f.ext == "BAS") { None } else { only(&|f| f.ext == "BIN") });
    match file {
        // A name without extension is run with a dot after it, or AMSDOS tries .BAS and .BIN.
        Some(f) if f.ext.is_empty() => Pick::File(format!("{}.", f.name)),
        Some(f) => Pick::File(format!("{}.{}", f.name, f.ext)),
        None => Pick::Unsure,
    }
}

/// The file names a BASIC program starts or loads (RUN"x, LOAD"x, CHAIN"x, CHAIN MERGE"x), as
/// typed, upper case.
fn loads(listing: &str) -> Vec<String> {
    let text = listing.to_uppercase();
    let mut names = Vec::new();
    for word in ["RUN", "LOAD", "CHAIN", "MERGE"] {
        let mut rest = text.as_str();
        while let Some(at) = rest.find(word) {
            rest = &rest[at + word.len()..];
            if let Some(quoted) = rest.trim_start().strip_prefix('"') {
                names.push(quoted.chars().take_while(|c| *c != '"' && *c != '\n').collect::<String>().trim().to_owned());
            }
        }
    }
    names
}

/// `name` as RUN" takes it ("GAME", "GAME.BIN", "A:GAME.") names `file`.
fn same_file(name: &str, file: &File) -> bool {
    // "!" before the name: no "Loading..." messages.
    let name = name.trim_start_matches('!');
    let name = name.strip_prefix("A:").unwrap_or(name);
    match name.split_once('.') {
        Some((stem, ext)) => stem.trim() == file.name && (ext.trim() == file.ext || ext.trim().is_empty() && file.ext.is_empty()),
        None => name.trim() == file.name,
    }
}

/// The lines of BASIC file `bytes` (AMSDOS header, then the program as it sits in memory) as
/// LIST shows them; `None` when it is no BASIC file.
fn listing(bytes: &[u8]) -> Option<String> {
    use std::sync::OnceLock;
    static KEYWORDS: OnceLock<Option<crate::basic::Keywords>> = OnceLock::new();
    let header = bytes.get(..128)?;
    let sum: u16 = header[..67].iter().map(|b| *b as u16).sum();
    // A header (its checksum right) of a BASIC file (type 0, or 1 when protected).
    if sum != u16::from_le_bytes([header[67], header[68]]) || header[18] & 0x0E != 0 {
        return None;
    }
    let length = u16::from_le_bytes([header[24], header[25]]) as usize;
    let mut program = bytes.get(128..128 + length).unwrap_or(&bytes[128..]).to_vec();
    // A protected program (SAVE ,P) is kept scrambled with AMSDOS's two key tables.
    if header[18] & 1 != 0 {
        const KEY13: [u8; 13] = [0xE2, 0x9D, 0xDB, 0x1A, 0x42, 0x29, 0x39, 0xC6, 0xB3, 0xC6, 0x90, 0x45, 0x8A];
        const KEY11: [u8; 11] = [0x49, 0xB1, 0x36, 0xF0, 0x2E, 0x1E, 0x06, 0x2A, 0x28, 0x19, 0xEA];
        for (i, byte) in program.iter_mut().enumerate() {
            *byte ^= KEY13[i % 13] ^ KEY11[i % 11];
        }
    }
    let keywords = KEYWORDS.get_or_init(|| crate::basic::Keywords::from_rom(crate::BASIC_ROM)).as_ref()?;
    Some(crate::basic::list(keywords, |a| a.checked_sub(0x170).and_then(|i| program.get(i as usize)).copied().unwrap_or(0)))
}

/// The directory's format: the track holding its first sector, that sector, and the track the
/// first block starts on (data format: 0, sectors C1-C9; system format: 2, sectors 41-49).
fn format(disk: &Disk) -> Option<(&Track, u8, u8)> {
    let side0 = |number: u8| disk.tracks.iter().find(|t| t.track == number && t.side == 0);
    match side0(0) {
        Some(t) if has_sector(t, 0xC1) => Some((t, 0xC1, 0)),
        _ => match side0(2) {
            Some(t) if has_sector(t, 0x41) => Some((t, 0x41, 2)),
            _ => None,
        },
    }
}

/// The bytes of `file` (user 0): its extents in order, each block two sectors, 1 KB.
fn file_bytes(disk: &Disk, file: &File) -> Option<Vec<u8>> {
    let (track, first, base) = format(disk)?;
    let mut extents: Vec<(u8, u8, Vec<u8>)> = Vec::new();
    for record in first..first + 4 {
        let Some(data) = sector(track, record) else { continue };
        for entry in data.chunks_exact(32) {
            let text = |bytes: &[u8]| bytes.iter().map(|b| (b & 0x7F) as char).collect::<String>().trim_end().to_owned();
            if entry[0] == 0 && text(&entry[1..9]) == file.name && text(&entry[9..12]) == file.ext {
                extents.push((entry[12], entry[15], entry[16..32].iter().copied().filter(|b| *b != 0).collect()));
            }
        }
    }
    extents.sort_by_key(|(extent, ..)| *extent);
    let mut bytes = Vec::new();
    for (_, records, blocks) in extents {
        let start = bytes.len();
        for block in blocks {
            for half in 0..2 {
                let at = block as usize * 2 + half;
                let t = disk.tracks.iter().find(|t| t.track as usize == base as usize + at / 9 && t.side == 0)?;
                bytes.extend_from_slice(sector(t, first + (at % 9) as u8)?);
            }
        }
        bytes.truncate(start + records as usize * 128);
    }
    (!bytes.is_empty()).then_some(bytes)
}

/// The files of user 0 in the AMSDOS directory, or `None` when the disk has no AMSDOS format:
/// the DATA format keeps the directory in sectors C1-C4 of track 0, the SYSTEM format in 41-44 of
/// track 2.
fn directory(disk: &Disk) -> Option<Vec<File>> {
    let (track, first, _) = format(disk)?;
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
    fn the_basic_program_that_runs_the_others_starts() {
        let keywords = crate::basic::Keywords::from_rom(crate::BASIC_ROM).unwrap();
        // 10 MODE 1:RUN"GAME.BIN" as BASIC keeps it: length, number, tokens, 0; then 0 0.
        let (mode, run) = (keywords.token("MODE").unwrap(), keywords.token("RUN").unwrap());
        let mut tokens = vec![mode, 0x0F, 0x01, run];
        tokens.extend(b"\"GAME.BIN\"");
        tokens.push(0);
        let mut program = ((tokens.len() + 4) as u16).to_le_bytes().to_vec();
        program.extend(10u16.to_le_bytes());
        program.extend(tokens);
        program.extend([0, 0]);
        let mut header = vec![0u8; 128];
        header[1..12].copy_from_slice(b"INTRO   BAS");
        header[24..26].copy_from_slice(&(program.len() as u16).to_le_bytes());
        header[64..66].copy_from_slice(&(program.len() as u16).to_le_bytes());
        let sum: u16 = header[..67].iter().map(|b| *b as u16).sum();
        header[67..69].copy_from_slice(&sum.to_le_bytes());
        let intro = [header, program].concat();
        let game = |name: &[u8; 11]| {
            let mut h = vec![0u8; 128];
            h[1..12].copy_from_slice(name);
            h[18] = 2;
            h.extend([0u8; 300]);
            h
        };
        let image = data_disk(&[("GAME.BAS".into(), game(b"GAME    BAS")), ("GAME.BIN".into(), game(b"GAME    BIN")), ("INTRO.BAS".into(), intro)]).unwrap();
        assert_eq!(start_line(&image).as_deref(), Some("run\"INTRO.BAS"));
    }

    #[test]
    fn a_hidden_file_is_not_started_beside_the_ones_cat_lists() {
        let mut list = files(&[("SCREEN", "BIN"), ("WARRIORS", "BIN"), ("IKARI2", "BAS"), ("ELITE", "BAS"), ("LOADER", "BIN")]);
        list[4].hidden = true;
        // Two BASIC programs and nothing read from them: CAT (the real disk's ELITE.BAS runs the
        // other one, read in `real_disks`).
        assert_eq!(pick(&list), Pick::Unsure);
        // Only hidden files: CAT, as a user sees nothing to start.
        let mut only = files(&[("GAME", "BIN")]);
        only[0].hidden = true;
        assert_eq!(pick(&only), Pick::Unsure);
    }

    #[test]
    fn a_notes_program_beside_the_main_one_is_not_started() {
        assert_eq!(pick(&files(&[("-232425", ""), ("-NOTE", "")])), Pick::File("-232425.".into()));
        assert_eq!(pick(&files(&[("GAME", "BAS"), ("README", "BAS")])), Pick::File("GAME.BAS".into()));
        assert_eq!(pick(&files(&[("PART2", ""), ("PART1", "")])), Pick::Unsure, "two programs, no starter: CAT");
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
        assert_eq!(pick(&files(&[("TWO", "BAS"), ("ONE", "BAS")])), Pick::Unsure, "several apps, no starter: CAT");
        assert_eq!(pick(&files(&[("MENU", "BAS"), ("LOADER", "BAS"), ("GAME", "BIN")])), Pick::Unsure, "two loaders: CAT");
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
