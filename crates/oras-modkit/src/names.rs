//! Names for mod files (`torchic`, `ember`, `rare-candy`), read from the player's own game
//! text, so no name list ships with the kit.

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::tables::{text_ids, Ref};
use crate::text::TextFile;
use crate::Garc;

/// Lower-case, without spaces or punctuation; ♀/♂ become f/m and accents are dropped.
pub fn normalize(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '♀' => out.push('f'),
            '♂' => out.push('m'),
            'é' | 'É' | 'è' | 'ê' => out.push('e'),
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

#[derive(Debug, Default)]
pub struct NameTable {
    by_name: HashMap<String, u16>,
    names: Vec<String>,
}

impl NameTable {
    pub fn from_lines(lines: &[String]) -> Self {
        let mut t = NameTable { by_name: HashMap::new(), names: lines.to_vec() };
        for (i, l) in lines.iter().enumerate() {
            let n = normalize(l);
            if !n.is_empty() {
                // first wins: later duplicates (unused "???" entries) do not shadow it
                t.by_name.entry(n).or_insert(i as u16);
            }
        }
        t
    }

    pub fn get(&self, name: &str) -> Option<u16> {
        self.by_name.get(&normalize(name)).copied()
    }

    pub fn name(&self, i: u16) -> Option<&str> {
        self.names.get(i as usize).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Names {
    pub species: NameTable,
    pub moves: NameTable,
    pub items: NameTable,
    pub abilities: NameTable,
    pub types: NameTable,
    pub trainer_classes: NameTable,
}

impl Names {
    pub fn from_game_text(garc: &Garc) -> Result<Self> {
        let table = |i: usize| -> Result<NameTable> {
            let f = garc.file(i).ok_or_else(|| Error::format("game text", format!("no file {i}")))?;
            let t = TextFile::parse(f)?;
            let lines: Vec<String> = (0..t.lines.len()).map(|k| t.get(k).unwrap_or_default()).collect();
            Ok(NameTable::from_lines(&lines))
        };
        Ok(Names {
            species: table(text_ids::SPECIES)?,
            moves: table(text_ids::MOVES)?,
            items: table(text_ids::ITEMS)?,
            abilities: table(text_ids::ABILITIES)?,
            types: table(text_ids::TYPES)?,
            trainer_classes: table(text_ids::TRAINER_CLASSES)?,
        })
    }

    fn table(&self, r: Ref) -> Option<(&NameTable, &'static str)> {
        Some(match r {
            Ref::Number => return None,
            Ref::Species => (&self.species, "species"),
            Ref::Move => (&self.moves, "move"),
            Ref::Item => (&self.items, "item"),
            Ref::Ability => (&self.abilities, "ability"),
            Ref::Type => (&self.types, "type"),
            Ref::TrainerClass => (&self.trainer_classes, "trainer class"),
        })
    }

    /// A TOML value as a number: an integer, or a name of the kind the field refers to.
    pub fn resolve(&self, r: Ref, v: &toml::Value) -> Result<i64> {
        match v {
            toml::Value::Integer(i) => Ok(*i),
            toml::Value::Boolean(b) => Ok(*b as i64),
            toml::Value::String(s) => {
                if let Ok(n) = s.parse::<i64>() {
                    return Ok(n);
                }
                let (t, what) = self.table(r).ok_or_else(|| Error::format("value", format!("'{s}': expected a number")))?;
                t.get(s).map(|n| n as i64).ok_or_else(|| Error::format("value", format!("no {what} named '{s}' in the game text")))
            }
            other => Err(Error::format("value", format!("{other}: expected a number or a name"))),
        }
    }
}
