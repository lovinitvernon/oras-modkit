//! LZ11 (type 0x11) compression, used by some GARC files.

use crate::error::{Error, Result};

pub fn is_lz11(b: &[u8]) -> bool {
    b.len() >= 4 && b[0] == 0x11
}

pub fn decompress(b: &[u8]) -> Result<Vec<u8>> {
    let bad = || Error::format("LZ11", "truncated or corrupt data");
    if !is_lz11(b) {
        return Err(Error::format("LZ11", "no 0x11 header"));
    }
    let mut size = (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 8) as usize;
    let mut p = 4;
    if size == 0 {
        size = u32::from_le_bytes(b.get(4..8).ok_or_else(bad)?.try_into().unwrap()) as usize;
        p = 8;
    }
    let mut out = Vec::with_capacity(size);
    while out.len() < size {
        let flags = *b.get(p).ok_or_else(bad)?;
        p += 1;
        for bit in (0..8).rev() {
            if out.len() >= size {
                break;
            }
            if flags & (1 << bit) == 0 {
                out.push(*b.get(p).ok_or_else(bad)?);
                p += 1;
                continue;
            }
            let b0 = *b.get(p).ok_or_else(bad)? as usize;
            let (len, disp);
            match b0 >> 4 {
                0 => {
                    let b1 = *b.get(p + 1).ok_or_else(bad)? as usize;
                    let b2 = *b.get(p + 2).ok_or_else(bad)? as usize;
                    len = ((b0 & 0xF) << 4 | b1 >> 4) + 0x11;
                    disp = ((b1 & 0xF) << 8 | b2) + 1;
                    p += 3;
                }
                1 => {
                    let b1 = *b.get(p + 1).ok_or_else(bad)? as usize;
                    let b2 = *b.get(p + 2).ok_or_else(bad)? as usize;
                    let b3 = *b.get(p + 3).ok_or_else(bad)? as usize;
                    len = ((b0 & 0xF) << 12 | b1 << 4 | b2 >> 4) + 0x111;
                    disp = ((b2 & 0xF) << 8 | b3) + 1;
                    p += 4;
                }
                n => {
                    let b1 = *b.get(p + 1).ok_or_else(bad)? as usize;
                    len = n + 1;
                    disp = ((b0 & 0xF) << 8 | b1) + 1;
                    p += 2;
                }
            }
            if disp > out.len() {
                return Err(bad());
            }
            for _ in 0..len {
                out.push(out[out.len() - disp]);
            }
        }
    }
    out.truncate(size);
    Ok(out)
}

/// Greedy LZ11 compressor. Its output differs from the game's tools but decompresses to the
/// same bytes; it is used only for files a mod changed.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + 8);
    let n = data.len();
    if n > 0 && n < 0x100_0000 {
        out.extend_from_slice(&((n as u32) << 8 | 0x11).to_le_bytes());
    } else {
        out.extend_from_slice(&0x11u32.to_le_bytes());
        out.extend_from_slice(&(n as u32).to_le_bytes());
    }
    let mut p = 0;
    while p < n {
        let flag_pos = out.len();
        out.push(0);
        let mut flags = 0u8;
        for bit in (0..8).rev() {
            if p >= n {
                break;
            }
            let (mut best_len, mut best_disp) = (0usize, 0usize);
            let start = p.saturating_sub(0x1000);
            for s in (start..p).rev() {
                let mut l = 0;
                while p + l < n && l < 0x10110 && data[s + l] == data[p + l] {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_disp = p - s;
                    if l >= 0x10110 {
                        break;
                    }
                }
            }
            if best_len >= 3 {
                flags |= 1 << bit;
                let d = best_disp - 1;
                if best_len <= 0x10 {
                    out.push((((best_len - 1) << 4) | (d >> 8)) as u8);
                    out.push(d as u8);
                } else if best_len <= 0x110 {
                    let l = best_len - 0x11;
                    out.push((l >> 4) as u8);
                    out.push((((l & 0xF) << 4) | (d >> 8)) as u8);
                    out.push(d as u8);
                } else {
                    let l = best_len - 0x111;
                    out.push((0x10 | (l >> 12)) as u8);
                    out.push((l >> 4) as u8);
                    out.push((((l & 0xF) << 4) | (d >> 8)) as u8);
                    out.push(d as u8);
                }
                p += best_len;
            } else {
                out.push(data[p]);
                p += 1;
            }
        }
        out[flag_pos] = flags;
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lz11_round_trip() {
        let mut data = Vec::new();
        for i in 0..5000u32 {
            data.extend_from_slice(&(i % 37).to_le_bytes());
            data.push((i * 7) as u8);
        }
        data.extend(std::iter::repeat(9).take(0x3000));
        assert_eq!(decompress(&compress(&data)).unwrap(), data);
        assert_eq!(decompress(&compress(b"")).unwrap(), b"");
    }
}
