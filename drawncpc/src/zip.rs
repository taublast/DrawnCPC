//! Just enough ZIP to take a disk image out of a download: the central directory, and the files
//! stored as they are, deflated (what every ZIP tool writes) or imploded (PKZIP 1, 1989 to 1993,
//! common in old CPC archives).

/// The bytes of a gzip file (one member: what web servers and data dumps give).
pub fn gunzip(gz: &[u8]) -> Option<Vec<u8>> {
    if gz.get(..3)? != [0x1f, 0x8b, 8] {
        return None;
    }
    let flags = gz[3];
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + u16le(gz, at)? as usize;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            at += gz.get(at..)?.iter().position(|b| *b == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    miniz_oxide::inflate::decompress_to_vec(gz.get(at..gz.len().checked_sub(8)?)?).ok()
}

/// The files of `zip` by name, or `None` when it is not a ZIP this reads.
pub fn names(zip: &[u8]) -> Option<Vec<String>> {
    Some(entries(zip)?.into_iter().map(|e| e.name).collect())
}

/// The bytes of file `name` in `zip`.
pub fn read(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let entry = entries(zip)?.into_iter().find(|e| e.name == name)?;
    let local = entry.local_header;
    if u32le(zip, local)? != 0x0403_4b50 {
        return None;
    }
    let start = local + 30 + u16le(zip, local + 26)? as usize + u16le(zip, local + 28)? as usize;
    let data = zip.get(start..start.checked_add(entry.compressed)?)?;
    let bytes = match entry.method {
        0 => data.to_vec(),
        8 => miniz_oxide::inflate::decompress_to_vec(data).ok()?,
        6 => explode(data, entry.size, entry.flags)?,
        _ => return None,
    };
    (bytes.len() == entry.size).then_some(bytes)
}

struct Entry {
    name: String,
    method: u16,
    flags: u16,
    compressed: usize,
    size: usize,
    local_header: usize,
}

fn u16le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn entries(zip: &[u8]) -> Option<Vec<Entry>> {
    // The end record sits in the last 22 bytes plus a comment of up to 64 KB.
    let from = zip.len().saturating_sub(22 + 0xffff);
    let end = (from..=zip.len().checked_sub(22)?).rev().find(|&i| u32le(zip, i) == Some(0x0605_4b50))?;
    let count = u16le(zip, end + 10)? as usize;
    let mut at = u32le(zip, end + 16)? as usize;
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        if u32le(zip, at)? != 0x0201_4b50 {
            return None;
        }
        let name_length = u16le(zip, at + 28)? as usize;
        let name = String::from_utf8_lossy(zip.get(at + 46..at + 46 + name_length)?).into_owned();
        list.push(Entry {
            name,
            method: u16le(zip, at + 10)?,
            flags: u16le(zip, at + 8)?,
            compressed: u32le(zip, at + 20)? as usize,
            size: u32le(zip, at + 24)? as usize,
            local_header: u32le(zip, at + 42)? as usize,
        });
        at += 46 + name_length + u16le(zip, at + 30)? as usize + u16le(zip, at + 32)? as usize;
    }
    Some(list)
}

/// The bits of imploded data, the lowest bit of each byte first.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.at / 8)?;
        let bit = (byte >> (self.at % 8)) & 1;
        self.at += 1;
        Some(bit as u32)
    }

    /// `count` bits as a number, the first one read the lowest.
    fn number(&mut self, count: u32) -> Option<u32> {
        (0..count).try_fold(0, |n, i| Some(n | self.bit()? << i))
    }
}

/// A Shannon-Fano tree of implode: by code length, the codes and their symbols.
struct Tree {
    codes: Vec<std::collections::HashMap<u32, u16>>,
}

impl Tree {
    /// The tree stored at the reader: a count of bytes, then per byte a run of symbols that share
    /// a code length (low 4 bits: the length - 1; high 4 bits: how many - 1). The codes follow
    /// APPNOTE 5.3.6: by length, the longest first, counted down from the top of 16 bits.
    fn read(bits: &mut Bits, symbols: usize) -> Option<Tree> {
        let bytes = bits.number(8)? + 1;
        let mut lengths = Vec::with_capacity(symbols);
        for _ in 0..bytes {
            let byte = bits.number(8)?;
            for _ in 0..(byte >> 4) + 1 {
                lengths.push((byte & 0xF) + 1);
            }
        }
        if lengths.len() != symbols {
            return None;
        }
        let mut order: Vec<usize> = (0..symbols).collect();
        order.sort_by_key(|&s| (lengths[s], s));
        let mut codes = vec![std::collections::HashMap::new(); 17];
        let (mut code, mut increment, mut last) = (0u32, 0u32, 0u32);
        for &symbol in order.iter().rev() {
            code = code.wrapping_add(increment) & 0xFFFF;
            if lengths[symbol] != last {
                last = lengths[symbol];
                increment = 1 << (16 - last);
            }
            codes[last as usize].insert(code >> (16 - last), symbol as u16);
        }
        Some(Tree { codes })
    }

