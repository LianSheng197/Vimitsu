use serde::Serialize;

use super::mode::PackMode;

#[derive(Debug, Clone, Serialize)]
pub struct ContainerInfo {
    pub disguised_path: String,
    pub product_magic: String,
    pub container_version: String,
    pub mode: PackMode,
    pub original_name: String,
    pub original_size: u64,
    pub chunk_size: u32,
    pub partial_prefix_bytes: u32,
    pub leading_full_chunks: u32,
    pub shuffle_enabled: bool,
    pub chunk_count: u32,
    pub mime_type: String,
    pub audio_sample_rate: u32,
    pub audio_channels: u16,
    pub audio_bits_per_sample: u16,
    pub audio_seconds_hint: f64,
    pub audio_data_bytes: u64,
    pub payload_bytes: u64,
    pub melody_seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectionInfo {
    pub input_path: String,
    pub is_vimitsu: bool,
    pub product_magic: Option<String>,
    pub container_version: Option<String>,
    pub has_data_chunk: bool,
    pub data_chunk_bytes: Option<u64>,
    pub audio_sample_rate: Option<u32>,
    pub audio_channels: Option<u16>,
    pub audio_bits_per_sample: Option<u16>,
    pub audio_seconds_hint: Option<f64>,
    pub has_vsec_chunk: bool,
    pub has_vdat_chunk: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Header {
    pub product_magic: [u8; 4],
    pub container_version: String,
    pub mode: PackMode,
    pub flags: u8,
    pub salt: [u8; 16],
    pub payload_nonce_seed: [u8; 8],
    pub keycheck_nonce: [u8; 12],
    pub keycheck_ciphertext: Vec<u8>,
    pub name_nonce: [u8; 12],
    pub encrypted_name: Vec<u8>,
    pub chunk_size: u32,
    pub partial_prefix_bytes: u32,
    pub leading_full_chunks: u32,
    pub shuffle_enabled: bool,
    pub audio_sample_rate: u32,
    pub audio_channels: u16,
    pub audio_bits_per_sample: u16,
    pub audio_prefix_len: u32,
    pub original_size: u64,
    pub mime_type: String,
    pub original_name: String,
    pub chunk_layouts: Vec<ChunkLayoutEntry>,
}

#[derive(Debug, Clone)]
pub(crate) struct ChunkLayoutEntry {
    pub stored_index: u32,
    pub original_index: u32,
    pub plain_len: u32,
    pub stored_offset: u64,
    pub stored_len: u32,
    pub encrypted_prefix_len: u32,
    pub chunk_flags: u16,
}

#[derive(Debug)]
pub(crate) struct ParsedContainer {
    pub header: Header,
    pub data_len: u64,
    pub payload_offset: u64,
    pub payload_len: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct IntroAudio {
    pub format: WavFormat,
    pub pcm_bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct WavFormat {
    pub audio_format: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub block_align: u16,
}

#[derive(Debug)]
pub struct DecryptedPayload {
    pub header: Header,
    pub bytes: Vec<u8>,
    pub data_len: u64,
    pub payload_len: u64,
}

#[derive(Debug)]
pub(crate) struct PayloadRecord {
    pub layout: ChunkLayoutEntry,
    pub stored_bytes: Vec<u8>,
}

impl Header {
    pub fn mime_type(&self) -> &str {
        &self.mime_type
    }

    pub fn original_name(&self) -> &str {
        &self.original_name
    }
}
