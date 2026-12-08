//! The game tables a data mod can change, with their RomFS paths (ORAS v1.4, both games)
//! and the layout of each record. Offsets follow pk3DS's structures and were checked on a
//! v1.4 dump: every table here rebuilds byte for byte (see tests/roundtrip.rs).

use crate::error::{u16_at, Error, Result};

pub const PERSONAL: &str = "a/1/9/5";
pub const LEVELUP: &str = "a/1/9/1";
pub const EVOLUTION: &str = "a/1/9/2";
pub const MOVES: &str = "a/1/8/9";
pub const ITEMS: &str = "a/1/9/7";
pub const TRDATA: &str = "a/0/3/6";
pub const TRPOKE: &str = "a/0/3/8";
pub const ENCDATA: &str = "a/0/1/3";

/// Text GARCs per language: game text is `a/0/7/(1 + lang)`, story text `a/0/8/(1 + lang)`
/// (pk3DS's ORAS references: gametext 071, storytext 079, plus the language index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    JapaneseKana = 0,
    JapaneseKanji = 1,
    English = 2,
    French = 3,
    Italian = 4,
    German = 5,
    Spanish = 6,
    Korean = 7,
}

impl Language {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "ja" | "jpn" | "ja-kana" => Language::JapaneseKana,
            "ja-kanji" => Language::JapaneseKanji,
            "en" | "eng" => Language::English,
            "fr" | "fre" => Language::French,
            "it" | "ita" => Language::Italian,
            "de" | "ger" => Language::German,
            "es" | "spa" => Language::Spanish,
            "ko" | "kor" => Language::Korean,
            _ => return None,
        })
    }

    pub fn game_text(self) -> String {
        let n = 71 + self as usize;
        format!("a/{}/{}/{}", n / 100, n / 10 % 10, n % 10)
    }

    pub fn story_text(self) -> String {
        let n = 79 + self as usize;
        format!("a/{}/{}/{}", n / 100, n / 10 % 10, n % 10)
    }
}

/// Game text files that hold the names used to look up records.
pub mod text_ids {
    pub const TYPES: usize = 18;
    pub const TRAINER_CLASSES: usize = 21;
    pub const TRAINER_NAMES: usize = 22;
    pub const MOVES: usize = 14;
    pub const ABILITIES: usize = 37;
    pub const NATURES: usize = 51;
    pub const SPECIES: usize = 98;
    pub const ITEMS: usize = 114;
}

/// What a numeric field refers to, for names in mod files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ref {
    Number,
    Species,
    Move,
    Item,
    Ability,
    Type,
    TrainerClass,
}

#[derive(Debug, Clone, Copy)]
pub enum Ty {
    U8,
    I8,
    U16,
    U32,
    /// `width` bits from bit `shift` of the u16 at the offset.
    Bits16 { shift: u8, width: u8 },
    /// `width` bits from bit `shift` of the byte at the offset.
    Bits8 { shift: u8, width: u8 },
    /// u16 holding the value divided by `scale` (item prices are stored /10).
    U16Scaled(u16),
    /// A bit set of `bytes` bytes: the value is the list of set bit numbers.
    BitSet { bytes: usize },
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub name: &'static str,
    pub off: usize,
    pub ty: Ty,
    pub refers: Ref,
}

const fn f(name: &'static str, off: usize, ty: Ty, refers: Ref) -> Field {
    Field { name, off, ty, refers }
}

use Ref::*;
use Ty::*;

