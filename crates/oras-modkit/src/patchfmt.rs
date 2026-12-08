//! BPS (apply) and IPS (write) patch formats, and CRC-32.

use crate::error::{Error, Result};

pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = !0u32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// Apply a BPS patch to `source`. The source, target and patch CRC-32s are checked.
pub fn bps_apply(patch: &[u8], source: &[u8]) -> Result<Vec<u8>> {
    let bad = |r: &str| Error::format("BPS", r.to_string());
    if patch.len() < 4 + 12 || &patch[..4] != b"BPS1" {
        return Err(bad("not a BPS1 patch"));
    }
    let body_end = patch.len() - 12;
    let crc = |o: usize| u32::from_le_bytes(patch[o..o + 4].try_into().unwrap());
    let (src_crc, dst_crc, patch_crc) = (crc(body_end), crc(body_end + 4), crc(body_end + 8));
    if crc32(&patch[..patch.len() - 4]) != patch_crc {
        return Err(bad("the patch is damaged (CRC mismatch)"));
    }
    if crc32(source) != src_crc {
        return Err(bad("made for a different original file (source CRC mismatch)"));
    }
    let mut p = 4;
    let num = |p: &mut usize| -> Result<u64> {
        let (mut data, mut shift) = (0u64, 1u64);
        loop {
            let x = *patch.get(*p).ok_or_else(|| bad("truncated"))? as u64;
            *p += 1;
            data += (x & 0x7F) * shift;
            if x & 0x80 != 0 {
                return Ok(data);
            }
            shift <<= 7;
            data += shift;
        }
    };
    let src_size = num(&mut p)? as usize;
    let dst_size = num(&mut p)? as usize;
    let meta = num(&mut p)? as usize;
    p += meta;
    if src_size != source.len() {
        return Err(bad("source size differs"));
    }
    let mut out = Vec::with_capacity(dst_size);
    let (mut src_rel, mut dst_rel) = (0i64, 0i64);
    while p < body_end {
        let d = num(&mut p)?;
        let (cmd, len) = (d & 3, (d >> 2) as usize + 1);
        match cmd {
            0 => {
                let s = out.len();
                out.extend_from_slice(source.get(s..s + len).ok_or_else(|| bad("SourceRead past the end"))?);
            }
            1 => {
                out.extend_from_slice(patch.get(p..p + len).ok_or_else(|| bad("TargetRead past the end"))?);
                p += len;
            }
            2 | 3 => {
                let o = num(&mut p)?;
                let delta = (o >> 1) as i64 * if o & 1 != 0 { -1 } else { 1 };
                if cmd == 2 {
                    src_rel += delta;
                    let s = usize::try_from(src_rel).map_err(|_| bad("bad SourceCopy"))?;
                    out.extend_from_slice(source.get(s..s + len).ok_or_else(|| bad("SourceCopy past the end"))?);
                    src_rel += len as i64;
                } else {
                    dst_rel += delta;
                    for _ in 0..len {
                        let s = usize::try_from(dst_rel).map_err(|_| bad("bad TargetCopy"))?;
                        let b = *out.get(s).ok_or_else(|| bad("TargetCopy past the end"))?;
                        out.push(b);
                        dst_rel += 1;
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    if out.len() != dst_size || crc32(&out) != dst_crc {
        return Err(bad("the result does not match the patch's target CRC"));
    }
    Ok(out)
}

/// Write an IPS patch from (offset, bytes) records. Records may not reach 16 MiB; one
/// starting at 0x454F46 ("EOF") is moved back a byte by repeating the byte before it.
pub fn ips_write(records: &[(u32, Vec<u8>)], original: &[u8]) -> Result<Vec<u8>> {
    let mut out = b"PATCH".to_vec();
    for (off, data) in records {
        let (mut off, mut data) = (*off, data.clone());
        if off == 0x454F46 {
            data.insert(0, original[off as usize - 1]);
            off -= 1;
        }
        if off as u64 + data.len() as u64 > 0xFF_FFFF {
            return Err(Error::format("IPS", format!("offset 0x{off:X} is past 16 MiB")));
        }
        for chunk in data.chunks(0xFFFF) {
            out.extend_from_slice(&off.to_be_bytes()[1..]);
            out.extend_from_slice(&(chunk.len() as u16).to_be_bytes());
            out.extend_from_slice(chunk);
            off += chunk.len() as u32;
        }
    }
    out.extend_from_slice(b"EOF");
    Ok(out)
}

#[cfg(test)]
pub(crate) fn bps_make_simple(source: &[u8], target: &[u8]) -> Vec<u8> {
    // a valid BPS that writes the whole target with one TargetRead (for tests)
    fn num(v: &mut Vec<u8>, mut x: u64) {
        loop {
            let b = (x & 0x7F) as u8;
            x >>= 7;
            if x == 0 {
                v.push(0x80 | b);
                return;
            }
            v.push(b);
            x -= 1;
        }
    }
    let mut p = b"BPS1".to_vec();
    num(&mut p, source.len() as u64);
    num(&mut p, target.len() as u64);
    num(&mut p, 0);
    if !target.is_empty() {
        num(&mut p, ((target.len() as u64 - 1) << 2) | 1);
        p.extend_from_slice(target);
    }
    p.extend_from_slice(&crc32(source).to_le_bytes());
    p.extend_from_slice(&crc32(target).to_le_bytes());
    let c = crc32(&p);
    p.extend_from_slice(&c.to_le_bytes());
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn bps_apply_and_checks() {
        let src = b"hello world".to_vec();
        let dst = b"hello modded world".to_vec();
        let p = bps_make_simple(&src, &dst);
        assert_eq!(bps_apply(&p, &src).unwrap(), dst);
        assert!(bps_apply(&p, b"other file!").is_err());
    }

    #[test]
    fn ips_records() {
        let ips = ips_write(&[(0x068F48, vec![1, 0, 0xA0, 0xE3])], &[]).unwrap();
        assert_eq!(&ips[..5], b"PATCH");
        assert_eq!(&ips[5..10], &[0x06, 0x8F, 0x48, 0, 4]);
        assert_eq!(&ips[ips.len() - 3..], b"EOF");
    }
}
