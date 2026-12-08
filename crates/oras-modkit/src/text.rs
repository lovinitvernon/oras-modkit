//! Game text files (the files of the `gametext` and `storytext` GARCs).
//!
//! A file holds one section of lines. Each line is UTF-16 XOR-encrypted with a key that
//! starts at 0x7C89 + 0x2983 * line and rotates left by 3 per character. Lines end with 0x0000;
//! a line may carry two bytes of padding after it.
//!
//! As text, a line is written with these escapes: `\n` (0x000A), `\r` (0x000D), `\c` (0x000C),
//! `\\`, `\[`, and `[VAR XXXX(YYYY,ZZZZ)]` for a variable (0x0010, count, code, arguments, hex).
//! Other control characters are written `[RAW XXXX]`.

use crate::error::{u16_at, u32_at, Error, Result};

const KEY_BASE: u16 = 0x7C89;
const KEY_ADVANCE: u16 = 0x2983;

/// One line: its decrypted UTF-16 units (terminator included), the flags word of its table
/// entry, and the raw bytes that follow it up to the next line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub units: Vec<u16>,
    /// Encrypted units counted in the line's length after the terminator (usually none).
    pub after: Vec<u8>,
    /// The u16 after the length in the line table.
    pub flags: u16,
    /// Bytes between the end of the line and the next one (alignment), as read.
    pub padding: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    pub lines: Vec<Line>,
    /// Bytes after the last line inside the section (kept as read).
    pub trailer: Vec<u8>,
}

fn crypt(units: &mut [u16], mut key: u16) {
    for u in units {
        *u ^= key;
        key = key.rotate_left(3);
    }
}

fn line_key(i: usize) -> u16 {
    KEY_BASE.wrapping_add(KEY_ADVANCE.wrapping_mul(i as u16))
}

impl TextFile {
    pub fn parse(b: &[u8]) -> Result<Self> {
        let bad = |r: &str| Error::format("text file", r.to_string());
        if b.len() < 0x14 {
            return Err(bad("truncated"));
        }
        let sections = u16_at(b, 0).unwrap();
        let count = u16_at(b, 2).unwrap() as usize;
        let total = u32_at(b, 4).unwrap() as usize;
        let key0 = u32_at(b, 8).unwrap();
        let sdo = u32_at(b, 0xC).unwrap() as usize;
        if sections != 1 || key0 != 0 || sdo.checked_add(total) != Some(b.len()) || u32_at(b, sdo) != Some(total as u32) {
            return Err(bad("unexpected header"));
        }
        let mut table = Vec::with_capacity(count);
        for i in 0..count {
            let off = sdo + u32_at(b, sdo + 4 + i * 8).ok_or_else(|| bad("truncated line table"))? as usize;
            let len = u16_at(b, sdo + 8 + i * 8).ok_or_else(|| bad("truncated line table"))? as usize;
            let flags = u16_at(b, sdo + 10 + i * 8).unwrap();
            table.push((off, len, flags));
        }
        // lines must follow each other in order for the file to be rebuilt as it was
        let mut expect = sdo + 4 + 8 * count;
        for &(off, len, _) in &table {
            if off < expect {
                return Err(bad("lines overlap or are out of order"));
            }
            expect = off + len * 2;
        }
        let mut lines = Vec::with_capacity(count);
        for (i, &(off, len, flags)) in table.iter().enumerate() {
            let raw = b.get(off..off + len * 2).ok_or_else(|| bad("line outside the file"))?;
            let mut units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            crypt(&mut units, line_key(i));
            let term = terminator(&units);
            let after = raw[term * 2..].to_vec();
            units.truncate(term);
            let next = table.get(i + 1).map(|t| t.0).unwrap_or(off + len * 2);
            let padding = b[off + len * 2..next].to_vec();
            lines.push(Line { units, after, flags, padding });
        }
        let end = table.last().map(|&(o, l, _)| o + l * 2).unwrap_or(sdo + 4);
        let trailer = b.get(end..).unwrap_or_default().to_vec();
        if count > 0 && sdo + 4 + 8 * count != table[0].0 {
            return Err(bad("gap before the first line"));
        }
        Ok(TextFile { lines, trailer })
    }

    pub fn write(&self) -> Vec<u8> {
        let count = self.lines.len();
        let mut body = Vec::new();
        let mut table = Vec::new();
        let mut pos = 4 + 8 * count;
        for (i, line) in self.lines.iter().enumerate() {
            let mut units = line.units.clone();
            crypt(&mut units, line_key(i));
            let mut raw: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
            raw.extend_from_slice(&line.after);
            table.extend_from_slice(&(pos as u32).to_le_bytes());
            table.extend_from_slice(&((raw.len() / 2) as u16).to_le_bytes());
            table.extend_from_slice(&line.flags.to_le_bytes());
            raw.extend_from_slice(&line.padding);
            pos += raw.len();
            body.extend_from_slice(&raw);
        }
        let section_len = 4 + table.len() + body.len() + self.trailer.len();
        let mut out = Vec::with_capacity(0x10 + section_len);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(count as u16).to_le_bytes());
        out.extend_from_slice(&(section_len as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0x10u32.to_le_bytes());
        out.extend_from_slice(&(section_len as u32).to_le_bytes());
        out.extend_from_slice(&table);
        out.extend_from_slice(&body);
        out.extend_from_slice(&self.trailer);
        out
    }