pub const PERSONAL_SIZE: usize = 0x50;
pub const PERSONAL_FIELDS: &[Field] = &[
    f("base_hp", 0x00, U8, Number),
    f("base_atk", 0x01, U8, Number),
    f("base_def", 0x02, U8, Number),
    f("base_spe", 0x03, U8, Number),
    f("base_spa", 0x04, U8, Number),
    f("base_spd", 0x05, U8, Number),
    f("type1", 0x06, U8, Type),
    f("type2", 0x07, U8, Type),
    f("catch_rate", 0x08, U8, Number),
    f("evo_stage", 0x09, U8, Number),
    f("ev_hp", 0x0A, Bits16 { shift: 0, width: 2 }, Number),
    f("ev_atk", 0x0A, Bits16 { shift: 2, width: 2 }, Number),
    f("ev_def", 0x0A, Bits16 { shift: 4, width: 2 }, Number),
    f("ev_spe", 0x0A, Bits16 { shift: 6, width: 2 }, Number),
    f("ev_spa", 0x0A, Bits16 { shift: 8, width: 2 }, Number),
    f("ev_spd", 0x0A, Bits16 { shift: 10, width: 2 }, Number),
    f("item1", 0x0C, U16, Item),
    f("item2", 0x0E, U16, Item),
    f("item3", 0x10, U16, Item),
    f("gender", 0x12, U8, Number),
    f("hatch_cycles", 0x13, U8, Number),
    f("base_friendship", 0x14, U8, Number),
    f("exp_growth", 0x15, U8, Number),
    f("egg_group1", 0x16, U8, Number),
    f("egg_group2", 0x17, U8, Number),
    f("ability1", 0x18, U8, Ability),
    f("ability2", 0x19, U8, Ability),
    f("ability_hidden", 0x1A, U8, Ability),
    f("escape_rate", 0x1B, U8, Number),
    f("form_count", 0x20, U8, Number),
    f("color", 0x21, Bits8 { shift: 0, width: 6 }, Number),
    f("base_exp", 0x22, U16, Number),
    f("height", 0x24, U16, Number),
    f("weight", 0x26, U16, Number),
    f("tmhm", 0x28, BitSet { bytes: 0x10 }, Number),
    f("type_tutors", 0x38, BitSet { bytes: 4 }, Number),
    f("special_tutors", 0x40, BitSet { bytes: 0x10 }, Number),
];

/// Friendlier names accepted in mod files.
pub const PERSONAL_ALIASES: &[(&str, &str)] = &[
    ("base_attack", "base_atk"),
    ("base_defense", "base_def"),
    ("base_speed", "base_spe"),
    ("base_sp_atk", "base_spa"),
    ("base_sp_attack", "base_spa"),
    ("base_sp_def", "base_spd"),
    ("base_sp_defense", "base_spd"),
    ("gender_ratio", "gender"),
];

pub const MOVE_SIZE: usize = 0x22;
pub const MOVE_FIELDS: &[Field] = &[
    f("type", 0x00, U8, Type),
    f("quality", 0x01, U8, Number),
    f("category", 0x02, U8, Number),
    f("power", 0x03, U8, Number),
    f("accuracy", 0x04, U8, Number),
    f("pp", 0x05, U8, Number),
    f("priority", 0x06, I8, Number),
    f("hit_min", 0x07, Bits8 { shift: 0, width: 4 }, Number),
    f("hit_max", 0x07, Bits8 { shift: 4, width: 4 }, Number),
    f("inflict", 0x08, U16, Number),
    f("inflict_chance", 0x0A, U8, Number),
    f("inflict_duration", 0x0B, U8, Number),
    f("turn_min", 0x0C, U8, Number),
    f("turn_max", 0x0D, U8, Number),
    f("crit_stage", 0x0E, U8, Number),
    f("flinch", 0x0F, U8, Number),
    f("effect", 0x10, U16, Number),
    f("recoil", 0x12, I8, Number),
    f("healing", 0x13, I8, Number),
    f("target", 0x14, U8, Number),
    f("stat1", 0x15, U8, Number),
    f("stat2", 0x16, U8, Number),
    f("stat3", 0x17, U8, Number),
    f("stat1_stage", 0x18, I8, Number),
    f("stat2_stage", 0x19, I8, Number),
    f("stat3_stage", 0x1A, I8, Number),
    f("stat1_chance", 0x1B, U8, Number),
    f("stat2_chance", 0x1C, U8, Number),
    f("stat3_chance", 0x1D, U8, Number),
    f("flags", 0x1E, U32, Number),
];

pub const ITEM_SIZE: usize = 0x24;
pub const ITEM_FIELDS: &[Field] = &[
    f("price", 0x00, U16Scaled(10), Number),
    f("held_effect", 0x02, U8, Number),
    f("held_argument", 0x03, U8, Number),
    f("natural_gift_effect", 0x04, U8, Number),
    f("fling_effect", 0x05, U8, Number),
    f("fling_power", 0x06, U8, Number),
    f("natural_gift_power", 0x07, U8, Number),
    f("packed", 0x08, U16, Number),
    f("effect_field", 0x0A, U8, Number),
    f("effect_battle", 0x0B, U8, Number),
    f("sort_index", 0x0F, U8, Number),
    f("cure_inflict", 0x10, U8, Number),
    f("ev_hp", 0x17, I8, Number),
    f("ev_atk", 0x18, I8, Number),
    f("ev_def", 0x19, I8, Number),
    f("ev_spe", 0x1A, I8, Number),
    f("ev_spa", 0x1B, I8, Number),
    f("ev_spd", 0x1C, I8, Number),
    f("heal_amount", 0x1D, U8, Number),
    f("pp_gain", 0x1E, U8, Number),
    f("friendship1", 0x1F, I8, Number),
    f("friendship2", 0x20, I8, Number),
    f("friendship3", 0x21, I8, Number),
];

