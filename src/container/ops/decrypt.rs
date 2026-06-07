use std::path::Path;

use aes_gcm::aead::KeyInit;
use aes_gcm::Aes256Gcm;
use anyhow::{Context, Result, bail};
use tokio::fs;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::container::codec::{info_from_header, parse_container};
use crate::container::payload::{
    decrypt_chunk, decrypt_original_name, derive_key, validate_password,
};
use crate::container::types::{ContainerInfo, DecryptedPayload};

pub async fn inspect_file(path: &Path) -> Result<ContainerInfo> {
    let parsed = parse_container(path).await?;
    Ok(info_from_header(
        path,
        &parsed.header,
        parsed.data_len,
        parsed.payload_len,
    ))
}

pub async fn unpack_file(input: &Path, output: &Path, password: &str) -> Result<ContainerInfo> {
    let decoded = decrypt_to_memory(input, password).await?;
    fs::write(output, &decoded.bytes)
        .await
        .with_context(|| format!("無法寫入還原檔案: {}", output.display()))?;
    Ok(info_from_header(
        input,
        &decoded.header,
        decoded.data_len,
        decoded.payload_len,
    ))
}

pub async fn decrypt_to_memory(input: &Path, password: &str) -> Result<DecryptedPayload> {
    let mut parsed = parse_container(input).await?;
    let mut file = File::open(input)
        .await
        .with_context(|| format!("無法開啟容器: {}", input.display()))?;

    let key = derive_key(password, &parsed.header.salt);
    let cipher = Aes256Gcm::new_from_slice(&key).context("無法建立解密器")?;
    validate_password(&parsed.header, &cipher)?;

    let mut chunks = vec![Vec::new(); parsed.header.chunk_layouts.len()];
    for layout in &parsed.header.chunk_layouts {
        file.seek(std::io::SeekFrom::Start(
            parsed.payload_offset + layout.stored_offset,
        ))
        .await?;
        let mut stored = vec![0_u8; layout.stored_len as usize];
        file.read_exact(&mut stored)
            .await
            .with_context(|| format!("讀取第 {} 段 payload 失敗", layout.stored_index))?;
        let plain = decrypt_chunk(&cipher, &parsed.header, layout, &stored)?;
        chunks[layout.original_index as usize] = plain;
    }

    let mut output = Vec::with_capacity(parsed.header.original_size as usize);
    for chunk in chunks {
        output.extend_from_slice(&chunk);
    }

    if output.len() as u64 != parsed.header.original_size {
        bail!("還原大小與 header 記錄不一致");
    }

    parsed.header.original_name = decrypt_original_name(&parsed.header, &cipher)?;

    Ok(DecryptedPayload {
        header: parsed.header,
        bytes: output,
        data_len: parsed.data_len,
        payload_len: parsed.payload_len,
    })
}
