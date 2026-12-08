//! Apply mods, in load order, to the player's game files and write a Luma3DS LayeredFS
//! folder: `luma/titles/<title id>/romfs/...` and `luma/titles/<title id>/code.ips`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use eonrs_loader::{sha256_hex, CodeBin, ExHeader};
use serde::Serialize;
use toml::{Table, Value};

use crate::error::{Error, Result};
use crate::game::GameFiles;
use crate::garc::{pack_mini, unpack_mini, Garc};
use crate::lz11;
use crate::mappings::Mappings;
use crate::modfile::{AssetKind, Mod};
use crate::names::Names;
use crate::patchfmt::{bps_apply, ips_write};
use crate::tables::{self as t, Field, Language, Ref};
use crate::text::TextFile;

#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// Fail instead of letting the later mod win when two mods edit the same thing.
    pub deny_conflicts: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Conflict {
    /// What both mods edit: `personal/255/base_spe`, `file:a/0/7/3`, `code:0x00168F48`.
    pub what: String,
    pub first: String,
    /// The mod that won (later in load order).
    pub second: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildReport {
    pub game: String,
    pub title_id: String,
    pub mods: Vec<String>,
    pub conflicts: Vec<Conflict>,
    pub romfs_files: Vec<String>,
    pub code_patches: usize,
    pub output: String,
}

struct CodeEdit {
    vaddr: u32,
    bytes: Vec<u8>,
    mod_id: String,
}

/// Mutable view of the game while mods are applied.
pub struct Workspace<'g> {
    game: &'g GameFiles,
    /// RomFS files a mod changed or added, final contents.
    files: BTreeMap<String, Vec<u8>>,
    garcs: BTreeMap<String, Garc>,
    names: HashMap<usize, Names>,
    owners: HashMap<String, String>,
    file_touch: HashMap<String, BTreeSet<(String, bool)>>,
    code: Vec<CodeEdit>,
    pub conflicts: Vec<Conflict>,
    opts: BuildOptions,
    mappings: Option<Mappings>,
}

impl<'g> Workspace<'g> {
    pub fn new(game: &'g GameFiles, opts: BuildOptions) -> Self {
        Workspace {
            game,
            files: BTreeMap::new(),
            garcs: BTreeMap::new(),
            names: HashMap::new(),
            owners: HashMap::new(),
            file_touch: HashMap::new(),
            code: Vec::new(),
            conflicts: Vec::new(),
            opts,
            mappings: None,
        }
    }

    fn current(&self, path: &str) -> Result<Vec<u8>> {
        match self.files.get(path) {
            Some(b) => Ok(b.clone()),
            None => self.game.read_required(path),
        }
    }

    fn garc(&mut self, path: &str) -> Result<&mut Garc> {
        if !self.garcs.contains_key(path) {
            let g = Garc::parse(&self.current(path)?).map_err(|e| Error::Other(format!("{path}: {e}")))?;
            self.garcs.insert(path.to_string(), g);
        }
        Ok(self.garcs.get_mut(path).unwrap())
    }

    /// Record that `mod_id` edits `what`; a second mod editing it is a conflict.
    fn claim(&mut self, what: String, mod_id: &str) -> Result<()> {
        match self.owners.get(&what) {
            Some(first) if first != mod_id => {
                let c = Conflict { what: what.clone(), first: first.clone(), second: mod_id.to_string() };
                if self.opts.deny_conflicts {
                    return Err(Error::in_mod(mod_id, format!("conflicts with '{}' on {}", c.first, c.what)));
                }
                self.conflicts.push(c);
            }
            _ => {}
        }
        self.owners.insert(what, mod_id.to_string());
        Ok(())
    }

    /// Record that `mod_id` touches RomFS file `path` (as a whole file if `whole`).
    fn touch(&mut self, path: &str, mod_id: &str, whole: bool) -> Result<()> {
        let set = self.file_touch.entry(path.to_string()).or_default();
        let others: Vec<(String, bool)> = set.iter().filter(|(m, _)| m != mod_id).cloned().collect();
        set.insert((mod_id.to_string(), whole));
        for (m, other_whole) in others {
            if whole || other_whole {
                let c = Conflict { what: format!("file:{path}"), first: m, second: mod_id.to_string() };
                if self.opts.deny_conflicts {
                    return Err(Error::in_mod(mod_id, format!("conflicts with '{}' on {}", c.first, c.what)));
                }
                if !self.conflicts.iter().any(|x| x.what == c.what && x.first == c.first && x.second == c.second) {
                    self.conflicts.push(c);
                }
            }
        }
        Ok(())
    }

