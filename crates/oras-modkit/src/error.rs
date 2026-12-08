use thiserror::Error;

/// Errors of the mod kit.
#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error(transparent)]
    Loader(#[from] eonrs_loader::LoaderError),

    #[error("{what}: {reason}")]
    Format { what: String, reason: String },

    #[error("mod '{mod_id}': {reason}")]
    Mod { mod_id: String, reason: String },

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(path: impl std::fmt::Display, source: std::io::Error) -> Self {
        Error::Io { path: path.to_string(), source }
    }

    pub fn format(what: impl Into<String>, reason: impl Into<String>) -> Self {
        Error::Format { what: what.into(), reason: reason.into() }
    }

    pub fn in_mod(mod_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Error::Mod { mod_id: mod_id.into(), reason: reason.into() }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

pub(crate) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

pub(crate) fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}
