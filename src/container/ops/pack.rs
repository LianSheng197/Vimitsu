use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, anyhow};
use rand::RngCore;
use tokio::fs;
use tokio::io::AsyncWriteExt;

use crate::container::audio::{load_intro_audio, write_fmt_chunk};
use crate::container::codec::{
    encode_header, info_from_header, riff_total_size, write_chunk_header, write_custom_chunk,
    write_riff_header,
};
use crate::container::mode::PackMode;
use crate::container::payload::{
    apply_shuffle, assign_offsets, build_payload_records, derive_key, encrypt_original_name,
    read_plain_chunks,
};
use crate::container::shared::{
    CONTAINER_VERSION, KEYCHECK_PLAINTEXT, PRODUCT_MAGIC, detect_mime,
};
use crate::container::types::{ContainerInfo, Header};

pub async fn pack_file(
    input: &Path,
    output: &Path,
    password: &str,
    mode: PackMode,
) -> Result<ContainerInfo> {
    let source_meta = fs::metadata(input)
        .await
        .with_context(|| format!("無法讀取來源檔案資訊: {}", input.display()))?;
    let original_size = source_meta.len();
    let original_name = input
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("video.bin")
        .to_string();
    let mime_type = detect_mime(input);

    let profile = mode.profile();
    let intro_audio = load_intro_audio().await?;

    let mut salt = [0_u8; 16];
    let mut payload_nonce_seed = [0_u8; 8];
    let mut keycheck_nonce = [0_u8; 12];
    let mut name_nonce = [0_u8; 12];
    rand::rng().fill_bytes(&mut salt);
    rand::rng().fill_bytes(&mut payload_nonce_seed);
    rand::rng().fill_bytes(&mut keycheck_nonce);
    rand::rng().fill_bytes(&mut name_nonce);

    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).context("無法建立加密器")?;
    let keycheck_ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&keycheck_nonce),
            KEYCHECK_PLAINTEXT.as_ref(),
        )
        .map_err(|_| anyhow!("無法建立密碼驗證區塊"))?;
    let encrypted_name = encrypt_original_name(&cipher, &name_nonce, &original_name)?;

    let plain_chunks = read_plain_chunks(input, profile.chunk_size as usize).await?;
    let mut payload_records =
        build_payload_records(&cipher, &payload_nonce_seed, &plain_chunks, mode)?;

    if profile.shuffle_enabled {
        apply_shuffle(&mut payload_records);
    }
    assign_offsets(&mut payload_records);

    let chunk_layouts = payload_records
        .iter()
        .map(|record| record.layout.clone())
        .collect::<Vec<_>>();
    let payload_bytes = payload_records
        .iter()
        .flat_map(|record| record.stored_bytes.iter().copied())
        .collect::<Vec<_>>();

    let header = Header {
        product_magic: *PRODUCT_MAGIC,
        container_version: CONTAINER_VERSION.to_string(),
        mode,
        flags: if profile.shuffle_enabled { 1 } else { 0 },
        salt,
        payload_nonce_seed,
        keycheck_nonce,
        keycheck_ciphertext,
        name_nonce,
        encrypted_name,
        chunk_size: profile.chunk_size,
        partial_prefix_bytes: profile.partial_prefix_bytes,
        leading_full_chunks: profile.leading_full_chunks,
        shuffle_enabled: profile.shuffle_enabled,
        audio_sample_rate: intro_audio.format.sample_rate,
        audio_channels: intro_audio.format.channels,
        audio_bits_per_sample: intro_audio.format.bits_per_sample,
        audio_prefix_len: intro_audio.pcm_bytes.len() as u32,
        original_size,
        mime_type,
        original_name,
        chunk_layouts,
    };
    let header_bytes = encode_header(&header)?;

    let audio_len = intro_audio.pcm_bytes.len() as u64;
    let payload_len = payload_bytes.len() as u64;
    let wav_size = riff_total_size(header_bytes.len() as u64, audio_len, payload_len)?;
    let mut writer = tokio::fs::File::create(output)
        .await
        .with_context(|| format!("無法建立輸出檔案: {}", output.display()))?;

    write_riff_header(&mut writer, wav_size).await?;
    write_fmt_chunk(&mut writer, &intro_audio.format).await?;
    write_custom_chunk(&mut writer, b"vsec", &header_bytes).await?;
    write_chunk_header(&mut writer, b"data", audio_len).await?;
    writer
        .write_all(&intro_audio.pcm_bytes)
        .await
        .with_context(|| format!("寫入前導音樂失敗: {}", output.display()))?;
    if audio_len % 2 == 1 {
        writer.write_u8(0).await?;
    }

    write_chunk_header(&mut writer, b"vdat", payload_len).await?;
    writer
        .write_all(&payload_bytes)
        .await
        .with_context(|| format!("寫入 payload 失敗: {}", output.display()))?;
    if payload_len % 2 == 1 {
        writer.write_u8(0).await?;
    }
    writer.flush().await?;

    Ok(info_from_header(output, &header, audio_len, payload_len))
}
