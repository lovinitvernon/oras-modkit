//! oras-modkit: build mods for Pokémon Alpha Sapphire / Omega Ruby v1.4 from the player's
//! own game files. No game file, byte or asset is part of this crate.

pub mod build;
pub mod error;
pub mod game;
pub mod garc;
pub mod lz11;
pub mod mappings;
pub mod modfile;
pub mod names;
pub mod patchfmt;
pub mod romfs;
pub mod tables;
pub mod text;

pub use error::{Error, Result};
pub use game::{Game, GameFiles};
pub use garc::Garc;
pub use build::{build, BuildOptions, BuildReport, Conflict, Workspace};
pub use modfile::{discover, Mod, ModType};
pub use text::TextFile;
