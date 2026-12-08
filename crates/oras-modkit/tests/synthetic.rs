//! Mod building on a small made-up game (no game files needed): data edits, text, conflicts,
//! dependencies, asset refusal, BPS assets and code patches.

use std::path::{Path, PathBuf};

use oras_modkit::garc::{Garc, GarcEntry};
use oras_modkit::tables::{self as t, Language};
use oras_modkit::text::{string_to_units, Line, TextFile};
use oras_modkit::{build, discover, BuildOptions, Game, GameFiles};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oras-modkit-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn text_file(lines: &[&str]) -> Vec<u8> {
    TextFile {
        lines: lines
            .iter()
            .map(|l| Line { units: string_to_units(l).unwrap(), after: vec![], flags: 0, padding: vec![] })
            .collect(),
        trailer: vec![],
    }
    .write()
}

fn garc(files: Vec<Vec<u8>>) -> Vec<u8> {
    Garc { version: 0x400, align: 4, pad_byte: 0xFF, entries: files.into_iter().map(|f| GarcEntry { vector: 1, files: vec![f] }).collect() }
        .write()
}

fn write(root: &Path, rel: &str, b: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

/// A game with 3 species (Egg, Torchic, Combusken), 3 moves, the matching text, and a
/// 0x2000-byte code.bin whose .text starts at 0x100000.
fn fake_game(root: &Path) -> GameFiles {
    let romfs = root.join("romfs");
    let mut text = vec![text_file(&["x"]); 120];
    text[t::text_ids::SPECIES] = text_file(&["Egg", "Torchic", "Combusken"]);
    text[t::text_ids::MOVES] = text_file(&["—", "Scratch", "Ember", "Double Kick"]);
    text[t::text_ids::ITEMS] = text_file(&["None", "Potion"]);
    text[t::text_ids::ABILITIES] = text_file(&["—", "Blaze", "Speed Boost"]);
    text[t::text_ids::TYPES] = text_file(&["Normal", "Fire"]);
    text[t::text_ids::TRAINER_CLASSES] = text_file(&["Youngster"]);
    write(&romfs, &Language::English.game_text(), &garc(text));
    let mut personal: Vec<Vec<u8>> = (0..3).map(|i| vec![i as u8; t::PERSONAL_SIZE]).collect();
    personal.push(personal.concat());
    write(&romfs, t::PERSONAL, &garc(personal));
    write(&romfs, t::LEVELUP, &garc((0..3).map(|_| t::write_learnset(&[t::LevelMove { level: 1, mv: 1 }])).collect()));
    write(&romfs, "sound/se.bin", b"original sound effect bank");
    GameFiles::from_parts(Game::As, vec![0u8; 0x2000], None, romfs)
}

fn add_mod(mods: &Path, id: &str, order: i64, deps: &[&str], files: &[(&str, &[u8])]) {
    let d = mods.join(id);
    let deps: Vec<String> = deps.iter().map(|d| format!("\"{d}\"")).collect();
    write(
        &d,
        "mod.toml",
        format!(
            "id = \"{id}\"\nname = \"{id}\"\nauthor = \"test\"\nversion = \"1.0\"\ngame = \"both\"\nload_order = {order}\ndependencies = [{}]\n",
            deps.join(", ")
        )
        .as_bytes(),
    );
    for (rel, b) in files {
        write(&d, rel, b);
    }
}

fn out_file(out: &Path, rel: &str) -> Vec<u8> {
    std::fs::read(out.join("luma/titles/000400000011C500/romfs").join(rel)).unwrap()
}

#[test]
fn data_and_text_edits_apply() {
    let root = tmp("data");
    let game = fake_game(&root);
    let mods = root.join("mods");
    add_mod(
        &mods,
        "buff",
        0,
        &[],
        &[(
            "data/p.toml",
            br#"
[pokemon.torchic]
base_speed = 70
type2 = "Fire"
ability2 = "Speed Boost"
tmhm = [0, 5]
learnset = [{ level = 1, move = "Scratch" }, { level = 9, move = "Double Kick" }]

[text.game.98]
1 = "Pyrochick"
"#,
        )],
    );
    let (list, _) = discover(&mods, Game::As).unwrap();
    let out = root.join("out");
    let report = build(&game, &list, &out, BuildOptions::default()).unwrap();
    assert!(report.conflicts.is_empty());

    let p = Garc::parse(&out_file(&out, t::PERSONAL)).unwrap();
    let rec = p.file(1).unwrap();
    assert_eq!(rec[3], 70);
    assert_eq!(rec[7], 1);
    assert_eq!(rec[0x19], 2);
    assert_eq!(rec[0x28], 0b100001);
    // the whole-table entry follows the edited record
    assert_eq!(&p.file(3).unwrap()[t::PERSONAL_SIZE..2 * t::PERSONAL_SIZE], rec);

    let l = Garc::parse(&out_file(&out, t::LEVELUP)).unwrap();
    assert_eq!(t::parse_learnset(l.file(1).unwrap()).unwrap()[1], t::LevelMove { level: 9, mv: 3 });

    let txt = Garc::parse(&out_file(&out, &Language::English.game_text())).unwrap();
    assert_eq!(TextFile::parse(txt.file(98).unwrap()).unwrap().get(1).unwrap(), "Pyrochick");
    // only changed files are written
    assert_eq!(report.romfs_files.len(), 3);
}

#[test]
fn conflicts_are_reported_or_denied() {
    let root = tmp("conflict");
    let game = fake_game(&root);
    let mods = root.join("mods");
    add_mod(&mods, "a", 0, &[], &[("data/x.toml", b"[pokemon.torchic]\nbase_speed = 60\nbase_hp = 50\n")]);
    add_mod(&mods, "b", 1, &[], &[("data/x.toml", b"[pokemon.torchic]\nbase_speed = 80\n")]);
    let (list, _) = discover(&mods, Game::As).unwrap();
    let out = root.join("out");
    let r = build(&game, &list, &out, BuildOptions::default()).unwrap();
    assert_eq!(r.conflicts.len(), 1);
    assert_eq!(r.conflicts[0].what, "personal/1/base_spe");
    assert_eq!((r.conflicts[0].first.as_str(), r.conflicts[0].second.as_str()), ("a", "b"));
    let rec = Garc::parse(&out_file(&out, t::PERSONAL)).unwrap().file(1).unwrap().to_vec();
    assert_eq!((rec[0], rec[3]), (50, 80), "different fields merge; the later mod wins the shared one");

    let err = build(&game, &list, &root.join("out2"), BuildOptions { deny_conflicts: true }).unwrap_err();
    assert!(err.to_string().contains("conflicts with 'a'"), "{err}");
}

#[test]
fn whole_file_and_data_edit_conflict() {
    let root = tmp("fileconf");
    let game = fake_game(&root);
    let mods = root.join("mods");
    add_mod(&mods, "a", 0, &[], &[("data/x.toml", b"[pokemon.torchic]\nbase_hp = 50\n")]);
    add_mod(&mods, "b", 1, &[], &[("assets/a/1/9/5", b"a whole new personal file")]);
    let (list, _) = discover(&mods, Game::As).unwrap();
    let r = build(&game, &list, &root.join("out"), BuildOptions::default()).unwrap();
    assert_eq!(r.conflicts[0].what, "file:a/1/9/5");
}

#[test]
fn dependencies_must_load_first() {
    let root = tmp("deps");
    let mods = root.join("mods");
    add_mod(&mods, "base", 5, &[], &[]);
    add_mod(&mods, "addon", 1, &["base"], &[]);
    let err = discover(&mods, Game::As).unwrap_err();
    assert!(err.to_string().contains("lower load_order"), "{err}");
    add_mod(&mods, "other", 9, &["missing"], &[]);
}

#[test]
fn unmodified_game_files_are_refused() {
    let root = tmp("refuse");
    let game = fake_game(&root);
    let mods = root.join("mods");
    // same bytes as the game's sound/se.bin, under another name
    add_mod(&mods, "copy", 0, &[], &[("assets/sound/renamed.bin", b"original sound effect bank")]);
    let (list, _) = discover(&mods, Game::As).unwrap();
    let err = build(&game, &list, &root.join("out"), BuildOptions::default()).unwrap_err();
    assert!(err.to_string().contains("unmodified copy of the game file sound/se.bin"), "{err}");
}

#[test]
fn bps_assets_patch_the_original() {
    let root = tmp("bps");
    let game = fake_game(&root);
    let mods = root.join("mods");
    let patch = make_bps(b"original sound effect bank", b"louder sound effect bank");
    add_mod(&mods, "snd", 0, &[], &[("assets/sound/se.bin.bps", &patch)]);
    let (list, _) = discover(&mods, Game::As).unwrap();
    let out = root.join("out");
    build(&game, &list, &out, BuildOptions::default()).unwrap();
    assert_eq!(out_file(&out, "sound/se.bin"), b"louder sound effect bank");
}

#[test]
fn code_patches_write_ips_and_check_overlaps() {
    let root = tmp("code");
    let game = fake_game(&root);
    let mods = root.join("mods");
    add_mod(
        &mods,
        "p1",
        0,
        &[],
        &[(
            "code/c.toml",
            b"game_version = \"1.4\"\n[[patch]]\naddress = 0x100100\nreplace = \"01 00 A0 E3 1E FF 2F E1\"\n",
        )],
    );
    add_mod(
        &mods,
        "p2",
        1,
        &[],
        &[
            ("code/hook.bin", &[0x1E, 0xFF, 0x2F, 0xE1]),
            (
                "code/c.toml",
                b"[[blob]]\nname = \"h\"\nfile = \"hook.bin\"\naddress = 0x101000\n[[patch]]\naddress = 0x100104\nhook = \"h\"\nkind = \"bl\"\n",
            ),
        ],
    );
    let (list, _) = discover(&mods, Game::As).unwrap();
    let out = root.join("out");
    let r = build(&game, &list, &out, BuildOptions::default()).unwrap();
    assert_eq!(r.code_patches, 3);
    assert_eq!(r.conflicts.len(), 1, "p2's hook lands inside p1's patch");
    let ips = std::fs::read(out.join("luma/titles/000400000011C500/code.ips")).unwrap();
    assert_eq!(&ips[..5], b"PATCH");
    assert_eq!(&ips[5..10], &[0x00, 0x01, 0x00, 0x00, 0x08]);
}

/// Minimal BPS writer for the test (one TargetRead).
fn make_bps(src: &[u8], dst: &[u8]) -> Vec<u8> {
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
    let crc = oras_modkit::patchfmt::crc32;
    let mut p = b"BPS1".to_vec();
    num(&mut p, src.len() as u64);
    num(&mut p, dst.len() as u64);
    num(&mut p, 0);
    num(&mut p, ((dst.len() as u64 - 1) << 2) | 1);
    p.extend_from_slice(dst);
    p.extend_from_slice(&crc(src).to_le_bytes());
    p.extend_from_slice(&crc(dst).to_le_bytes());
    let c = crc(&p);
    p.extend_from_slice(&c.to_le_bytes());
    p
}

/// The repository must not hold game files: no dumps, no extracted RomFS/ExeFS, no binaries.
#[test]
fn repository_has_no_game_files() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let banned_ext = ["3ds", "cci", "cia", "cxi", "app", "garc", "bin", "ips", "bps", "cro", "crs", "bcsar", "bclim", "bch", "bflim"];
    let mut bad = Vec::new();
    fn walk(d: &Path, bad: &mut Vec<String>, banned: &[&str]) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if [".git", "target", "node_modules"].contains(&name.as_str()) {
                    continue;
                }
                if ["romfs", "exefs", "luma"].contains(&name.as_str()) {
                    bad.push(p.display().to_string());
                }
                walk(&p, bad, banned);
            } else if p.extension().is_some_and(|x| banned.contains(&x.to_string_lossy().to_ascii_lowercase().as_str())) {
                bad.push(p.display().to_string());
            }
        }
    }
    walk(&root, &mut bad, &banned_ext);
    assert!(bad.is_empty(), "game-like files in the repository: {bad:?}");
}

