//! A mod folder: `mod.toml` plus any of `data/*.toml`, `assets/`, `code/*.toml`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::game::Game;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameSel {
    As,
    Or,
    Both,
}

impl GameSel {
    pub fn includes(self, g: Game) -> bool {
        matches!((self, g), (GameSel::Both, _) | (GameSel::As, Game::As) | (GameSel::Or, Game::Or))
    }
}

/// What a mod changes (`type` in mod.toml). The eonRS launcher shows data and asset mods as
/// ready and code mods as needing its runtime; this kit builds all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModType {
    /// `data/*.toml` table edits.
    Data,
    /// `assets/` files and .bps patches.
    #[serde(alias = "asset")]
    Assets,
    /// `code/*.toml` code.bin patches.
    Code,
}

impl ModType {
    pub fn folder(self) -> &'static str {
        match self {
            ModType::Data => "data",
            ModType::Assets => "assets",
            ModType::Code => "code",
        }
    }
}

/// `type = "data"` or `type = ["data", "assets"]`.
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Vec<ModType>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(ModType),
        Many(Vec<ModType>),
    }
    Ok(Some(match OneOrMany::deserialize(d)? {
        OneOrMany::One(t) => vec![t],
        OneOrMany::Many(v) => v,
    }))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub game: GameSel,
    #[serde(default)]
    pub load_order: i64,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Language of the names and text the mod uses (default "en").
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// `type`: data, assets and/or code. Optional here (taken from the folders when absent);
    /// the eonRS launcher requires it. A folder whose type is not declared is an error.
    #[serde(default, rename = "type", deserialize_with = "one_or_many")]
    pub types: Option<Vec<ModType>>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetKind {
    /// A file the modder made, replacing or adding `path`.
    File,
    /// A BPS patch against the original file at `path`.
    Bps,
}

#[derive(Debug, Clone)]
pub struct Asset {
    /// RomFS path the asset writes (`a/0/7/3`, `sound/foo.bcsar`).
    pub romfs_path: String,
    pub file: PathBuf,
    pub kind: AssetKind,
}

#[derive(Debug, Clone)]
pub struct Mod {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub data: Vec<PathBuf>,
    pub assets: Vec<Asset>,
    pub code: Vec<PathBuf>,
}

impl Mod {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let mpath = dir.join("mod.toml");
        let text = std::fs::read_to_string(&mpath).map_err(|e| Error::io(mpath.display(), e))?;
        let manifest: Manifest =
            toml::from_str(&text).map_err(|e| Error::format(mpath.display().to_string(), e.to_string()))?;
        if manifest.id.is_empty() || !manifest.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(Error::in_mod(&manifest.id, "id must be letters, digits, '-' or '_'"));
        }
        let toml_files = |sub: &str| -> Result<Vec<PathBuf>> {
            let d = dir.join(sub);
            if !d.is_dir() {
                return Ok(Vec::new());
            }
            let mut v: Vec<PathBuf> = std::fs::read_dir(&d)
                .map_err(|e| Error::io(d.display(), e))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                .collect();
            v.sort();
            Ok(v)
        };
        let data = toml_files("data")?;
        let code = toml_files("code")?;
        let mut assets = Vec::new();
        let adir = dir.join("assets");
        if adir.is_dir() {
            collect_assets(&adir, &adir, &mut assets)?;
        }
        assets.sort_by(|a, b| a.romfs_path.cmp(&b.romfs_path));
        let m = Mod { manifest, dir: dir.to_path_buf(), data, assets, code };
        if let Some(declared) = &m.manifest.types {
            if declared.is_empty() {
                return Err(Error::in_mod(m.id(), "type is an empty list: give data, assets and/or code"));
            }
            for t in m.types() {
                if !declared.contains(&t) {
                    return Err(Error::in_mod(
                        m.id(),
                        format!("has a {}/ folder but type does not include \"{}\"", t.folder(), t.folder()),
                    ));
                }
            }
        }
        Ok(m)
    }

    /// What the mod's folders hold: data/*.toml, assets/ files, code/*.toml.
    pub fn types(&self) -> Vec<ModType> {
        let mut v = Vec::new();
        if !self.data.is_empty() {
            v.push(ModType::Data);
        }
        if !self.assets.is_empty() {
            v.push(ModType::Assets);
        }
        if !self.code.is_empty() {
            v.push(ModType::Code);
        }
        v
    }
}

fn collect_assets(root: &Path, d: &Path, out: &mut Vec<Asset>) -> Result<()> {
    for e in std::fs::read_dir(d).map_err(|e| Error::io(d.display(), e))? {
        let p = e.map_err(|e| Error::io(d.display(), e))?.path();
        if p.is_dir() {
            collect_assets(root, &p, out)?;
            continue;
        }
        let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let (romfs_path, kind) = match rel.strip_suffix(".bps") {
            Some(r) => (r.to_string(), AssetKind::Bps),
            None => (rel, AssetKind::File),
        };
        out.push(Asset { romfs_path, file: p, kind });
    }
    Ok(())
}

/// Every mod folder under `dir` (one level), enabled and for `game`, in load order.
/// Dependencies must be present, enabled and earlier in the order.
pub fn discover(dir: &Path, game: Game) -> Result<(Vec<Mod>, Vec<String>)> {
    let mut mods = Vec::new();
    let mut notes = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| Error::io(dir.display(), e))?;
    let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.join("mod.toml").is_file()).collect();
    dirs.sort();
    for d in dirs {
        let m = Mod::load(&d)?;
        if !m.manifest.enabled {
            notes.push(format!("{}: disabled", m.id()));
        } else if !m.manifest.game.includes(game) {
            notes.push(format!("{}: not for {}", m.id(), game.label()));
        } else {
            mods.push(m);
        }
    }
    order(&mut mods)?;
    Ok((mods, notes))
}

pub fn order(mods: &mut [Mod]) -> Result<()> {
    mods.sort_by(|a, b| (a.manifest.load_order, a.id()).cmp(&(b.manifest.load_order, b.id())));
    for (i, m) in mods.iter().enumerate() {
        if mods[..i].iter().any(|o| o.id() == m.id()) {
            return Err(Error::in_mod(m.id(), "two mods have this id"));
        }
        for dep in &m.manifest.dependencies {
            match mods.iter().position(|o| o.id() == dep) {
                None => return Err(Error::in_mod(m.id(), format!("needs '{dep}', which is missing, disabled or for the other game"))),
                Some(j) if j > i => {
                    return Err(Error::in_mod(m.id(), format!("needs '{dep}' to load first: give it a lower load_order")))
                }
                _ => {}
            }
        }
    }
    Ok(())
}
