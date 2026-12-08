//! oras-mod: apply ORAS v1.4 mods to your own game files and write a Luma3DS LayeredFS folder.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use oras_modkit::{build, discover, BuildOptions, GameFiles, Mod};

#[derive(Parser)]
#[command(name = "oras-mod", version, about = "Build Pokémon ORAS v1.4 mods for Luma3DS from your own game dump")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Apply the enabled mods in load order and write luma/titles/<title id>/{romfs,code.ips}.
    Build {
        /// Your decrypted base game (.3ds/.cci/.cia), or a folder of extracted files.
        #[arg(long)]
        game: PathBuf,
        /// The v1.4 update CIA (not needed with an extracted folder).
        #[arg(long)]
        update: Option<PathBuf>,
        /// Folder of mod folders (each with mod.toml).
        #[arg(long)]
        mods: PathBuf,
        /// Output folder; copy its `luma` folder to the root of the SD card.
        #[arg(long)]
        out: PathBuf,
        /// Fail when two mods edit the same field or file, instead of the later one winning.
        #[arg(long)]
        deny_conflicts: bool,
    },
    /// Print lines of a text file from your game, to find what to edit.
    Text {
        #[arg(long)]
        game: PathBuf,
        #[arg(long)]
        update: Option<PathBuf>,
        /// "game" (a/0/7/x) or "story" (a/0/8/x).
        kind: String,
        /// File number in that GARC (98 = species names, 14 = move names, 114 = item names).
        file: usize,
        /// First line to print.
        #[arg(default_value_t = 0)]
        from: usize,
        /// How many lines.
        #[arg(default_value_t = 20)]
        count: usize,
        #[arg(long, default_value = "en")]
        language: String,
    },
    /// Print what data mods can edit, as JSON (used by tools/generate.py).
    Schema,
    /// Check mod folders (manifest, order, dependencies) without the game.
    Check {
        #[arg(long)]
        mods: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> oras_modkit::Result<()> {
    match cli.cmd {
        Cmd::Build { game, update, mods, out, deny_conflicts } => {
            let g = GameFiles::open(&game, update.as_deref())?;
            println!("game: {} (title {:016X})", g.game.label(), g.game.title_id());
            let (mods, notes) = discover(&mods, g.game)?;
            for n in &notes {
                println!("skipped {n}");
            }
            for m in &mods {
                println!("mod {} {} (load_order {})", m.id(), m.manifest.version, m.manifest.load_order);
            }
            let report = build(&g, &mods, &out, BuildOptions { deny_conflicts })?;
            for c in &report.conflicts {
                println!("conflict: {} edited by '{}' and '{}' ('{}' wins)", c.what, c.first, c.second, c.second);
            }
            println!(
                "wrote {} RomFS file(s) and {} code patch(es) to {}",
                report.romfs_files.len(),
                report.code_patches,
                report.output
            );
            Ok(())
        }
        Cmd::Text { game, update, kind, file, from, count, language } => {
            use oras_modkit::tables::Language;
            let lang = Language::parse(&language).ok_or_else(|| oras_modkit::Error::Other(format!("unknown language '{language}'")))?;
            let path = match kind.as_str() {
                "game" => lang.game_text(),
                "story" => lang.story_text(),
                _ => return Err(oras_modkit::Error::Other("kind is game or story".into())),
            };
            let g = GameFiles::open(&game, update.as_deref())?;
            let garc = oras_modkit::Garc::parse(&g.read_required(&path)?)?;
            let f = garc.file(file).ok_or_else(|| oras_modkit::Error::Other(format!("{path} has {} files", garc.entries.len())))?;
            let t = oras_modkit::TextFile::parse(f)?;
            for i in from..(from + count).min(t.lines.len()) {
                println!("{i}: {}", t.get(i).unwrap_or_default());
            }
            Ok(())
        }
        Cmd::Schema => {
            println!("{}", serde_json::to_string_pretty(&oras_modkit::tables::schema()).unwrap());
            Ok(())
        }
        Cmd::Check { mods } => {
            let rd = std::fs::read_dir(&mods).map_err(|e| oras_modkit::Error::io(mods.display(), e))?;
            let mut list = Vec::new();
            for e in rd.flatten() {
                if e.path().join("mod.toml").is_file() {
                    list.push(Mod::load(&e.path())?);
                }
            }
            list.retain(|m| m.manifest.enabled);
            oras_modkit::modfile::order(&mut list)?;
            for m in &list {
                println!(
                    "{} {}: {} data, {} asset, {} code file(s)",
                    m.id(),
                    m.manifest.version,
                    m.data.len(),
                    m.assets.len(),
                    m.code.len()
                );
            }
            Ok(())
        }
    }
}
