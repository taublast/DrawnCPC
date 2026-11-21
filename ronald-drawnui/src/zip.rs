//! Just enough ZIP to take a disk image out of a download: the central directory, and the files
//! stored as they are or deflated (what every ZIP tool writes).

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
        _ => return None,
    };
    (bytes.len() == entry.size).then_some(bytes)
}

struct Entry {
    name: String,
    method: u16,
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
            compressed: u32le(zip, at + 20)? as usize,
            size: u32le(zip, at + 24)? as usize,
            local_header: u32le(zip, at + 42)? as usize,
        });
        at += 46 + name_length + u16le(zip, at + 30)? as usize + u16le(zip, at + 32)? as usize;
    }
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