    /// The next symbol: its code's bits come highest first.
    fn decode(&self, bits: &mut Bits) -> Option<u16> {
        let mut value = 0;
        for length in 1..=16 {
            value = value << 1 | bits.bit()?;
            if let Some(&symbol) = self.codes[length].get(&value) {
                return Some(symbol);
            }
        }
        None
    }
}

/// Imploded `data` unpacked to `size` bytes (APPNOTE 5.3). Flag bit 1: an 8 KB window (else 4 KB);
/// bit 2: literals coded by a tree of their own (else stored as bytes).
fn explode(data: &[u8], size: usize, flags: u16) -> Option<Vec<u8>> {
    let (big_window, literal_tree) = (flags & 2 != 0, flags & 4 != 0);
    let mut bits = Bits { data, at: 0 };
    let literals = if literal_tree { Some(Tree::read(&mut bits, 256)?) } else { None };
    let lengths = Tree::read(&mut bits, 64)?;
    let distances = Tree::read(&mut bits, 64)?;
    let low_bits = if big_window { 7 } else { 6 };
    let shortest = if literal_tree { 3 } else { 2 };
    let mut out = Vec::with_capacity(size);
    while out.len() < size {
        if bits.bit()? == 1 {
            let byte = match &literals {
                Some(tree) => tree.decode(&mut bits)? as u8,
                None => bits.number(8)? as u8,
            };
            out.push(byte);
        } else {
            let low = bits.number(low_bits)?;
            let distance = ((distances.decode(&mut bits)? as u32) << low_bits | low) as usize + 1;
            let mut length = lengths.decode(&mut bits)? as usize;
            if length == 63 {
                length += bits.number(8)? as usize;
            }
            length += shortest;
            for _ in 0..length.min(size - out.len()) {
                // Before the start of the file: zeros.
                let byte = out.len().checked_sub(distance).map_or(0, |at| out[at]);
                out.push(byte);
            }
        }
    }
    Some(out)
}

/// A ZIP of `files` stored as they are, for tests.
#[cfg(test)]
pub fn stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let crc32 = |bytes: &[u8]| !bytes.iter().fold(!0u32, |crc, b| (0..8).fold(crc ^ *b as u32, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }));
    let (mut zip, mut central) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let (crc, size, at) = (crc32(bytes), bytes.len() as u32, zip.len() as u32);
        zip.extend(b"PK\x03\x04\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        zip.extend(crc.to_le_bytes());
        zip.extend(size.to_le_bytes());
        zip.extend(size.to_le_bytes());
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0, 0]);
        zip.extend(name.as_bytes());
        zip.extend(*bytes);
        central.extend(b"PK\x01\x02\x14\x00\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(at.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let (start, length) = (zip.len() as u32, central.len() as u32);
    zip.extend(central);
    zip.extend(b"PK\x05\x06\x00\x00\x00\x00");
    zip.extend((files.len() as u16).to_le_bytes());
    zip.extend((files.len() as u16).to_le_bytes());
    zip.extend(length.to_le_bytes());
    zip.extend(start.to_le_bytes());
    zip.extend([0, 0]);
    zip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gzip_file_unpacks() {
        // "hello\n" as gzip -n writes it.
        let gz = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0xe7, 2, 0, 0x20, 0x30, 0x3a, 0x36, 6, 0, 0, 0];
        assert_eq!(gunzip(&gz).unwrap(), b"hello\n");
        assert!(gunzip(b"not gzip").is_none());
    }

    #[test]
    fn a_stored_zip_reads_back() {
        let zip = stored(&[("A.TXT", b"one"), ("B.BIN", &[0, 1, 2])]);
        assert_eq!(names(&zip).unwrap(), ["A.TXT", "B.BIN"]);
        assert_eq!(read(&zip, "B.BIN").unwrap(), [0, 1, 2]);
    }

    #[test]
    fn reads_stored_and_deflated_files() {
        let zip = include_bytes!("../tests/fixtures/sample.zip");
        assert_eq!(names(zip).unwrap(), ["stored.txt", "dir/deflated.dsk"]);
        assert_eq!(read(zip, "stored.txt").unwrap(), b"stored as it is");
        let dsk = read(zip, "dir/deflated.dsk").unwrap();
        assert!(dsk.starts_with(b"MV - CPC") && dsk.len() == 4096);
        assert!(read(zip, "missing").is_none());
        assert!(names(b"not a zip").is_none());
    }

    /// IMPLODED_ZIP=<a ZIP of imploded files> IMPLODED_FILES=<the same files unpacked by another
    /// tool>: every file comes out the same.
    #[test]
    fn unpacks_imploded_files_as_pkzip_did() {
        let (Ok(zip), Ok(dir)) = (std::env::var("IMPLODED_ZIP"), std::env::var("IMPLODED_FILES")) else { return };
        let zip = std::fs::read(zip).unwrap();
        let list = entries(&zip).unwrap();
        assert!(list.iter().any(|e| e.method == 6), "no imploded file in that ZIP");
        for entry in list {
            let expected = std::fs::read(format!("{dir}/{}", entry.name)).unwrap();
            assert_eq!(read(&zip, &entry.name).as_deref(), Some(expected.as_slice()), "{} (method {}, flags {})", entry.name, entry.method, entry.flags);
        }
    }
}
