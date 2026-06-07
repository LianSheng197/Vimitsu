pub(crate) const PRODUCT_MAGIC: &[u8; 4] = b"VMSC";
pub(crate) const CONTAINER_VERSION: &str = "0100";
pub(crate) const MAGIC_LEN: usize = 8;
pub(crate) const PBKDF2_ROUNDS: u32 = 200_000;
pub(crate) const INTRO_ASSET_PATH: &str = "assets/audio/intro.wav";
pub(crate) const KEYCHECK_PLAINTEXT: &[u8] = b"VIMITSU-KEYCHK-0100";

pub(crate) const CHUNK_FLAG_FULLY_ENCRYPTED: u16 = 1 << 0;
pub(crate) const CHUNK_FLAG_PARTIALLY_ENCRYPTED: u16 = 1 << 1;
pub(crate) const CHUNK_FLAG_SHUFFLED: u16 = 1 << 2;
pub(crate) const CHUNK_FLAG_LEADING_FULL: u16 = 1 << 3;