    fn names(&mut self, lang: Language) -> Result<&Names> {
        let k = lang as usize;
        if !self.names.contains_key(&k) {
            // names come from the original text, so a mod renaming Torchic does not move it
            let g = Garc::parse(&self.game.read_required(&lang.game_text())?)?;
            self.names.insert(k, Names::from_game_text(&g)?);
        }
        Ok(&self.names[&k])
    }

    // ------------------------------------------------------------------------ mods

    pub fn apply_mod(&mut self, m: &Mod) -> Result<()> {
        let id = m.id().to_string();
        let lang = match &m.manifest.language {
            Some(l) => Language::parse(l).ok_or_else(|| Error::in_mod(&id, format!("unknown language '{l}'")))?,
            None => Language::English,
        };
        self.apply_assets(m)?;
        for f in &m.data {
            let text = std::fs::read_to_string(f).map_err(|e| Error::io(f.display(), e))?;
            let table: Table = toml::from_str(&text).map_err(|e| Error::in_mod(&id, format!("{}: {e}", f.display())))?;
            self.apply_data(&id, lang, &table).map_err(|e| match e {
                Error::Mod { .. } => e,
                e => Error::in_mod(&id, format!("{}: {e}", f.display())),
            })?;
        }
        for f in &m.code {
            let text = std::fs::read_to_string(f).map_err(|e| Error::io(f.display(), e))?;
            let table: Table = toml::from_str(&text).map_err(|e| Error::in_mod(&id, format!("{}: {e}", f.display())))?;
            self.apply_code(m, &table).map_err(|e| match e {
                Error::Mod { .. } => e,
                e => Error::in_mod(&id, format!("{}: {e}", f.display())),
            })?;
        }
        Ok(())
    }

