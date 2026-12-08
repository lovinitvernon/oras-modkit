//! GARC archives (the `a/x/y/z` files of the RomFS), versions 4 and 6.
//!
//! Layout: `CRAG` header, `OTAF` (offset of each entry's FATB record), `BTAF` (per entry a
//! bit vector of the sub-files present and, for each, start/end/length in the data), `BMIF`
//! and the data. Every file is padded to the archive's alignment.

use crate::error::{u16_at, u32_at, Error, Result};

/// One entry of a GARC: usually one file, sometimes several sub-files (bit `i` of `vector`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarcEntry {
    pub vector: u32,
    pub files: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Garc {
    pub version: u16,
    /// Data alignment of each file (version 6 stores it; version 4 uses 4).
    pub align: u32,
    /// Byte used to pad files to the alignment.
    pub pad_byte: u8,
    pub entries: Vec<GarcEntry>,
}

const V4: u16 = 0x0400;
const V6: u16 = 0x0600;

impl Garc {
    pub fn parse(b: &[u8]) -> Result<Self> {
        let bad = |r: &str| Error::format("GARC", r.to_string());
        if b.get(0..4) != Some(b"CRAG") {
            return Err(bad("no CRAG magic"));
        }
        let hsize = u32_at(b, 4).ok_or_else(|| bad("truncated"))? as usize;
        let version = u16_at(b, 0xA).unwrap();
        if version != V4 && version != V6 {
            return Err(bad(&format!("unsupported version 0x{version:04X}")));
        }
        let data_off = u32_at(b, 0x10).unwrap() as usize;
        let align = if version == V6 { u32_at(b, 0x20).ok_or_else(|| bad("truncated"))? } else { 4 };
        let fato = hsize;
        if b.get(fato..fato + 4) != Some(b"OTAF") {
            return Err(bad("no OTAF"));
        }
        let fato_size = u32_at(b, fato + 4).unwrap() as usize;
        let count = u16_at(b, fato + 8).unwrap() as usize;
        let fatb = fato + fato_size;
        if b.get(fatb..fatb + 4) != Some(b"BTAF") {
            return Err(bad("no BTAF"));
        }
        let mut entries = Vec::with_capacity(count);
        let mut pad_byte = None;
        for i in 0..count {
            let rec = fatb + 0xC + u32_at(b, fato + 0xC + i * 4).ok_or_else(|| bad("truncated OTAF"))? as usize;
            let vector = u32_at(b, rec).ok_or_else(|| bad("truncated BTAF"))?;
            let mut files = Vec::new();
            let mut p = rec + 4;
            for bit in 0..32 {
                if vector & (1 << bit) == 0 {
                    continue;
                }
                let start = u32_at(b, p).ok_or_else(|| bad("truncated BTAF"))? as usize;
                let end = u32_at(b, p + 4).unwrap() as usize;
                let len = u32_at(b, p + 8).unwrap() as usize;
                p += 12;
                let s = data_off + start;
                let file = b.get(s..s + len).ok_or_else(|| bad("file outside the archive"))?;
                if pad_byte.is_none() && end > start + len {
                    pad_byte = b.get(s + len).copied();
                }
                files.push(file.to_vec());
            }
            entries.push(GarcEntry { vector, files });
        }
        Ok(Garc { version, align, pad_byte: pad_byte.unwrap_or(0xFF), entries })
    }

    /// The first sub-file of entry `i` (most GARCs have exactly one per entry).
    pub fn file(&self, i: usize) -> Option<&[u8]> {
        self.entries.get(i)?.files.first().map(Vec::as_slice)
    }