pub const TRAINER_SIZE: usize = 0x18;
/// Fields a mod sets directly. `format` (bit 0 moves, bit 1 items) and the Pokémon count at
/// 0x07 follow the team.
pub const TRAINER_FIELDS: &[Field] = &[
    f("class", 0x02, U16, TrainerClass),
    f("battle_type", 0x06, U8, Number),
    f("item1", 0x08, U16, Item),
    f("item2", 0x0A, U16, Item),
    f("item3", 0x0C, U16, Item),
    f("item4", 0x0E, U16, Item),
    f("ai", 0x10, U8, Number),
    f("healer", 0x14, U8, Number),
    f("money", 0x15, U8, Number),
    f("prize", 0x16, U16, Item),
];

pub fn field<'a>(fields: &'a [Field], aliases: &[(&str, &str)], name: &str) -> Option<&'a Field> {
    let name = aliases.iter().find(|(a, _)| *a == name).map(|(_, n)| *n).unwrap_or(name);
    fields.iter().find(|f| f.name == name)
}

/// Read a scalar field (bit sets go through `get_bits`).
pub fn get(rec: &[u8], f: &Field) -> i64 {
    match f.ty {
        U8 => rec[f.off] as i64,
        I8 => rec[f.off] as i8 as i64,
        U16 => u16::from_le_bytes([rec[f.off], rec[f.off + 1]]) as i64,
        U32 => u32::from_le_bytes(rec[f.off..f.off + 4].try_into().unwrap()) as i64,
        Bits16 { shift, width } => (u16::from_le_bytes([rec[f.off], rec[f.off + 1]]) as i64 >> shift) & ((1 << width) - 1),
        Bits8 { shift, width } => (rec[f.off] as i64 >> shift) & ((1 << width) - 1),
        U16Scaled(s) => u16::from_le_bytes([rec[f.off], rec[f.off + 1]]) as i64 * s as i64,
        BitSet { .. } => 0,
    }
}