/// data/schema.json (read by the site generator) must match the tables in the code.
#[test]
fn schema_json_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/schema.json");
    let on_disk: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(on_disk, oras_modkit::tables::schema(), "run: oras-mod schema > data/schema.json");
}

#[test]
fn manifest_type_is_checked_against_folders() {
    use oras_modkit::{Mod, ModType};
    let root = tmp("types");
    let base = "id = \"m\"\nname = \"m\"\nauthor = \"t\"\nversion = \"1\"\ngame = \"both\"\n";
    let mk = |name: &str, extra: &str, files: &[(&str, &[u8])]| {
        let d = root.join(name);
        write(&d, "mod.toml", format!("{base}{extra}").as_bytes());
        for (rel, b) in files {
            write(&d, rel, b);
        }
        Mod::load(&d)
    };
    let data: &[(&str, &[u8])] = &[("data/p.toml", b"[pokemon.torchic]\nbase_speed = 70\n")];
    let both: &[(&str, &[u8])] =
        &[("data/p.toml", b"[pokemon.torchic]\nbase_speed = 70\n"), ("assets/sound/x.bin", b"new file")];

    // absent: inferred from the folders
    let m = mk("none", "", both).unwrap();
    assert_eq!(m.types(), vec![ModType::Data, ModType::Assets]);
    // one value, and a list
    assert!(mk("one", "type = \"data\"\n", data).is_ok());
    assert!(mk("list", "type = [\"data\", \"assets\"]\n", both).is_ok());
    // a declared type with no folder is fine (the launcher warns)
    assert!(mk("extra", "type = [\"data\", \"code\"]\n", data).is_ok());
    // a folder its type leaves out, an empty list, an unknown type
    let e = mk("missing", "type = \"data\"\n", both).unwrap_err().to_string();
    assert!(e.contains("assets/ folder"), "{e}");
    assert!(mk("empty", "type = []\n", data).unwrap_err().to_string().contains("empty list"));
    assert!(mk("bad", "type = \"music\"\n", data).is_err());
}
