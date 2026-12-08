//! Round trips on the player's own dump: every table is read and written back unchanged, and
//! must come out byte for byte. Set ORAS_BASE (decrypted .3ds/.cci/.cia, or an extracted
//! folder) and ORAS_UPDATE (the v1.4 update CIA); without them these tests do nothing.
//! Nothing is written outside the system temp folder.

use std::path::PathBuf;
use std::sync::OnceLock;

use oras_modkit::garc::{pack_mini, unpack_mini};
use oras_modkit::tables::{self as t, Language};
use oras_modkit::{build, discover, lz11, BuildOptions, Garc, GameFiles, TextFile};

fn game() -> Option<&'static GameFiles> {
    static G: OnceLock<Option<GameFiles>> = OnceLock::new();
    G.get_or_init(|| {
        let base = std::env::var_os("ORAS_BASE")?;
        let update = std::env::var_os("ORAS_UPDATE");
        let g = GameFiles::open(base.as_ref(), update.as_deref().map(|u| u.as_ref())).expect("open the dump");
        Some(g)
    })
    .as_ref()
}

macro_rules! need_game {
    () => {
        match game() {
            Some(g) => g,
            None => {
                eprintln!("ORAS_BASE/ORAS_UPDATE not set: skipped");
                return;
            }
        }
    };
}

fn garc(g: &GameFiles, path: &str) -> (Vec<u8>, Garc) {
    let raw = g.read_required(path).unwrap();
    let garc = Garc::parse(&raw).unwrap();
    assert!(garc.write() == raw, "{path}: GARC does not rebuild byte for byte");
    (raw, garc)
}

#[test]
fn garcs_rebuild_identically() {
    let g = need_game!();
    for p in [t::PERSONAL, t::LEVELUP, t::EVOLUTION, t::MOVES, t::ITEMS, t::TRDATA, t::TRPOKE, t::ENCDATA] {
        garc(g, p);
    }
}

#[test]
fn personal_records() {
    let g = need_game!();
    let (_, p) = garc(g, t::PERSONAL);
    let n = p.entries.len() - 1;
    let whole: Vec<u8> = (0..n).flat_map(|i| p.file(i).unwrap().to_vec()).collect();
    assert_eq!(whole, p.file(n).unwrap(), "last entry is the whole table");
    for i in 0..n {
        let rec = p.file(i).unwrap();
        assert_eq!(rec.len(), t::PERSONAL_SIZE);
        let mut copy = rec.to_vec();
        for f in t::PERSONAL_FIELDS {
            match f.ty {
                t::Ty::BitSet { .. } => t::set_bits(&mut copy, f, &t::get_bits(rec, f)).unwrap(),
                _ => t::set(&mut copy, f, t::get(rec, f)).unwrap(),
            }
        }
        assert_eq!(copy, rec, "personal {i}: get/set of every field changes nothing");
    }
}

#[test]
fn learnsets_and_evolutions() {
    let g = need_game!();
    let (_, l) = garc(g, t::LEVELUP);
    for i in 0..l.entries.len() {
        let b = l.file(i).unwrap();
        assert_eq!(t::write_learnset(&t::parse_learnset(b).unwrap()), b, "learnset {i}");
    }
    let (_, e) = garc(g, t::EVOLUTION);
    for i in 0..e.entries.len() {
        let b = e.file(i).unwrap();
        assert_eq!(t::write_evolutions(&t::parse_evolutions(b).unwrap()).unwrap(), b, "evolutions {i}");
    }
}

#[test]
fn moves_and_items() {
    let g = need_game!();
    let (_, m) = garc(g, t::MOVES);
    let wd = m.file(0).unwrap();
    let moves = unpack_mini(wd, b"WD").unwrap();
    assert_eq!(pack_mini(&moves, b"WD"), wd, "WD pack rebuilds");
    for (i, mv) in moves.iter().enumerate() {
        assert!(mv.len() >= t::MOVE_SIZE, "move {i}");
        let mut copy = mv.clone();
        for f in t::MOVE_FIELDS {
            t::set(&mut copy, f, t::get(mv, f)).unwrap();
        }
        assert_eq!(&copy, mv);
    }
    let (_, it) = garc(g, t::ITEMS);
    for i in 0..it.entries.len() {
        let rec = it.file(i).unwrap();
        assert_eq!(rec.len(), t::ITEM_SIZE, "item {i}");
        let mut copy = rec.to_vec();
        for f in t::ITEM_FIELDS {
            t::set(&mut copy, f, t::get(rec, f)).unwrap();
        }
        assert_eq!(copy, rec);
    }
}