pub fn set(rec: &mut [u8], f: &Field, v: i64) -> Result<()> {
    let range = |lo: i64, hi: i64| -> Result<()> {
        if v < lo || v > hi {
            Err(Error::format(f.name, format!("{v} is out of range {lo}..={hi}")))
        } else {
            Ok(())
        }
    };
    match f.ty {
        U8 => {
            range(0, 0xFF)?;
            rec[f.off] = v as u8;
        }
        I8 => {
            range(-128, 127)?;
            rec[f.off] = v as i8 as u8;
        }
        U16 => {
            range(0, 0xFFFF)?;
            rec[f.off..f.off + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        U32 => {
            range(0, 0xFFFF_FFFF)?;
            rec[f.off..f.off + 4].copy_from_slice(&(v as u32).to_le_bytes());
        }
        Bits16 { shift, width } => {
            range(0, (1 << width) - 1)?;
            let mut w = u16::from_le_bytes([rec[f.off], rec[f.off + 1]]);
            let mask = (((1u32 << width) - 1) << shift) as u16;
            w = (w & !mask) | ((v as u16) << shift);
            rec[f.off..f.off + 2].copy_from_slice(&w.to_le_bytes());
        }
        Bits8 { shift, width } => {
            range(0, (1 << width) - 1)?;
            let mask = (((1u16 << width) - 1) << shift) as u8;
            rec[f.off] = (rec[f.off] & !mask) | ((v as u8) << shift);
        }
        U16Scaled(s) => {
            range(0, 0xFFFF * s as i64)?;
            if v % s as i64 != 0 {
                return Err(Error::format(f.name, format!("{v} is not a multiple of {s}")));
            }
            rec[f.off..f.off + 2].copy_from_slice(&((v / s as i64) as u16).to_le_bytes());
        }
        BitSet { .. } => return Err(Error::format(f.name, "is a list of bit numbers")),
    }
    Ok(())
}

pub fn get_bits(rec: &[u8], f: &Field) -> Vec<u32> {
    let BitSet { bytes } = f.ty else { return Vec::new() };
    (0..bytes as u32 * 8).filter(|i| rec[f.off + (*i / 8) as usize] & (1 << (i % 8)) != 0).collect()
}

pub fn set_bits(rec: &mut [u8], f: &Field, bits: &[u32]) -> Result<()> {
    let BitSet { bytes } = f.ty else { return Err(Error::format(f.name, "is not a bit set")) };
    rec[f.off..f.off + bytes].fill(0);
    for &b in bits {
        if b as usize >= bytes * 8 {
            return Err(Error::format(f.name, format!("bit {b} is past {}", bytes * 8 - 1)));
        }
        rec[f.off + b as usize / 8] |= 1 << (b % 8);
    }
    Ok(())
}

// ------------------------------------------------------------------- variable records

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelMove {
    pub level: u16,
    pub mv: u16,
}

/// Level-up learnset: (move, level) pairs, ended by 0xFFFFFFFF.
pub fn parse_learnset(b: &[u8]) -> Result<Vec<LevelMove>> {
    let mut out = Vec::new();
    for c in b.chunks_exact(4) {
        if c == [0xFF; 4] {
            return Ok(out);
        }
        out.push(LevelMove { mv: u16::from_le_bytes([c[0], c[1]]), level: u16::from_le_bytes([c[2], c[3]]) });
    }
    Err(Error::format("learnset", "no 0xFFFFFFFF terminator"))
}

pub fn write_learnset(l: &[LevelMove]) -> Vec<u8> {
    let mut out = Vec::with_capacity(l.len() * 4 + 4);
    for m in l {
        out.extend_from_slice(&m.mv.to_le_bytes());
        out.extend_from_slice(&m.level.to_le_bytes());
    }
    out.extend_from_slice(&[0xFF; 4]);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Evolution {
    pub method: u16,
    pub argument: u16,
    pub species: u16,
}

pub const EVOLUTION_SLOTS: usize = 8;

pub fn parse_evolutions(b: &[u8]) -> Result<Vec<Evolution>> {
    if b.len() != EVOLUTION_SLOTS * 6 {
        return Err(Error::format("evolutions", format!("{} bytes, expected 0x30", b.len())));
    }
    Ok(b.chunks_exact(6)
        .map(|c| Evolution {
            method: u16::from_le_bytes([c[0], c[1]]),
            argument: u16::from_le_bytes([c[2], c[3]]),
            species: u16::from_le_bytes([c[4], c[5]]),
        })
        .collect())
}

pub fn write_evolutions(e: &[Evolution]) -> Result<Vec<u8>> {
    if e.len() > EVOLUTION_SLOTS {
        return Err(Error::format("evolutions", format!("{} given, at most {EVOLUTION_SLOTS}", e.len())));
    }
    let mut out = Vec::with_capacity(0x30);
    for i in 0..EVOLUTION_SLOTS {
        let x = e.get(i).copied().unwrap_or_default();
        out.extend_from_slice(&x.method.to_le_bytes());
        out.extend_from_slice(&x.argument.to_le_bytes());
        out.extend_from_slice(&x.species.to_le_bytes());
    }
    Ok(out)
}

/// One Pokémon of a trainer's team.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrainerMon {
    pub iv: u8,
    /// ability << 4 | flag << 3 | gender (as stored).
    pub pid_byte: u8,
    pub level: u16,
    pub species: u16,
    pub form: u16,
    pub item: Option<u16>,
    pub moves: Option<[u16; 4]>,
}

pub fn trainer_flags(rec: &[u8]) -> (bool, bool) {
    let format = u16_at(rec, 0).unwrap_or(0);
    (format & 2 != 0, format & 1 != 0)
}

pub fn parse_team(b: &[u8], count: usize, has_item: bool, has_moves: bool) -> Result<Vec<TrainerMon>> {
    let size = 8 + if has_item { 2 } else { 0 } + if has_moves { 8 } else { 0 };
    if count == 0 {
        return Ok(Vec::new());
    }
    if b.len() < size * count {
        return Err(Error::format("trainer team", format!("{} bytes for {count} Pokémon of {size}", b.len())));
    }
    let mut out = Vec::new();
    for i in 0..count {
        let c = &b[i * size..];
        let mut p = 8;
        let item = has_item.then(|| {
            p += 2;
            u16::from_le_bytes([c[8], c[9]])
        });
        let moves = has_moves.then(|| {
            let mut m = [0u16; 4];
            for (k, mv) in m.iter_mut().enumerate() {
                *mv = u16::from_le_bytes([c[p + k * 2], c[p + k * 2 + 1]]);
            }
            m
        });
        out.push(TrainerMon {
            iv: c[0],
            pid_byte: c[1],
            level: u16::from_le_bytes([c[2], c[3]]),
            species: u16::from_le_bytes([c[4], c[5]]),
            form: u16::from_le_bytes([c[6], c[7]]),
            item,
            moves,
        });
    }
    Ok(out)
}

pub fn write_team(team: &[TrainerMon], has_item: bool, has_moves: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for m in team {
        out.push(m.iv);
        out.push(m.pid_byte);
        out.extend_from_slice(&m.level.to_le_bytes());
        out.extend_from_slice(&m.species.to_le_bytes());
        out.extend_from_slice(&m.form.to_le_bytes());
        if has_item {
            out.extend_from_slice(&m.item.unwrap_or(0).to_le_bytes());
        }
        if has_moves {
            for mv in m.moves.unwrap_or([0; 4]) {
                out.extend_from_slice(&mv.to_le_bytes());
            }
        }
    }
    out
}

// ------------------------------------------------------------------------- encounters

/// Wild encounter groups of an ORAS zone, in table order, with their slot counts.
pub const ENCOUNTER_GROUPS: &[(&str, usize)] = &[
    ("grass", 12),
    ("tall_grass", 12),
    ("swarm", 3),
    ("surf", 5),
    ("rock_smash", 5),
    ("old_rod", 3),
    ("good_rod", 3),
    ("super_rod", 3),
    ("horde1", 5),
    ("horde2", 5),
    ("horde3", 5),
];
pub const ENCOUNTER_TABLE: usize = 0xF6;
pub const ENCOUNTER_SLOTS_BYTES: usize = 0xF4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Slot {
    pub species: u16,
    pub form: u8,
    pub min: u8,
    pub max: u8,
}

pub fn parse_slot(c: &[u8]) -> Slot {
    let w = u16::from_le_bytes([c[0], c[1]]);
    Slot { species: w & 0x7FF, form: (w >> 11) as u8, min: c[2], max: c[3] }
}

pub fn write_slot(s: &Slot) -> [u8; 4] {
    let w = (s.species & 0x7FF) | (s.form as u16) << 11;
    let b = w.to_le_bytes();
    [b[0], b[1], s.min, s.max]
}

/// Offset of the encounter table in a decompressed zone file, if the zone has one.
pub fn zone_encounter_offset(zone: &[u8]) -> Option<usize> {
    let start = crate::error::u32_at(zone, 0x10)? as usize + 0xE;
    let end = crate::error::u32_at(zone, 0x14)? as usize;
    (end >= start + ENCOUNTER_TABLE && zone.len() >= start + ENCOUNTER_TABLE).then_some(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_get_set() {
        let mut rec = vec![0u8; PERSONAL_SIZE];
        let spe = field(PERSONAL_FIELDS, PERSONAL_ALIASES, "base_speed").unwrap();
        set(&mut rec, spe, 70).unwrap();
        assert_eq!(rec[3], 70);
        let ev = field(PERSONAL_FIELDS, &[], "ev_spa").unwrap();
        set(&mut rec, ev, 2).unwrap();
        assert_eq!(get(&rec, ev), 2);
        assert!(set(&mut rec, ev, 4).is_err());
        let tm = field(PERSONAL_FIELDS, &[], "tmhm").unwrap();
        set_bits(&mut rec, tm, &[0, 9, 127]).unwrap();
        assert_eq!(get_bits(&rec, tm), vec![0, 9, 127]);
        let mut item = vec![0u8; ITEM_SIZE];
        let price = field(ITEM_FIELDS, &[], "price").unwrap();
        set(&mut item, price, 4800).unwrap();
        assert_eq!(get(&item, price), 4800);
        assert!(set(&mut item, price, 4805).is_err());
    }

    #[test]
    fn variable_records_round_trip() {
        let l = vec![LevelMove { level: 1, mv: 10 }, LevelMove { level: 7, mv: 52 }];
        assert_eq!(parse_learnset(&write_learnset(&l)).unwrap(), l);
        let e = vec![Evolution { method: 4, argument: 16, species: 256 }];
        let b = write_evolutions(&e).unwrap();
        assert_eq!(parse_evolutions(&b).unwrap()[0], e[0]);
        let team = vec![TrainerMon { iv: 0, pid_byte: 0, level: 5, species: 261, form: 0, item: Some(1), moves: Some([33, 0, 0, 0]) }];
        assert_eq!(parse_team(&write_team(&team, true, true), 1, true, true).unwrap(), team);
        let s = Slot { species: 263, form: 1, min: 2, max: 4 };
        assert_eq!(parse_slot(&write_slot(&s)), s);
    }
}

// ------------------------------------------------------------------------- schema

fn ty_name(t: Ty) -> String {
    match t {
        U8 => "u8 (0-255)".into(),
        I8 => "s8 (-128-127)".into(),
        U16 => "u16 (0-65535)".into(),
        U32 => "u32".into(),
        Bits16 { width, .. } | Bits8 { width, .. } => format!("{width}-bit (0-{})", (1u32 << width) - 1),
        U16Scaled(s) => format!("u16 x{s} (multiple of {s})"),
        BitSet { bytes } => format!("list of bit numbers 0-{}", bytes * 8 - 1),
    }
}

fn ref_name(r: Ref) -> Option<&'static str> {
    match r {
        Ref::Number => None,
        Ref::Species => Some("species"),
        Ref::Move => Some("move"),
        Ref::Item => Some("item"),
        Ref::Ability => Some("ability"),
        Ref::Type => Some("type"),
        Ref::TrainerClass => Some("trainer class"),
    }
}

fn fields_json(fields: &[Field], aliases: &[(&str, &str)]) -> serde_json::Value {
    fields
        .iter()
        .map(|f| {
            let al: Vec<&str> = aliases.iter().filter(|(_, n)| *n == f.name).map(|(a, _)| *a).collect();
            serde_json::json!({
                "name": f.name, "offset": f.off, "type": ty_name(f.ty),
                "names": ref_name(f.refers), "aliases": al,
            })
        })
        .collect()
}

/// What a data mod can edit, for the documentation site (`oras-mod schema`).
pub fn schema() -> serde_json::Value {
    use serde_json::json;
    json!({
        "tables": [
            {"section": "pokemon", "key": "species name or number; name#form for a form", "garc": PERSONAL,
             "record": PERSONAL_SIZE, "what": "Personal data: base stats, types, abilities, items, growth, TM/HM and tutor sets",
             "fields": fields_json(PERSONAL_FIELDS, PERSONAL_ALIASES)},
            {"section": "pokemon", "key": "learnset = [{ level, move }]", "garc": LEVELUP, "record": null,
             "what": "Level-up moves: the whole list is replaced", "fields": []},
            {"section": "pokemon", "key": "evolutions = [{ method, species, level | item | move | argument }]", "garc": EVOLUTION,
             "record": EVOLUTION_SLOTS * 6, "what": "Evolutions: up to 8 per species", "fields": []},
            {"section": "move", "key": "move name or number", "garc": MOVES, "record": MOVE_SIZE,
             "what": "Moves (one WD pack in entry 0)", "fields": fields_json(MOVE_FIELDS, &[])},
            {"section": "item", "key": "item name or number", "garc": ITEMS, "record": ITEM_SIZE,
             "what": "Items", "fields": fields_json(ITEM_FIELDS, &[])},
            {"section": "trainer", "key": "trainer number", "garc": TRDATA, "record": TRAINER_SIZE,
             "what": "Trainers; team = [{ species, level, form, iv, ability, gender, item, moves }] goes to a/0/3/8",
             "fields": fields_json(TRAINER_FIELDS, &[])},
            {"section": "encounter", "key": "zone number", "garc": ENCDATA, "record": ENCOUNTER_TABLE,
             "what": "Wild encounters: give whole groups of { species, min, max, form }",
             "fields": ENCOUNTER_GROUPS.iter().map(|(g, n)| json!({"name": g, "offset": null, "type": format!("{n} slots"), "names": "species", "aliases": []})).collect::<Vec<_>>()},
        ],
        "text": {
            "game": "a/0/7/(1 + language)", "story": "a/0/8/(1 + language)",
            "languages": ["ja (kana)", "ja-kanji", "en", "fr", "it", "de", "es", "ko"],
            "files": [
                [text_ids::MOVES, "Move names"], [16, "Move descriptions"], [text_ids::TYPES, "Type names"],
                [text_ids::TRAINER_CLASSES, "Trainer classes"], [text_ids::TRAINER_NAMES, "Trainer names"],
                [23, "Trainer battle text"], [text_ids::ABILITIES, "Ability names"], [text_ids::NATURES, "Natures"],
                [90, "Location names"], [text_ids::SPECIES, "Species names"], [text_ids::ITEMS, "Item names"],
                [117, "Item descriptions"],
            ],
        },
    })
}