    pub fn get(&self, i: usize) -> Option<String> {
        self.lines.get(i).map(|l| units_to_string(&l.units))
    }

    /// Replace line `i` with `text` (escapes as in the module doc). The line keeps its flags;
    /// as in the game's files, the next line starts on a multiple of 4 bytes.
    pub fn set(&mut self, i: usize, text: &str) -> Result<()> {
        let units = string_to_units(text)?;
        let n = self.lines.len();
        let line = self
            .lines
            .get_mut(i)
            .ok_or_else(|| Error::format("text file", format!("no line {i} (the file has {n})")))?;
        let padding = if units.len() % 2 == 1 { vec![0, 0] } else { Vec::new() };
        *line = Line { units, after: Vec::new(), flags: line.flags, padding };
        Ok(())
    }
}

/// Units up to and with the terminator, skipping variable arguments (which may be 0).
fn terminator(units: &[u16]) -> usize {
    let mut i = 0;
    while i < units.len() {
        match units[i] {
            0 => return i + 1,
            0x10 => i += 2 + *units.get(i + 1).unwrap_or(&0) as usize,
            _ => i += 1,
        }
    }
    units.len()
}

pub fn units_to_string(units: &[u16]) -> String {
    let mut s = String::new();
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        i += 1;
        match u {
            0 => break,
            0x10 => {
                let n = *units.get(i).unwrap_or(&0) as usize;
                let args = &units[(i + 1).min(units.len())..(i + 1 + n).min(units.len())];
                i += 1 + n;
                let (code, rest) = args.split_first().map(|(c, r)| (*c, r)).unwrap_or((0, &[]));
                s.push_str(&format!("[VAR {code:04X}"));
                if !rest.is_empty() {
                    let a: Vec<String> = rest.iter().map(|x| format!("{x:04X}")).collect();
                    s.push_str(&format!("({})", a.join(",")));
                }
                s.push(']');
            }
            0x0A => s.push_str("\\n"),
            0x0D => s.push_str("\\r"),
            0x0C => s.push_str("\\c"),
            0x5C => s.push_str("\\\\"),
            0x5B => s.push_str("\\["),
            _ => match char::from_u32(u as u32) {
                Some(c) if !c.is_control() && !(0xE000..0xF900).contains(&u) => s.push(c),
                _ => s.push_str(&format!("[RAW {u:04X}]")),
            },
        }
    }
    s
}

pub fn string_to_units(s: &str) -> Result<Vec<u16>> {
    let bad = |r: String| Error::format("text", r);
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '\\' => {
                let e = chars.get(i).copied().ok_or_else(|| bad(format!("'{s}' ends with \\")))?;
                i += 1;
                out.push(match e {
                    'n' => 0x0A,
                    'r' => 0x0D,
                    'c' => 0x0C,
                    '\\' => 0x5C,
                    '[' => 0x5B,
                    _ => return Err(bad(format!("unknown escape \\{e} in '{s}'"))),
                });
            }
            '[' => {
                let close = chars[i..].iter().position(|&c| c == ']').ok_or_else(|| bad(format!("unclosed [ in '{s}'")))?;
                let inner: String = chars[i..i + close].iter().collect();
                i += close + 1;
                let hex = |t: &str| u16::from_str_radix(t.trim(), 16).map_err(|_| bad(format!("bad hex '{t}' in [{inner}]")));
                if let Some(rest) = inner.strip_prefix("VAR ") {
                    let (code, args) = match rest.split_once('(') {
                        Some((c, a)) => (c, a.trim_end_matches(')')),
                        None => (rest, ""),
                    };
                    let mut v = vec![hex(code)?];
                    for a in args.split(',').filter(|a| !a.trim().is_empty()) {
                        v.push(hex(a)?);
                    }
                    out.push(0x10);
                    out.push(v.len() as u16);
                    out.extend(v);
                } else if let Some(rest) = inner.strip_prefix("RAW ") {
                    out.push(hex(rest)?);
                } else {
                    return Err(bad(format!("unknown [{inner}] in '{s}' (write \\[ for a bracket)")));
                }
            }
            _ => {
                let mut buf = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut buf));
            }
        }
    }
    out.push(0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip_and_edit() {
        let mut t = TextFile {
            lines: vec![
                Line { units: string_to_units("Torchic").unwrap(), after: vec![], flags: 4, padding: vec![] },
                Line { units: string_to_units("Hi [VAR 0100(0001)]!\\nBye").unwrap(), after: vec![], flags: 0, padding: vec![0, 0] },
            ],
            trailer: vec![],
        };
        let bytes = t.write();
        let back = TextFile::parse(&bytes).unwrap();
        assert_eq!(back.write(), bytes);
        assert_eq!(back.lines[1].flags, 0);
        assert_eq!(back.lines[0].flags, 4);
        assert_eq!(back.get(1).unwrap(), "Hi [VAR 0100(0001)]!\\nBye");
        t.set(0, "Pyro").unwrap();
        assert_eq!(TextFile::parse(&t.write()).unwrap().get(0).unwrap(), "Pyro");
    }

    #[test]
    fn escapes_round_trip() {
        for s in ["a\\\\b", "\\[x]", "[RAW E07F]", "é ♂"] {
            assert_eq!(units_to_string(&string_to_units(s).unwrap()), s);
        }
    }
}