    fn apply_assets(&mut self, m: &Mod) -> Result<()> {
        let id = m.id();
        let sizes = if m.assets.iter().any(|a| a.kind == AssetKind::File) { Some(self.game.list()?) } else { None };
        for a in &m.assets {
            let bytes = std::fs::read(&a.file).map_err(|e| Error::io(a.file.display(), e))?;
            let out = match a.kind {
                AssetKind::Bps => {
                    let orig = self.game.read(&a.romfs_path)?.ok_or_else(|| {
                        Error::in_mod(id, format!("{}: patches {}, which the game does not have", a.file.display(), a.romfs_path))
                    })?;
                    bps_apply(&bytes, &orig).map_err(|e| Error::in_mod(id, format!("{}: {e}", a.file.display())))?
                }
                AssetKind::File => {
                    // refuse unmodified game files: same path, or any file of the same size
                    let h = sha256_hex(&bytes);
                    let sizes = sizes.as_ref().unwrap();
                    for (p, &sz) in sizes.iter() {
                        if sz == bytes.len() as u64 {
                            if let Some(o) = self.game.read(p)? {
                                if sha256_hex(&o) == h {
                                    return Err(Error::in_mod(
                                        id,
                                        format!(
                                            "assets/{} is an unmodified copy of the game file {p}: mods must not contain game files (use a .bps patch)",
                                            a.romfs_path
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                    bytes
                }
            };
            self.touch(&a.romfs_path, id, true)?;
            self.garcs.remove(&a.romfs_path);
            self.files.insert(a.romfs_path.clone(), out);
        }
        Ok(())
    }

    fn apply_data(&mut self, id: &str, lang: Language, table: &Table) -> Result<()> {
        for (section, body) in table {
            let body = body.as_table().ok_or_else(|| Error::format(section, "expected a table of entries"))?;
            for (key, edits) in body {
                let edits = edits.as_table().ok_or_else(|| Error::format(format!("{section}.{key}"), "expected a table"))?;
                let ctx = |e: Error| Error::Other(format!("[{section}.{key}] {e}"));
                match section.as_str() {
                    "pokemon" => self.edit_pokemon(id, lang, key, edits).map_err(ctx)?,
                    "move" => self.edit_record(id, lang, key, edits, Rec::Move).map_err(ctx)?,
                    "item" => self.edit_record(id, lang, key, edits, Rec::Item).map_err(ctx)?,
                    "trainer" => self.edit_trainer(id, lang, key, edits).map_err(ctx)?,
                    "encounter" => self.edit_encounter(id, lang, key, edits).map_err(ctx)?,
                    "text" => self.edit_text(id, lang, key, edits).map_err(ctx)?,
                    _ => {
                        return Err(Error::Other(format!(
                            "unknown section [{section}]: use pokemon, move, item, trainer, encounter or text"
                        )))
                    }
                }
            }
        }
        Ok(())
    }

    fn index(&mut self, lang: Language, r: Ref, key: &str) -> Result<usize> {
        let n = self.names(lang)?.resolve(r, &Value::String(key.to_string()))?;
        usize::try_from(n).map_err(|_| Error::Other(format!("bad index {n}")))
    }

    fn value(&mut self, lang: Language, f: &Field, v: &Value) -> Result<i64> {
        self.names(lang)?.resolve(f.refers, v).map_err(|e| Error::Other(format!("{}: {e}", f.name)))
    }

    fn edit_pokemon(&mut self, id: &str, lang: Language, key: &str, edits: &Table) -> Result<()> {
        // "torchic", "255", or "deoxys#2" (form 2)
        let (base, form) = match key.split_once('#') {
            Some((b, f)) => (b, f.parse::<usize>().map_err(|_| Error::Other(format!("bad form in '{key}'")))?),
            None => (key, 0),
        };
        let mut idx = self.index(lang, Ref::Species, base)?;
        let count = self.garc(t::PERSONAL)?.entries.len() - 1; // the last entry is the whole table
        if idx >= count {
            return Err(Error::Other(format!("species {idx} is past the personal table ({count})")));
        }
        if form > 0 {
            let rec = self.garc(t::PERSONAL)?.file(idx).unwrap().to_vec();
            let forms = rec[0x20] as usize;
            let first = u16::from_le_bytes([rec[0x1C], rec[0x1D]]) as usize;
            if form >= forms || first == 0 {
                return Err(Error::Other(format!("'{base}' has no form {form}")));
            }
            idx = first + form - 1;
        }
        self.touch(t::PERSONAL, id, false)?;
        for (field, v) in edits {
            match field.as_str() {
                "learnset" => {
                    let list = v.as_array().ok_or_else(|| Error::Other("learnset: expected a list".into()))?;
                    let mut l = Vec::new();
                    for e in list {
                        let e = e.as_table().ok_or_else(|| Error::Other("learnset: entries are {level, move}".into()))?;
                        let level = e.get("level").and_then(Value::as_integer).ok_or_else(|| Error::Other("learnset: entry without level".into()))?;
                        let mv = e.get("move").ok_or_else(|| Error::Other("learnset: entry without move".into()))?;
                        let mv = self.names(lang)?.resolve(Ref::Move, mv)?;
                        l.push(t::LevelMove { level: u16::try_from(level).map_err(|_| Error::Other("bad level".into()))?, mv: mv as u16 });
                    }
                    self.claim(format!("learnset/{idx}"), id)?;
                    self.touch(t::LEVELUP, id, false)?;
                    self.garc(t::LEVELUP)?.set_file(idx, t::write_learnset(&l));
                }
                "evolutions" => {
                    let list = v.as_array().ok_or_else(|| Error::Other("evolutions: expected a list".into()))?;
                    let mut evo = Vec::new();
                    for e in list {
                        let e = e.as_table().ok_or_else(|| Error::Other("evolutions: entries are tables".into()))?;
                        let get = |k: &str| e.get(k);
                        let method = get("method").and_then(Value::as_integer).ok_or_else(|| Error::Other("evolution without method".into()))?;
                        let species = get("species").ok_or_else(|| Error::Other("evolution without species".into()))?;
                        let species = self.names(lang)?.resolve(Ref::Species, species)?;
                        let argument = if let Some(x) = get("level").or(get("argument")) {
                            self.names(lang)?.resolve(Ref::Number, x)?
                        } else if let Some(x) = get("item") {
                            self.names(lang)?.resolve(Ref::Item, x)?
                        } else if let Some(x) = get("move") {
                            self.names(lang)?.resolve(Ref::Move, x)?
                        } else {
                            0
                        };
                        evo.push(t::Evolution { method: method as u16, argument: argument as u16, species: species as u16 });
                    }
                    self.claim(format!("evolutions/{idx}"), id)?;
                    self.touch(t::EVOLUTION, id, false)?;
                    let bytes = t::write_evolutions(&evo)?;
                    self.garc(t::EVOLUTION)?.set_file(idx, bytes);
                }
                name => {
                    let f = *t::field(t::PERSONAL_FIELDS, t::PERSONAL_ALIASES, name)
                        .ok_or_else(|| Error::Other(format!("unknown Pokémon field '{name}'")))?;
                    self.claim(format!("personal/{idx}/{}", f.name), id)?;
                    let mut rec = self.garc(t::PERSONAL)?.file(idx).unwrap().to_vec();
                    if let t::Ty::BitSet { .. } = f.ty {
                        let bits: Vec<u32> = v
                            .as_array()
                            .ok_or_else(|| Error::Other(format!("{name}: expected a list of numbers")))?
                            .iter()
                            .map(|x| x.as_integer().map(|i| i as u32).ok_or_else(|| Error::Other(format!("{name}: expected numbers"))))
                            .collect::<Result<_>>()?;
                        t::set_bits(&mut rec, &f, &bits)?;
                    } else {
                        let n = self.value(lang, &f, v)?;
                        t::set(&mut rec, &f, n)?;
                    }
                    self.garc(t::PERSONAL)?.set_file(idx, rec);
                }
            }
        }
        Ok(())
    }

    fn edit_record(&mut self, id: &str, lang: Language, key: &str, edits: &Table, kind: Rec) -> Result<()> {
        let (path, fields, size, r, what) = match kind {
            Rec::Move => (t::MOVES, t::MOVE_FIELDS, t::MOVE_SIZE, Ref::Move, "move"),
            Rec::Item => (t::ITEMS, t::ITEM_FIELDS, t::ITEM_SIZE, Ref::Item, "item"),
        };
        let idx = self.index(lang, r, key)?;
        self.touch(path, id, false)?;
        // moves live in one "WD" pack in entry 0; items are one entry each
        let mut moves = match kind {
            Rec::Move => Some(unpack_mini(self.garc(path)?.file(0).unwrap(), b"WD")?),
            Rec::Item => None,
        };
        let mut rec = match &moves {
            Some(m) => m.get(idx).cloned(),
            None => self.garc(path)?.file(idx).map(<[u8]>::to_vec),
        }
        .ok_or_else(|| Error::Other(format!("no {what} {idx}")))?;
        if rec.len() < size {
            return Err(Error::Other(format!("{what} {idx} is {} bytes, expected {size:#x}", rec.len())));
        }
        for (name, v) in edits {
            let f = *t::field(fields, &[], name).ok_or_else(|| Error::Other(format!("unknown {what} field '{name}'")))?;
            self.claim(format!("{what}/{idx}/{}", f.name), id)?;
            let n = self.value(lang, &f, v)?;
            t::set(&mut rec, &f, n)?;
        }
        match moves.as_mut() {
            Some(m) => {
                m[idx] = rec;
                let packed = pack_mini(m, b"WD");
                self.garc(path)?.set_file(0, packed);
            }
            None => self.garc(path)?.set_file(idx, rec),
        }
        Ok(())
    }

    fn edit_trainer(&mut self, id: &str, lang: Language, key: &str, edits: &Table) -> Result<()> {
        let idx: usize = key.parse().map_err(|_| Error::Other(format!("trainers are numbered: [trainer.{key}]")))?;
        self.touch(t::TRDATA, id, false)?;
        let mut rec = self.garc(t::TRDATA)?.file(idx).ok_or_else(|| Error::Other(format!("no trainer {idx}")))?.to_vec();
        if rec.len() != t::TRAINER_SIZE {
            return Err(Error::Other(format!("trainer {idx} is {} bytes, expected {:#x}", rec.len(), t::TRAINER_SIZE)));
        }
        for (name, v) in edits {
            if name == "team" {
                continue;
            }
            let f = *t::field(t::TRAINER_FIELDS, &[], name).ok_or_else(|| Error::Other(format!("unknown trainer field '{name}'")))?;
            self.claim(format!("trainer/{idx}/{}", f.name), id)?;
            let n = self.value(lang, &f, v)?;
            t::set(&mut rec, &f, n)?;
        }
        if let Some(team) = edits.get("team") {
            let list = team.as_array().ok_or_else(|| Error::Other("team: expected a list".into()))?;
            if list.is_empty() || list.len() > 6 {
                return Err(Error::Other("team: 1 to 6 Pokémon".into()));
            }
            let mut mons = Vec::new();
            for e in list {
                let e = e.as_table().ok_or_else(|| Error::Other("team: entries are tables".into()))?;
                let num = |k: &str, d: i64| e.get(k).and_then(Value::as_integer).unwrap_or(d);
                let species = self.names(lang)?.resolve(Ref::Species, e.get("species").ok_or_else(|| Error::Other("team member without species".into()))?)?;
                let item = match e.get("item") {
                    Some(v) => Some(self.names(lang)?.resolve(Ref::Item, v)? as u16),
                    None => None,
                };
                let moves = match e.get("moves") {
                    Some(v) => {
                        let a = v.as_array().ok_or_else(|| Error::Other("moves: expected a list".into()))?;
                        if a.len() > 4 {
                            return Err(Error::Other("moves: at most 4".into()));
                        }
                        let mut m = [0u16; 4];
                        for (k, x) in a.iter().enumerate() {
                            m[k] = self.names(lang)?.resolve(Ref::Move, x)? as u16;
                        }
                        Some(m)
                    }
                    None => None,
                };
                let ability = num("ability", 0);
                let gender = num("gender", 0);
                if !(0..16).contains(&ability) || !(0..8).contains(&gender) {
                    return Err(Error::Other("ability is 0-15, gender 0-7".into()));
                }
                mons.push(t::TrainerMon {
                    iv: num("iv", 0) as u8,
                    pid_byte: ((ability << 4) | gender) as u8,
                    level: num("level", 1) as u16,
                    species: species as u16,
                    form: num("form", 0) as u16,
                    item,
                    moves,
                });
            }
            let has_item = mons.iter().any(|m| m.item.is_some());
            let has_moves = mons.iter().any(|m| m.moves.is_some());
            rec[0..2].copy_from_slice(&((has_moves as u16) | (has_item as u16) << 1).to_le_bytes());
            rec[7] = mons.len() as u8;
            self.claim(format!("trainer/{idx}/team"), id)?;
            self.touch(t::TRPOKE, id, false)?;
            let bytes = t::write_team(&mons, has_item, has_moves);
            self.garc(t::TRPOKE)?.set_file(idx, bytes);
        }
        self.garc(t::TRDATA)?.set_file(idx, rec);
        Ok(())
    }

    fn edit_encounter(&mut self, id: &str, lang: Language, key: &str, edits: &Table) -> Result<()> {
        let zone: usize = key.parse().map_err(|_| Error::Other(format!("zones are numbered: [encounter.{key}]")))?;
        self.touch(t::ENCDATA, id, false)?;
        let garc = self.garc(t::ENCDATA)?;
        let zones = garc.entries.len().saturating_sub(2);
        if zone >= zones {
            return Err(Error::Other(format!("zone {zone} is past the {zones} zones")));
        }
        let stored = garc.file(zone).unwrap().to_vec();
        let mut z = lz11::decompress(&stored)?;
        let off = t::zone_encounter_offset(&z).ok_or_else(|| Error::Other(format!("zone {zone} has no wild encounter table")))?;
        // the game keeps a copy of every table in the last entry ("EN")
        let en_idx = garc.entries.len() - 1;
        let mut en = garc.file(en_idx).unwrap().to_vec();
        let en_off = crate::error::u32_at(&en, (zone + 1) * 4).map(|o| o as usize + 0xE);
        let en_off = en_off
            .filter(|&o| en.get(o..o + t::ENCOUNTER_SLOTS_BYTES) == Some(&z[off..off + t::ENCOUNTER_SLOTS_BYTES]))
            .ok_or_else(|| Error::Other(format!("zone {zone}: the EN copy of its table differs; not edited")))?;
        for (group, v) in edits {
            let mut start = 0;
            let mut found = None;
            for (g, n) in t::ENCOUNTER_GROUPS {
                if g == group {
                    found = Some(*n);
                    break;
                }
                start += n;
            }
            let n = found.ok_or_else(|| Error::Other(format!("unknown encounter group '{group}'")))?;
            let list = v.as_array().ok_or_else(|| Error::Other(format!("{group}: expected a list of {n} slots")))?;
            if list.len() != n {
                return Err(Error::Other(format!("{group}: give all {n} slots (species = 0 leaves one empty)")));
            }
            self.claim(format!("encounter/{zone}/{group}"), id)?;
            for (k, s) in list.iter().enumerate() {
                let s = s.as_table().ok_or_else(|| Error::Other(format!("{group}: slots are {{species, min, max}}")))?;
                let species = match s.get("species") {
                    Some(Value::String(x)) if x == "none" => 0,
                    Some(v) => self.names(lang)?.resolve(Ref::Species, v)?,
                    None => 0,
                };
                let num = |k: &str| s.get(k).and_then(Value::as_integer).unwrap_or(0);
                let slot = t::Slot { species: species as u16, form: num("form") as u8, min: num("min") as u8, max: num("max") as u8 };
                if slot.species > 0x7FF || slot.form > 31 || slot.min > slot.max || slot.max > 100 {
                    return Err(Error::Other(format!("{group}[{k}]: species < 2048, form < 32, min <= max <= 100")));
                }
                let b = t::write_slot(&slot);
                let o = off + (start + k) * 4;
                z[o..o + 4].copy_from_slice(&b);
                let o = en_off + (start + k) * 4;
                en[o..o + 4].copy_from_slice(&b);
            }
        }
        let garc = self.garc(t::ENCDATA)?;
        garc.set_file(zone, lz11::compress(&z));
        garc.set_file(en_idx, en);
        Ok(())
    }

    fn edit_text(&mut self, id: &str, lang: Language, key: &str, edits: &Table) -> Result<()> {
        // [text.game.98] / [text.story.12]: written as dotted keys, so key is "game" or "story"
        let path = match key {
            "game" => lang.game_text(),
            "story" => lang.story_text(),
            _ => return Err(Error::Other("use [text.game.<file>] or [text.story.<file>]".into())),
        };
        for (file, lines) in edits {
            let fi: usize = file.parse().map_err(|_| Error::Other(format!("text files are numbered: [text.{key}.{file}]")))?;
            let lines = lines.as_table().ok_or_else(|| Error::Other(format!("[text.{key}.{file}]: expected line = \"text\"")))?;
            self.touch(&path, id, false)?;
            let raw = self.garc(&path)?.file(fi).ok_or_else(|| Error::Other(format!("no text file {fi}")))?.to_vec();
            let mut tf = TextFile::parse(&raw)?;
            for (line, v) in lines {
                let li: usize = line.parse().map_err(|_| Error::Other(format!("line numbers only: '{line}'")))?;
                let s = v.as_str().ok_or_else(|| Error::Other(format!("line {li}: expected a string")))?;
                self.claim(format!("text/{key}/{fi}/{li}"), id)?;
                tf.set(li, s)?;
            }
            self.garc(&path)?.set_file(fi, tf.write());
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ code

    fn apply_code(&mut self, m: &Mod, table: &Table) -> Result<()> {
        let id = m.id();
        let game = self.game.game;
        if let Some(h) = table.get("code_sha256").and_then(Value::as_str) {
            if h != sha256_hex(&self.game.code_bin) {
                return Err(Error::in_mod(id, "code_sha256 does not match this code.bin: the patch is for another version"));
            }
        }
        if let Some(v) = table.get("game_version").and_then(Value::as_str) {
            if v != "1.4" {
                return Err(Error::in_mod(id, format!("made for version {v}; only v1.4 is supported")));
            }
        }
        if self.mappings.is_none() {
            self.mappings = Some(Mappings::embedded());
        }
        let maps = self.mappings.as_ref().unwrap();
        let addr_of = |t: &Table, what: &str| -> Result<(u32, Option<u32>, Option<String>)> {
            let key = match game {
                crate::game::Game::As => "as_address",
                crate::game::Game::Or => "or_address",
            };
            if let Some(a) = t.get(key).or(t.get("address")).and_then(Value::as_integer) {
                return Ok((a as u32, None, None));
            }
            let name = t.get(what).and_then(Value::as_str).ok_or_else(|| Error::Other(format!("needs {what}, address or {key}")))?;
            let m = maps.find(name)?;
            Ok((m.address(game)?, m.size, m.mode.clone()))
        };

        let mut blobs: HashMap<String, u32> = HashMap::new();
        let mut edits: Vec<(u32, Vec<u8>, String)> = Vec::new();
        for b in table.get("blob").and_then(Value::as_array).into_iter().flatten() {
            let b = b.as_table().ok_or_else(|| Error::Other("[[blob]] entries are tables".into()))?;
            let name = b.get("name").and_then(Value::as_str).ok_or_else(|| Error::Other("[[blob]] needs a name".into()))?;
            let file = b.get("file").and_then(Value::as_str).ok_or_else(|| Error::Other(format!("blob {name}: needs file")))?;
            let path = m.dir.join("code").join(file);
            let bytes = std::fs::read(&path).map_err(|e| Error::io(path.display(), e))?;
            let (at, size, _) = addr_of(b, "at")?;
            if let Some(size) = size {
                if bytes.len() as u32 > size {
                    return Err(Error::Other(format!("blob {name} is {} bytes; its cave is {size}", bytes.len())));
                }
            }
            blobs.insert(name.to_string(), at);
            edits.push((at, bytes, format!("blob {name}")));
        }
        for p in table.get("patch").and_then(Value::as_array).into_iter().flatten() {
            let p = p.as_table().ok_or_else(|| Error::Other("[[patch]] entries are tables".into()))?;
            let (at, size, mode) = addr_of(p, "target")?;
            let label = p.get("target").and_then(Value::as_str).map(str::to_string).unwrap_or(format!("0x{at:08X}"));
            let bytes = if let Some(hex) = p.get("replace").and_then(Value::as_str) {
                parse_hex(hex)?
            } else if let Some(h) = p.get("hook").and_then(Value::as_str) {
                if mode.as_deref() == Some("thumb") {
                    return Err(Error::Other(format!("{label} is Thumb code; hooks write an ARM branch")));
                }
                let dest = *blobs.get(h).ok_or_else(|| Error::Other(format!("hook to '{h}': no [[blob]] with that name in this file")))?;
                let link = match p.get("kind").and_then(Value::as_str).unwrap_or("b") {
                    "b" => false,
                    "bl" => true,
                    k => return Err(Error::Other(format!("hook kind '{k}': use b or bl"))),
                };
                arm_branch(at, dest, link)?.to_vec()
            } else {
                return Err(Error::Other(format!("patch {label}: give replace = \"hex\" or hook = \"blob name\"")));
            };
            if let Some(size) = size {
                if bytes.len() as u32 > size {
                    return Err(Error::Other(format!("patch {label}: {} bytes, the function is {size}", bytes.len())));
                }
            }
            if let Some(h) = p.get("original_sha256").and_then(Value::as_str) {
                let o = code_offset(self.game, at, bytes.len())?;
                if sha256_hex(&self.game.code_bin[o..o + bytes.len()]) != h.to_ascii_lowercase() {
                    return Err(Error::Other(format!("patch {label}: the bytes it replaces are not the ones it was made for")));
                }
            }
            edits.push((at, bytes, label));
        }
        for (at, bytes, label) in edits {
            code_offset(self.game, at, bytes.len()).map_err(|e| Error::Other(format!("{label}: {e}")))?;
            let end = at as u64 + bytes.len() as u64;
            for other in &self.code {
                let oe = other.vaddr as u64 + other.bytes.len() as u64;
                if (at as u64) < oe && (other.vaddr as u64) < end {
                    if other.mod_id == id {
                        return Err(Error::in_mod(id, format!("{label} overlaps another patch of this mod")));
                    }
                    let c = Conflict { what: format!("code:0x{at:08X}"), first: other.mod_id.clone(), second: id.to_string() };
                    if self.opts.deny_conflicts {
                        return Err(Error::in_mod(id, format!("conflicts with '{}' on {}", c.first, c.what)));
                    }
                    self.conflicts.push(c);
                }
            }
            self.code.push(CodeEdit { vaddr: at, bytes, mod_id: id.to_string() });
        }
        Ok(())
    }

    // ---------------------------------------------------------------------- output

    /// Finish: rebuild the GARCs that changed and write the LayeredFS folder.
    pub fn write(mut self, out: &Path, mods: &[String]) -> Result<BuildReport> {
        let changed: Vec<String> = self.garcs.keys().cloned().collect();
        for path in changed {
            let mut g = self.garcs.remove(&path).unwrap();
            if path == t::PERSONAL {
                fix_personal_whole_table(&mut g);
            }
            let bytes = g.write();
            if self.files.get(&path).map(|b| *b != bytes).unwrap_or(true) {
                // unchanged GARCs (a mod read one but set the same values) are not written
                let orig = self.game.read(&path)?;
                if orig.as_deref() != Some(&bytes[..]) {
                    self.files.insert(path, bytes);
                }
            }
        }
        let tid = format!("{:016X}", self.game.game.title_id());
        let root = out.join("luma").join("titles").join(&tid);
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(|e| Error::io(root.display(), e))?;
        }
        let mut written = Vec::new();
        for (p, b) in &self.files {
            let dst = root.join("romfs").join(p);
            std::fs::create_dir_all(dst.parent().unwrap()).map_err(|e| Error::io(dst.display(), e))?;
            std::fs::write(&dst, b).map_err(|e| Error::io(dst.display(), e))?;
            written.push(p.clone());
        }
        if !self.code.is_empty() {
            let mut recs: Vec<(u32, Vec<u8>)> = Vec::new();
            for e in &self.code {
                let off = code_offset(self.game, e.vaddr, e.bytes.len())?;
                recs.push((off as u32, e.bytes.clone()));
            }
            recs.sort_by_key(|r| r.0);
            let ips = ips_write(&recs, &self.game.code_bin)?;
            std::fs::create_dir_all(&root).map_err(|e| Error::io(root.display(), e))?;
            let p = root.join("code.ips");
            std::fs::write(&p, ips).map_err(|e| Error::io(p.display(), e))?;
        }
        let report = BuildReport {
            game: self.game.game.label().to_string(),
            title_id: tid,
            mods: mods.to_vec(),
            conflicts: self.conflicts,
            romfs_files: written,
            code_patches: self.code.len(),
            output: root.display().to_string(),
        };
        std::fs::create_dir_all(out).map_err(|e| Error::io(out.display(), e))?;
        let rp = out.join("build-report.json");
        std::fs::write(&rp, serde_json::to_string_pretty(&report).unwrap()).map_err(|e| Error::io(rp.display(), e))?;
        Ok(report)
    }
}

#[derive(Clone, Copy)]
enum Rec {
    Move,
    Item,
}

/// The personal GARC's last entry is every record one after the other; keep it in step.
fn fix_personal_whole_table(g: &mut Garc) {
    let n = g.entries.len();
    if n < 2 {
        return;
    }
    let whole: Vec<u8> = (0..n - 1).flat_map(|i| g.file(i).unwrap_or_default().to_vec()).collect();
    if whole.len() == g.file(n - 1).map(<[u8]>::len).unwrap_or(0) {
        g.set_file(n - 1, whole);
    }
}

fn parse_hex(s: &str) -> Result<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 || clean.is_empty() {
        return Err(Error::Other(format!("replace = \"{s}\": an even number of hex digits")));
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).map_err(|_| Error::Other(format!("bad hex in \"{s}\""))))
        .collect()
}

/// ARM B/BL from `from` to `to`.
pub fn arm_branch(from: u32, to: u32, link: bool) -> Result<[u8; 4]> {
    let delta = to as i64 - (from as i64 + 8);
    if delta % 4 != 0 || !(-(1 << 25)..(1 << 25)).contains(&delta) {
        return Err(Error::Other(format!("cannot branch from 0x{from:08X} to 0x{to:08X}")));
    }
    let word = (if link { 0xEB00_0000u32 } else { 0xEA00_0000 }) | ((delta >> 2) as u32 & 0x00FF_FFFF);
    Ok(word.to_le_bytes())
}

/// File offset in code.bin of `len` bytes at `vaddr`, which must lie in .text.
fn code_offset(game: &GameFiles, vaddr: u32, len: usize) -> Result<usize> {
    let eh = game.exheader.as_deref().map(ExHeader::parse).transpose()?;
    let cb = CodeBin::from_bytes(game.code_bin.clone(), eh.as_ref(), None)?;
    let text = &cb.text;
    let end = text.vaddr as u64 + text.size as u64;
    if (vaddr as u64) < text.vaddr as u64 || vaddr as u64 + len as u64 > end {
        return Err(Error::Other(format!("0x{vaddr:08X} (+{len}) is outside .text (0x{:08X}-0x{end:08X})", text.vaddr)));
    }
    Ok(text.file_offset + (vaddr - text.vaddr) as usize)
}

/// Apply `mods` (already in load order) to `game` and write the LayeredFS folder to `out`.
pub fn build(game: &GameFiles, mods: &[Mod], out: &Path, opts: BuildOptions) -> Result<BuildReport> {
    let mut ws = Workspace::new(game, opts);
    for m in mods {
        ws.apply_mod(m)?;
    }
    let ids: Vec<String> = mods.iter().map(|m| m.id().to_string()).collect();
    ws.write(out, &ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_encoding() {
        // b from 0x100000 to 0x100010: offset (0x10 - 8) / 4 = 2
        assert_eq!(arm_branch(0x100000, 0x100010, false).unwrap(), [2, 0, 0, 0xEA]);
        assert_eq!(arm_branch(0x100010, 0x100000, true).unwrap(), [0xFA, 0xFF, 0xFF, 0xEB]);
        assert!(arm_branch(0x100000, 0x100002, false).is_err());
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("01 00 A0 E3").unwrap(), vec![1, 0, 0xA0, 0xE3]);
        assert!(parse_hex("123").is_err());
    }
}