    pub fn set_file(&mut self, i: usize, data: Vec<u8>) {
        let e = &mut self.entries[i];
        if e.files.is_empty() {
            e.vector = 1;
            e.files.push(data);
        } else {
            e.files[0] = data;
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let hsize: usize = if self.version == V6 { 0x24 } else { 0x1C };
        let count = self.entries.len();
        let fato_size = 0xC + count * 4;
        let fatb_body: usize = self.entries.iter().map(|e| 4 + 12 * e.files.len()).sum();
        let fatb_size = 0xC + fatb_body;
        let data_off = hsize + fato_size + fatb_size + 0xC;
        let align = self.align.max(1) as usize;
        let padded = |n: usize| (n + align - 1) / align * align;

        let mut out = Vec::new();
        out.extend_from_slice(b"CRAG");
        put32(&mut out, hsize as u32);
        put16(&mut out, 0xFEFF);
        put16(&mut out, self.version);
        put32(&mut out, 4);
        put32(&mut out, data_off as u32);
        put32(&mut out, 0); // total size, set below
        let (mut largest, mut largest_padded) = (0usize, 0usize);
        for f in self.entries.iter().flat_map(|e| &e.files) {
            if f.len() > largest {
                largest = f.len();
                largest_padded = padded(f.len());
            }
        }
        if self.version == V6 {
            put32(&mut out, largest_padded as u32);
            put32(&mut out, largest as u32);
            put32(&mut out, self.align);
        } else {
            put32(&mut out, largest as u32);
        }

        out.extend_from_slice(b"OTAF");
        put32(&mut out, fato_size as u32);
        put16(&mut out, count as u16);
        put16(&mut out, 0xFFFF);
        let mut rec = 0usize;
        for e in &self.entries {
            put32(&mut out, rec as u32);
            rec += 4 + 12 * e.files.len();
        }

        out.extend_from_slice(b"BTAF");
        put32(&mut out, fatb_size as u32);
        put32(&mut out, count as u32);
        let mut pos = 0usize;
        for e in &self.entries {
            put32(&mut out, e.vector);
            for f in &e.files {
                put32(&mut out, pos as u32);
                put32(&mut out, (pos + padded(f.len())) as u32);
                put32(&mut out, f.len() as u32);
                pos += padded(f.len());
            }
        }

        out.extend_from_slice(b"BMIF");
        put32(&mut out, 0xC);
        put32(&mut out, pos as u32);
        for f in self.entries.iter().flat_map(|e| &e.files) {
            out.extend_from_slice(f);
            out.resize(out.len() + padded(f.len()) - f.len(), self.pad_byte);
        }
        let total = out.len() as u32;
        out[0x14..0x18].copy_from_slice(&total.to_le_bytes());
        out
    }
}

/// A "mini" pack (`WD`, `BM`, ...): two-letter id, count, offsets, files padded to 4 with zero.
pub fn unpack_mini(b: &[u8], ident: &[u8; 2]) -> Result<Vec<Vec<u8>>> {
    if b.get(0..2) != Some(&ident[..]) {
        return Err(Error::format("mini pack", format!("expected {:?}", std::str::from_utf8(ident).unwrap_or("?"))));
    }
    let count = u16_at(b, 2).unwrap() as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let s = u32_at(b, 4 + i * 4).ok_or_else(|| Error::format("mini pack", "truncated"))? as usize;
        let e = u32_at(b, 8 + i * 4).ok_or_else(|| Error::format("mini pack", "truncated"))? as usize;
        out.push(b.get(s..e).ok_or_else(|| Error::format("mini pack", "file outside pack"))?.to_vec());
    }
    Ok(out)
}

/// Pack files as `unpack_mini` reads them. Each file keeps the length it was read with (its
/// padding included), so an unchanged pack is written back byte for byte.
pub fn pack_mini(files: &[Vec<u8>], ident: &[u8; 2]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(ident);
    put16(&mut out, files.len() as u16);
    let mut pos = 4 + 4 * (files.len() + 1);
    for f in files {
        put32(&mut out, pos as u32);
        pos += (f.len() + 3) / 4 * 4;
    }
    put32(&mut out, pos as u32);
    for f in files {
        out.extend_from_slice(f);
        out.resize(out.len() + (f.len() + 3) / 4 * 4 - f.len(), 0);
    }
    out
}

pub(crate) fn put16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

pub(crate) fn put32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(version: u16) -> Garc {
        Garc {
            version,
            align: 4,
            pad_byte: 0xFF,
            entries: vec![
                GarcEntry { vector: 1, files: vec![vec![1, 2, 3]] },
                GarcEntry { vector: 0b101, files: vec![vec![4; 8], vec![5; 5]] },
                GarcEntry { vector: 1, files: vec![vec![]] },
            ],
        }
    }

    #[test]
    fn garc_round_trip_v6_and_v4() {
        for v in [V6, V4] {
            let g = sample(v);
            let bytes = g.write();
            let back = Garc::parse(&bytes).unwrap();
            assert_eq!(back, g);
            assert_eq!(back.write(), bytes);
        }
    }

    #[test]
    fn mini_round_trip() {
        let files = vec![vec![1u8; 0x22], vec![2u8; 0x24]];
        let packed = pack_mini(&files, b"WD");
        let back = unpack_mini(&packed, b"WD").unwrap();
        assert_eq!(back[1], files[1]);
        assert_eq!(pack_mini(&back, b"WD"), packed);
    }
}
