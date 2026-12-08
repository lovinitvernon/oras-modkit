//! The player's own game: a base .3ds/.cci/.cia plus the v1.4 update .cia, or a folder of
//! extracted files (`exefs/code.bin`, `exheader.bin`, `romfs/...`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eonrs_loader::{sha256_hex, AS_V14_CODE_SHA256, OR_V14_CODE_SHA256};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::romfs::RomfsIndex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Game {
    As,
    Or,
}

impl Game {
    pub fn title_id(self) -> u64 {
        match self {
            Game::As => 0x0004_0000_0011_C500,
            Game::Or => 0x0004_0000_0011_C400,
        }
    }

    pub fn code_sha256(self) -> &'static str {
        match self {
            Game::As => AS_V14_CODE_SHA256,
            Game::Or => OR_V14_CODE_SHA256,
        }
    }

    pub fn from_code_sha256(h: &str) -> Option<Game> {
        match h {
            AS_V14_CODE_SHA256 => Some(Game::As),
            OR_V14_CODE_SHA256 => Some(Game::Or),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Game::As => "Alpha Sapphire v1.4",
            Game::Or => "Omega Ruby v1.4",
        }
    }
}

enum Romfs {
    Containers { base: RomfsIndex, update: Option<RomfsIndex> },
    Dir(PathBuf),
}

/// Read-only view of the player's game files.
pub struct GameFiles {
    pub game: Game,
    pub code_bin: Vec<u8>,
    pub exheader: Option<Vec<u8>>,
    romfs: Romfs,
}

impl GameFiles {
    /// Open a base container and the v1.4 update CIA. code.bin and the ExHeader come from
    /// eonrs-loader (update over base); a RomFS file is read from the update if it has it.
    pub fn open_containers(base: &Path, update: &Path) -> Result<Self> {
        let b = eonrs_loader::extract_container(base)?;
        let u = eonrs_loader::extract_container(update)?;
        let code_bin = u.code_bin.or(b.code_bin).ok_or_else(|| Error::format("game", "no code.bin in base or update"))?;
        let exheader = u.exheader_bytes.or(b.exheader_bytes);
        let hash = sha256_hex(&code_bin);
        let game = Game::from_code_sha256(&hash).ok_or_else(|| {
            Error::Other(format!(
                "code.bin SHA-256 {hash} is not Alpha Sapphire or Omega Ruby v1.4: give the decrypted base game and the v1.4 update CIA"
            ))
        })?;
        let base = RomfsIndex::open(base)?;
        let update = RomfsIndex::open(update)?;
        let update = if update.files.is_empty() { None } else { Some(update) };
        Ok(Self { game, code_bin, exheader, romfs: Romfs::Containers { base, update } })
    }

    /// Open an extracted folder: `exefs/code.bin` (v1.4), optional `exheader.bin`, `romfs/`.
    pub fn open_dir(dir: &Path) -> Result<Self> {
        let code_path = dir.join("exefs").join("code.bin");
        let code_bin = std::fs::read(&code_path).map_err(|e| Error::io(code_path.display(), e))?;
        let hash = sha256_hex(&code_bin);
        let game = Game::from_code_sha256(&hash)
            .ok_or_else(|| Error::Other(format!("{}: SHA-256 {hash} is not AS/OR v1.4", code_path.display())))?;
        let exheader = std::fs::read(dir.join("exheader.bin")).ok();
        Ok(Self { game, code_bin, exheader, romfs: Romfs::Dir(dir.join("romfs")) })
    }

    /// Build from parts without checking the code.bin hash (tests, tools that already
    /// verified the dump). `romfs_dir` is a folder laid out like the RomFS.
    pub fn from_parts(game: Game, code_bin: Vec<u8>, exheader: Option<Vec<u8>>, romfs_dir: PathBuf) -> Self {
        Self { game, code_bin, exheader, romfs: Romfs::Dir(romfs_dir) }
    }

    /// Open either form: a folder, or a base container with `update`.
    pub fn open(base: &Path, update: Option<&Path>) -> Result<Self> {
        if base.is_dir() {
            return Self::open_dir(base);
        }
        let update = update.ok_or_else(|| Error::Other("a base container needs the v1.4 update CIA (--update)".into()))?;
        Self::open_containers(base, update)
    }

    /// A RomFS file by path (`a/1/9/5`).
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match &self.romfs {
            Romfs::Containers { base, update } => {
                if let Some(u) = update {
                    if let Some(b) = u.read(path)? {
                        return Ok(Some(b));
                    }
                }
                base.read(path)
            }
            Romfs::Dir(d) => {
                let p = d.join(path);
                match std::fs::read(&p) {
                    Ok(b) => Ok(Some(b)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(Error::io(p.display(), e)),
                }
            }
        }
    }

    pub fn read_required(&self, path: &str) -> Result<Vec<u8>> {
        self.read(path)?.ok_or_else(|| Error::Other(format!("the game has no RomFS file {path}")))
    }

    /// Every RomFS path with its size (update and base merged).
    pub fn list(&self) -> Result<BTreeMap<String, u64>> {
        let mut out = BTreeMap::new();
        match &self.romfs {
            Romfs::Containers { base, update } => {
                for (p, f) in &base.files {
                    out.insert(p.clone(), f.size);
                }
                if let Some(u) = update {
                    for (p, f) in &u.files {
                        out.insert(p.clone(), f.size);
                    }
                }
            }
            Romfs::Dir(d) => walk_dir(d, d, &mut out)?,
        }
        Ok(out)
    }
}

fn walk_dir(root: &Path, d: &Path, out: &mut BTreeMap<String, u64>) -> Result<()> {
    let rd = std::fs::read_dir(d).map_err(|e| Error::io(d.display(), e))?;
    for e in rd {
        let e = e.map_err(|e| Error::io(d.display(), e))?;
        let p = e.path();
        if p.is_dir() {
            walk_dir(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(rel, e.metadata().map(|m| m.len()).unwrap_or(0));
        }
    }
    Ok(())
}
