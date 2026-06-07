use anyhow::{Result, bail};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackMode {
    Full,
    Balanced,
    Fast,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModeProfile {
    pub chunk_size: u32,
    pub partial_prefix_bytes: u32,
    pub leading_full_chunks: u32,
    pub shuffle_enabled: bool,
}

impl PackMode {
    pub fn parse(input: &str) -> Result<Self> {
        match input {
            "full" => Ok(Self::Full),
            "balanced" => Ok(Self::Balanced),
            "fast" => Ok(Self::Fast),
            _ => bail!("不支援的 mode: {input}，可用值為 full / balanced / fast"),
        }
    }

    pub(crate) fn id(self) -> u8 {
        match self {
            Self::Full => 1,
            Self::Balanced => 2,
            Self::Fast => 3,
        }
    }

    pub(crate) fn from_id(value: u8) -> Result<Self> {
        match value {
            1 => Ok(Self::Full),
            2 => Ok(Self::Balanced),
            3 => Ok(Self::Fast),
            _ => bail!("不支援的 mode id: {value}"),
        }
    }

    pub fn default_for_pack() -> Self {
        Self::Balanced
    }

    pub(crate) fn profile(self) -> ModeProfile {
        match self {
            Self::Full => ModeProfile {
                chunk_size: 1024 * 1024,
                partial_prefix_bytes: 1024 * 1024,
                leading_full_chunks: u32::MAX,
                shuffle_enabled: false,
            },
            Self::Balanced => ModeProfile {
                chunk_size: 128 * 1024,
                partial_prefix_bytes: 16 * 1024,
                leading_full_chunks: 8,
                shuffle_enabled: true,
            },
            Self::Fast => ModeProfile {
                chunk_size: 128 * 1024,
                partial_prefix_bytes: 4 * 1024,
                leading_full_chunks: 16,
                shuffle_enabled: true,
            },
        }
    }
}
