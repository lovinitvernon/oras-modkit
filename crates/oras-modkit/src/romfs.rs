//! Read the whole RomFS tree of a decrypted .3ds/.cci/.cia/.cxi, file by file, on demand.
//!
//! eonrs-loader extracts code.bin, the ExHeader and the root `*.cro` modules; mods also need
//! the GARC archives under `a/`, so this walks every directory of IVFC level 3 and keeps
//! (offset, size) per path. Nothing is read until a file is asked for.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::{u32_at, u64_at, Error, Result};

const MEDIA_UNIT: u64 = 0x200;

/// One file of a RomFS: its offset in the container and its size.
#[derive(Debug, Clone, Copy)]
pub struct RomfsFile {
    pub offset: u64,
    pub size: u64,
}

/// The RomFS of one container, indexed by path (`a/1/9/5`, `DllBattle.cro`).
#[derive(Debug)]
pub struct RomfsIndex {
    pub container: PathBuf,
    pub files: BTreeMap<String, RomfsFile>,
    file: Mutex<File>,
}

impl RomfsIndex {
    pub fn open(container: &Path) -> Result<Self> {
        let name = container.display().to_string();
        let mut f = File::open(container).map_err(|e| Error::io(&name, e))?;
        let ncch = locate_ncch(&mut f, &name)?;
        let mut hdr = [0u8; 0x200];
        read_at(&mut f, ncch, &mut hdr, &name)?;
        if &hdr[0x100..0x104] != b"NCCH" {
            return Err(Error::format(&name, "no NCCH partition"));
        }
        if hdr[0x18F] & 0x04 == 0 {
            return Err(Error::format(&name, "the NCCH is encrypted; decrypt your dump with GodMode9 first"));
        }
        let romfs_off = u32_at(&hdr, 0x1B0).unwrap() as u64 * MEDIA_UNIT;
        let romfs_size = u32_at(&hdr, 0x1B4).unwrap() as u64 * MEDIA_UNIT;
        let mut files = BTreeMap::new();
        if romfs_size > 0 {
            walk_romfs(&mut f, ncch + romfs_off, &name, &mut files)?;
        }
        Ok(Self { container: container.to_path_buf(), files, file: Mutex::new(f) })
    }

    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let Some(entry) = self.files.get(path) else { return Ok(None) };
        let mut buf = vec![0u8; entry.size as usize];
        let mut f = self.file.lock().unwrap();
        read_at(&mut f, entry.offset, &mut buf, &self.container.display().to_string())?;
        Ok(Some(buf))
    }
}

fn locate_ncch(f: &mut File, name: &str) -> Result<u64> {
    let mut magic = [0u8; 4];
    read_at(f, 0x100, &mut magic, name)?;
    if &magic == b"NCSD" {
        let mut part0 = [0u8; 8];
        read_at(f, 0x120, &mut part0, name)?;
        return Ok(u32_at(&part0, 0).unwrap() as u64 * MEDIA_UNIT);
    }
    if &magic == b"NCCH" {
        return Ok(0);
    }
    let mut hdr = [0u8; 0x20];
    read_at(f, 0, &mut hdr, name)?;
    let header_size = u32_at(&hdr, 0).unwrap() as u64;
    let cert = u32_at(&hdr, 8).unwrap() as u64;
    let ticket = u32_at(&hdr, 12).unwrap() as u64;
    let tmd = u32_at(&hdr, 16).unwrap() as u64;
    if header_size == 0x2020 && tmd > 0 {
        let a = |v: u64| (v + 63) & !63;
        return Ok(a(header_size) + a(cert) + a(ticket) + a(tmd));
    }
    Err(Error::format(name, "not a decrypted .3ds/.cci, .cia or .cxi"))
}

fn walk_romfs(f: &mut File, romfs: u64, name: &str, out: &mut BTreeMap<String, RomfsFile>) -> Result<()> {
    let mut ivfc = [0u8; 0x60];
    read_at(f, romfs, &mut ivfc, name)?;
    if &ivfc[0..4] != b"IVFC" {
        return Err(Error::format(name, "RomFS has no IVFC header"));
    }
    let master_hash = u32_at(&ivfc, 0x08).unwrap() as u64;
    let block = 1u64.checked_shl(u32_at(&ivfc, 0x4C).unwrap()).unwrap_or(0x1000).max(0x1000);
    let l3 = romfs + (0x60 + master_hash + block - 1) / block * block;
    let mut h = [0u8; 0x28];
    read_at(f, l3, &mut h, name)?;
    let rd = |o| u32_at(&h, o).unwrap() as u64;
    let (dir_off, dir_len, file_off, file_len, data_off) = (rd(0x0C), rd(0x10), rd(0x1C), rd(0x20), rd(0x24));
    let mut dirs = vec![0u8; dir_len as usize];
    read_at(f, l3 + dir_off, &mut dirs, name)?;
    let mut fmeta = vec![0u8; file_len as usize];
    read_at(f, l3 + file_off, &mut fmeta, name)?;

    // (directory meta offset, path prefix)
    let mut stack = vec![(0u32, String::new())];
    let mut guard = 0;
    while let Some((d, prefix)) = stack.pop() {
        guard += 1;
        if guard > 1_000_000 {
            return Err(Error::format(name, "RomFS directory tree loops"));
        }
        let d = d as usize;
        let child = u32_at(&dirs, d + 0x08).ok_or_else(|| Error::format(name, "bad RomFS directory"))?;
        let mut file = u32_at(&dirs, d + 0x0C).unwrap();
        while file != u32::MAX {
            let o = file as usize;
            let off = u64_at(&fmeta, o + 0x08).ok_or_else(|| Error::format(name, "bad RomFS file entry"))?;
            let size = u64_at(&fmeta, o + 0x10).unwrap();
            let nlen = u32_at(&fmeta, o + 0x1C).unwrap() as usize;
            let fname = utf16(&fmeta[o + 0x20..o + 0x20 + nlen]);
            out.insert(format!("{prefix}{fname}"), RomfsFile { offset: l3 + data_off + off, size });
            file = u32_at(&fmeta, o + 0x04).unwrap();
        }
        let mut sub = child;
        while sub != u32::MAX {
            let s = sub as usize;
            let nlen = u32_at(&dirs, s + 0x14).unwrap() as usize;
            let dname = utf16(&dirs[s + 0x18..s + 0x18 + nlen]);
            stack.push((sub, format!("{prefix}{dname}/")));
            sub = u32_at(&dirs, s + 0x04).unwrap();
        }
    }
    Ok(())
}

fn utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u)
}

fn read_at(f: &mut File, off: u64, buf: &mut [u8], name: &str) -> Result<()> {
    f.seek(SeekFrom::Start(off)).map_err(|e| Error::io(name, e))?;
    f.read_exact(buf).map_err(|e| Error::io(name, e))
}
