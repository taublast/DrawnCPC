//! The BASIC program in the CPC's memory as LIST shows it, read straight from RAM, so a protected
//! program lists too. The keywords come from the BASIC ROM's own tables.

/// Where Locomotive BASIC keeps the program, on every CPC.
const PROGRAM_START: u16 = 0x0170;

pub struct Keywords {
    /// Tokens &80-&FE.
    commands: Vec<Option<String>>,
    /// Tokens after &FF.
    functions: Vec<Option<String>>,
}

impl Keywords {
    /// The keyword tables of BASIC ROM `rom`. One table per first letter, Z first and A last;
    /// each entry is the name without its first letter (its last character with bit 7 set), then
    /// its token, and 0 ends a letter's table. Tokens below &80 are functions, written after &FF.
    pub fn from_rom(rom: &[u8]) -> Option<Self> {
        // ZONE (&DA), then YPOS (function &48): where the tables start.
        const START: [u8; 10] = [0x4F, 0x4E, 0xC5, 0xDA, 0x00, 0x50, 0x4F, 0xD3, 0x48, 0x00];
        let mut at = rom.windows(START.len()).position(|w| w == START)?;
        let mut keywords = Keywords { commands: vec![None; 128], functions: vec![None; 128] };
        for letter in (b'A'..=b'Z').rev() {
            while *rom.get(at)? != 0 {
                let mut name = String::from(letter as char);
                loop {
                    let byte = *rom.get(at)?;
                    at += 1;
                    // Tabs mark where the keyword may hold a space (ON ERROR GOTO 0).
                    if byte & 0x7F >= 0x20 {
                        name.push((byte & 0x7F) as char);
                    }
                    if byte & 0x80 != 0 {
                        break;
                    }
                }
                let token = *rom.get(at)? as usize;
                at += 1;
                let table = if token >= 0x80 { &mut keywords.commands[token - 0x80] } else { &mut keywords.functions[token] };
                table.get_or_insert(name);
            }
            at += 1;
        }
        // The tokens with no letter: the comment mark and the operators.
        let symbols = [(0xC0, "'"), (0xEE, ">"), (0xEF, "="), (0xF0, ">="), (0xF1, "<"), (0xF2, "<>"), (0xF3, "<="), (0xF4, "+"), (0xF5, "-"), (0xF6, "*"), (0xF7, "/"), (0xF8, "^"), (0xF9, "\\")];
        for (token, text) in symbols {
            keywords.commands[token - 0x80].get_or_insert(text.into());
        }
        Some(keywords)
    }

    /// The token of command `word` (MODE, RUN...).
    #[cfg(test)]
    pub fn token(&self, word: &str) -> Option<u8> {
        self.commands.iter().position(|w| w.as_deref() == Some(word)).map(|i| 0x80 + i as u8)
    }
}

/// The program as LIST shows it, one line per program line. `peek` reads RAM.
pub fn list(keywords: &Keywords, peek: impl Fn(u16) -> u8) -> String {
    let word = |a: u16| u16::from_le_bytes([peek(a), peek(a.wrapping_add(1))]);
    let mut out = String::new();
    let mut at = PROGRAM_START;
    // Each line: its length (0 ends the program), its number, the tokens, a 0.
    loop {
        let length = word(at);
        let Some(end) = at.checked_add(length) else { break };
        if length < 5 {
            break;
        }
        out += &format!("{} ", word(at + 2));
        line(keywords, &peek, &word, at + 4, end, &mut out);
        out.push('\n');
        at = end;
    }
    out
}

