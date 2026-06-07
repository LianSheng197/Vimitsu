use std::path::Path;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, anyhow, bail};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use sha2::Sha256;
use tokio::fs::File;
use tokio::io::AsyncReadExt;

use super::shared::{
    CHUNK_FLAG_FULLY_ENCRYPTED, CHUNK_FLAG_LEADING_FULL, CHUNK_FLAG_PARTIALLY_ENCRYPTED,
    CHUNK_FLAG_SHUFFLED, KEYCHECK_PLAINTEXT, PBKDF2_ROUNDS,
};
use super::mode::PackMode;
use super::types::{ChunkLayoutEntry, Header, PayloadRecord};

pub(crate) fn derive_key(password: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut key = [0_u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, PBKDF2_ROUNDS, &mut key);
    key
}

pub(crate) fn validate_password(header: &Header, cipher: &Aes256Gcm) -> Result<()> {
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&header.keycheck_nonce),
            header.keycheck_ciphertext.as_ref(),
        )
        .map_err(|_| anyhow!("密碼錯誤"))?;
    if plain.as_slice() != KEYCHECK_PLAINTEXT {
        bail!("密碼錯誤");
    }
    Ok(())
}

pub(crate) fn encrypt_original_name(
    cipher: &Aes256Gcm,
    name_nonce: &[u8; 12],
    original_name: &str,
) -> Result<Vec<u8>> {
    cipher
        .encrypt(Nonce::from_slice(name_nonce), original_name.as_bytes())
        .map_err(|_| anyhow!("無法加密原始檔名"))
}

pub(crate) fn decrypt_original_name(header: &Header, cipher: &Aes256Gcm) -> Result<String> {
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&header.name_nonce),
            header.encrypted_name.as_ref(),
        )
        .map_err(|_| anyhow!("密碼正確，但原始檔名區塊已損壞"))?;
    String::from_utf8(plain).context("原始檔名不是合法 UTF-8")
}

pub(crate) fn decrypt_chunk(
    cipher: &Aes256Gcm,
    header: &Header,
    layout: &ChunkLayoutEntry,
    stored: &[u8],
) -> Result<Vec<u8>> {
    let nonce_bytes = nonce_for(&header.payload_nonce_seed, layout.original_index);

    if layout.chunk_flags & CHUNK_FLAG_FULLY_ENCRYPTED != 0 {
        cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), stored)
            .map_err(|_| anyhow!("密碼正確，但 payload 已損壞"))
    } else if layout.chunk_flags & CHUNK_FLAG_PARTIALLY_ENCRYPTED != 0 {
        let prefix_cipher_len = layout.encrypted_prefix_len as usize + 16;
        if stored.len() < prefix_cipher_len {
            bail!("payload chunk 長度不足");
        }
        let prefix = cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                &stored[..prefix_cipher_len],
            )
            .map_err(|_| anyhow!("密碼正確，但 payload 已損壞"))?;
        let mut plain = prefix;
        plain.extend_from_slice(&stored[prefix_cipher_len..]);
        Ok(plain)
    } else {
        bail!("無效的 chunk flags")
    }
}

pub(crate) fn nonce_for(seed: &[u8; 8], original_index: u32) -> [u8; 12] {
    let mut nonce = [0_u8; 12];
    nonce[0..8].copy_from_slice(seed);
    nonce[8..12].copy_from_slice(&original_index.to_le_bytes());
    nonce
}

pub(crate) async fn read_plain_chunks(input: &Path, chunk_size: usize) -> Result<Vec<Vec<u8>>> {
    let mut reader = File::open(input)
        .await
        .with_context(|| format!("無法開啟來源檔案: {}", input.display()))?;
    let mut chunks = Vec::new();
    loop {
        let mut plain = vec![0_u8; chunk_size];
        let read = reader
            .read(&mut plain)
            .await
            .with_context(|| format!("讀取來源檔案失敗: {}", input.display()))?;
        if read == 0 {
            break;
        }
        plain.truncate(read);
        chunks.push(plain);
    }
    Ok(chunks)
}

pub(crate) fn build_payload_records(
    cipher: &Aes256Gcm,
    payload_nonce_seed: &[u8; 8],
    plain_chunks: &[Vec<u8>],
    mode: PackMode,
) -> Result<Vec<PayloadRecord>> {
    let profile = mode.profile();
    let mut records = Vec::with_capacity(plain_chunks.len());

    for (original_index, plain) in plain_chunks.iter().enumerate() {
        let original_index = original_index as u32;
        let full_encrypt = mode == PackMode::Full
            || original_index < profile.leading_full_chunks
            || plain.len() as u32 <= profile.partial_prefix_bytes;
        let nonce_bytes = nonce_for(payload_nonce_seed, original_index);

        let (stored_bytes, encrypted_prefix_len, chunk_flags) = if full_encrypt {
            let encrypted = cipher
                .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_slice())
                .map_err(|_| anyhow!("第 {} 段加密失敗", original_index))?;
            let mut flags = CHUNK_FLAG_FULLY_ENCRYPTED;
            if mode != PackMode::Full && original_index < profile.leading_full_chunks {
                flags |= CHUNK_FLAG_LEADING_FULL;
            }
            (encrypted, plain.len() as u32, flags)
        } else {
            let prefix_len = profile.partial_prefix_bytes.min(plain.len() as u32) as usize;
            let encrypted_prefix = cipher
                .encrypt(Nonce::from_slice(&nonce_bytes), &plain[..prefix_len])
                .map_err(|_| anyhow!("第 {} 段前綴加密失敗", original_index))?;
            let mut stored = encrypted_prefix;
            stored.extend_from_slice(&plain[prefix_len..]);
            (stored, prefix_len as u32, CHUNK_FLAG_PARTIALLY_ENCRYPTED)
        };

        records.push(PayloadRecord {
            layout: ChunkLayoutEntry {
                stored_index: original_index,
                original_index,
                plain_len: plain.len() as u32,
                stored_offset: 0,
                stored_len: stored_bytes.len() as u32,
                encrypted_prefix_len,
                chunk_flags,
            },
            stored_bytes,
        });
    }

    Ok(records)
}

pub(crate) fn apply_shuffle(records: &mut [PayloadRecord]) {
    if records.len() <= 1 {
        return;
    }

    let mut rng = rand::rng();
    for index in (1..records.len()).rev() {
        let mut random_bytes = [0_u8; 8];
        rng.fill_bytes(&mut random_bytes);
        let swap_index = (u64::from_le_bytes(random_bytes) as usize) % (index + 1);
        records.swap(index, swap_index);
    }

    for (stored_index, record) in records.iter_mut().enumerate() {
        record.layout.stored_index = stored_index as u32;
        record.layout.chunk_flags |= CHUNK_FLAG_SHUFFLED;
    }
}

pub(crate) fn assign_offsets(records: &mut [PayloadRecord]) {
    let mut offset = 0_u64;
    for record in records {
        record.layout.stored_offset = offset;
        offset += record.stored_bytes.len() as u64;
    }
}
