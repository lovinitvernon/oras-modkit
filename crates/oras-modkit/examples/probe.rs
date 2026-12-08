//! Print the shape of the player's GARCs (counts and sizes only, never bytes).
//!     cargo run --example probe -- <base.3ds> <update.cia> [garc path...]
use oras_modkit::{lz11, Garc, GameFiles, TextFile};
use std::collections::BTreeMap;

fn main() -> oras_modkit::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let g = GameFiles::open(a[0].as_ref(), a.get(1).map(|s| s.as_ref()))?;
    println!("game: {}", g.game.label());
    let list = g.list()?;
    println!("romfs files: {}", list.len());
    for path in &a[2..] {
        let raw = g.read_required(path)?;
        let garc = Garc::parse(&raw)?;
        let same = garc.write() == raw;
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        let (mut multi, mut lz, mut text) = (0, 0, 0);
        for e in &garc.entries {
            if e.files.len() != 1 {
                multi += 1;
            }
            for f in &e.files {
                *sizes.entry(f.len()).or_default() += 1;
                if lz11::is_lz11(f) && lz11::decompress(f).is_ok() {
                    lz += 1;
                }
                if TextFile::parse(f).map(|t| t.write() == *f).unwrap_or(false) {
                    text += 1;
                }
            }
        }
        let common: Vec<_> = {
            let mut v: Vec<_> = sizes.iter().collect();
            v.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
            v.into_iter().take(6).map(|(s, n)| format!("{s:#x}x{n}")).collect()
        };
        println!(
            "{path}: v{:x} align {} pad {:#x} entries {} multi {} lz11? {} text-rt {} rewrite-identical {} sizes {:?}",
            garc.version, garc.align, garc.pad_byte, garc.entries.len(), multi, lz, text, same, common
        );
    }
    Ok(())
}