fn line(keywords: &Keywords, peek: &impl Fn(u16) -> u8, word: &impl Fn(u16) -> u16, mut p: u16, end: u16, out: &mut String) {
    // Characters up to and with the one that has bit 7 set (a variable's or an RSX's name).
    let name = |p: &mut u16, out: &mut String| {
        while *p < end {
            let c = peek(*p);
            *p += 1;
            out.push((c & 0x7F) as char);
            if c & 0x80 != 0 {
                break;
            }
        }
    };
    // Raw text up to `stop` (or the line's end); quotes keep `stop` inside them.
    let raw = |p: &mut u16, out: &mut String, stop: Option<u8>| {
        let mut quoted = false;
        while *p < end {
            let c = peek(*p);
            if c == 0 || (!quoted && Some(c) == stop) {
                break;
            }
            quoted ^= c == b'"';
            out.push(printable(c));
            *p += 1;
        }
    };
    while p < end {
        let token = peek(p);
        p += 1;
        match token {
            0x00 => break,
            // A colon; LIST leaves it out before ELSE and a ' comment.
            0x01 => {
                if !matches!(peek(p), 0x97 | 0xC0) {
                    out.push(':');
                }
            }
            // A variable: its type, an offset BASIC uses, its name.
            0x02..=0x0D => {
                p += 2;
                name(&mut p, out);
                match token {
                    0x02 => out.push('%'),
                    0x03 => out.push('$'),
                    0x04 => out.push('!'),
                    _ => {}
                }
            }
            0x0E..=0x18 => *out += &(token - 0x0E).to_string(),
            0x19 => {
                *out += &peek(p).to_string();
                p += 1;
            }
            0x1A | 0x1E => {
                *out += &word(p).to_string();
                p += 2;
            }
            0x1B => {
                *out += &format!("&X{:b}", word(p));
                p += 2;
            }
            0x1C => {
                *out += &format!("&{:X}", word(p));
                p += 2;
            }
            // A line number BASIC turned into the line's address: the number is 3 bytes on.
            0x1D => {
                *out += &word(word(p).wrapping_add(3)).to_string();
                p += 2;
            }
            0x1F => {
                let bytes: Vec<u8> = (0..5).map(|i| peek(p.wrapping_add(i))).collect();
                *out += &float(&bytes);
                p += 5;
            }
            b'"' => {
                out.push('"');
                raw(&mut p, out, Some(b'"'));
                if p < end && peek(p) == b'"' {
                    out.push('"');
                    p += 1;
                }
            }
            // An RSX: |, an offset, its name.
            0x7C => {
                out.push('|');
                p += 1;
                name(&mut p, out);
            }
            0x20..=0x7E => out.push(token as char),
            0xFF => {
                let function = peek(p);
                p += 1;
                match keywords.functions.get(function as usize).and_then(Option::as_ref) {
                    Some(name) => *out += name,
                    None => *out += &format!("{{&FF{function:02X}}}"),
                }
            }
            0x80..=0xFE => {
                match &keywords.commands[token as usize - 0x80] {
                    Some(name) => *out += name,
                    None => *out += &format!("{{&{token:02X}}}"),
                }
                match token {
                    // REM and ': the rest of the line is text.
                    0xC5 | 0xC0 => raw(&mut p, out, None),
                    // DATA: text up to the next statement.
                    0x8C => raw(&mut p, out, Some(0x01)),
                    _ => {}
                }
            }
            _ => *out += &format!("{{&{token:02X}}}"),
        }
    }
}

fn printable(c: u8) -> char {
    if (0x20..0x7F).contains(&c) { c as char } else { '·' }
}

/// A 5-byte BASIC number: 4 bytes of mantissa (low first, bit 7 of the last the sign, the top bit
/// 1 implied), then the exponent biased by 128; exponent 0 is zero.
fn float(bytes: &[u8]) -> String {
    if bytes[4] == 0 {
        return "0".into();
    }
    let mantissa = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3] | 0x80]) as f64 / 4_294_967_296.0;
    let value = mantissa * 2f64.powi(bytes[4] as i32 - 128);
    let value = if bytes[3] & 0x80 != 0 { -value } else { value };
    // BASIC shows 9 significant digits.
    let rounded: f64 = format!("{value:.8e}").parse().unwrap_or(value);
    rounded.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_come_from_the_rom() {
        let keywords = Keywords::from_rom(crate::BASIC_ROM).unwrap();
        let command = |t: usize| keywords.commands[t - 0x80].clone().unwrap();
        assert_eq!(command(0xBF), "PRINT");
        assert_eq!(command(0xDA), "ZONE");
        assert_eq!(command(0xFC), "OR");
        assert_eq!(keywords.functions[0x12].as_deref(), Some("PEEK"));
        assert_eq!(keywords.functions[0x44].as_deref(), Some("PI"));
    }

    #[test]
    fn numbers_read_as_basic_writes_them() {
        assert_eq!(float(&[0, 0, 0, 0, 0x81]), "1");
        assert_eq!(float(&[0, 0, 0, 0x60, 0x82]), "3.5");
        assert_eq!(float(&[0, 0, 0, 0x80, 0x81]), "-1");
    }
}