#[test]
fn trainers() {
    let g = need_game!();
    let (_, d) = garc(g, t::TRDATA);
    let (_, p) = garc(g, t::TRPOKE);
    let mut checked = 0;
    for i in 0..d.entries.len() {
        let rec = d.file(i).unwrap();
        if rec.len() != t::TRAINER_SIZE {
            continue; // entry 0 is a 0x10-byte placeholder
        }
        let (item, moves) = t::trainer_flags(rec);
        let count = rec[7] as usize;
        let team = p.file(i).unwrap();
        let mons = t::parse_team(team, count, item, moves).unwrap();
        assert_eq!(t::write_team(&mons, item, moves), team, "trainer {i} team");
        checked += 1;
    }
    assert!(checked > 900);
}

#[test]
fn encounters() {
    let g = need_game!();
    let (_, e) = garc(g, t::ENCDATA);
    let en = e.file(e.entries.len() - 1).unwrap();
    assert_eq!(&en[..2], b"EN");
    let mut with_tables = 0;
    for z in 0..e.entries.len() - 2 {
        let d = lz11::decompress(e.file(z).unwrap()).unwrap();
        assert_eq!(lz11::decompress(&lz11::compress(&d)).unwrap(), d, "zone {z} recompresses");
        if let Some(off) = t::zone_encounter_offset(&d) {
            with_tables += 1;
            let eo = u32::from_le_bytes(en[(z + 1) * 4..(z + 2) * 4].try_into().unwrap()) as usize + 0xE;
            assert_eq!(&en[eo..eo + t::ENCOUNTER_SLOTS_BYTES], &d[off..off + t::ENCOUNTER_SLOTS_BYTES], "zone {z} EN copy");
            for k in 0..t::ENCOUNTER_SLOTS_BYTES / 4 {
                let s = &d[off + k * 4..off + k * 4 + 4];
                assert_eq!(t::write_slot(&t::parse_slot(s)), s);
            }
        }
    }
    assert_eq!(with_tables, 150);
}

#[test]
fn text_files() {
    let g = need_game!();
    for path in [Language::English.game_text(), Language::English.story_text()] {
        let (_, garc) = garc(g, &path);
        for i in 0..garc.entries.len() {
            let b = garc.file(i).unwrap();
            let tf = TextFile::parse(b).unwrap_or_else(|e| panic!("{path} file {i}: {e}"));
            assert!(tf.write() == b, "{path} file {i}: text does not rebuild");
            // and through the text form: every line read as a string and set back
            let mut again = tf.clone();
            for l in 0..tf.lines.len() {
                let s = tf.get(l).unwrap();
                let units = oras_modkit::text::string_to_units(&s).unwrap();
                assert_eq!(units, tf.lines[l].units, "{path} file {i} line {l}: '{s}'");
                again.lines[l].units = units;
            }
            assert!(again.write() == b);
        }
    }
}

#[test]
fn example_mods_build() {
    let g = need_game!();
    let mods = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/mods");
    let (list, _) = discover(&mods, g.game).unwrap();
    let out = std::env::temp_dir().join(format!("oras-modkit-examples-{}", std::process::id()));
    let r = build(g, &list, &out, BuildOptions { deny_conflicts: true }).unwrap();
    let romfs = PathBuf::from(&r.output).join("romfs");
    let p = Garc::parse(&std::fs::read(romfs.join(t::PERSONAL)).unwrap()).unwrap();
    assert_eq!(p.file(255).unwrap()[3], 70, "Torchic base speed");
    let l = Garc::parse(&std::fs::read(romfs.join(t::LEVELUP)).unwrap()).unwrap();
    let ls = t::parse_learnset(l.file(255).unwrap()).unwrap();
    assert_eq!(ls[3], t::LevelMove { level: 9, mv: 24 }, "Double Kick at 9");
    let txt = Garc::parse(&std::fs::read(romfs.join(Language::English.game_text())).unwrap()).unwrap();
    assert_eq!(TextFile::parse(txt.file(14).unwrap()).unwrap().get(52).unwrap(), "Cinder");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn code_patch_by_mapping_name() {
    let g = need_game!();
    let root = std::env::temp_dir().join(format!("oras-modkit-code-{}", std::process::id()));
    let m = root.join("mods/shiny");
    std::fs::create_dir_all(m.join("code")).unwrap();
    std::fs::write(m.join("mod.toml"), "id = \"shiny\"\nname = \"s\"\nauthor = \"t\"\nversion = \"1\"\ngame = \"both\"\n").unwrap();
    std::fs::write(
        m.join("code/shiny.toml"),
        "game_version = \"1.4\"\n[[patch]]\ntarget = \"kIsShiny\"\nreplace = \"01 00 A0 E3 1E FF 2F E1\"\n",
    )
    .unwrap();
    let (list, _) = discover(&root.join("mods"), g.game).unwrap();
    let r = build(g, &list, &root.join("out"), BuildOptions::default()).unwrap();
    let ips = std::fs::read(PathBuf::from(&r.output).join("code.ips")).unwrap();
    // kIsShiny is 0x00168F48 in both games: code.bin offset 0x068F48
    assert_eq!(&ips[5..10], &[0x06, 0x8F, 0x48, 0x00, 0x08]);
    let _ = std::fs::remove_dir_all(&root);
}
