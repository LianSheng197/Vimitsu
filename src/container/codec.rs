use std::path::Path;

use anyhow::{Context, Result, bail};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::shared::{CONTAINER_VERSION, MAGIC_LEN, PRODUCT_MAGIC};
use super::mode::PackMode;
use super::types::{ChunkLayoutEntry, ContainerInfo, DetectionInfo, Header, ParsedContainer};

const CHUNK_LAYOUT_SIZE: usize = 32;

pub(crate) fn default_detection_info(path: &Path) -> DetectionInfo {
    DetectionInfo {
        input_path: path.display().to_string(),
        is_vimitsu: false,
        product_magic: None,
        container_version: None,
        has_data_chunk: false,
        data_chunk_bytes: None,
        audio_sample_rate: None,
        audio_channels: None,
        audio_bits_per_sample: None,
        audio_seconds_hint: None,
        has_vsec_chunk: false,
        has_vdat_chunk: false,
    }
}

pub(crate) fn info_from_header(
    path: &Path,
    header: &Header,
    data_len: u64,
    payload_len: u64,
) -> ContainerInfo {
    let bytes_per_second = header.audio_sample_rate as f64
        * header.audio_channels as f64
        * (header.audio_bits_per_sample as f64 / 8.0);
    ContainerInfo {
        disguised_path: path.display().to_string(),
        product_magic: String::from_utf8_lossy(&header.product_magic).to_string(),
        container_version: header.container_version.clone(),
        mode: header.mode,
        original_name: header.original_name.clone(),
        original_size: header.original_size,
        chunk_size: header.chunk_size,
        partial_prefix_bytes: header.partial_prefix_bytes,
        leading_full_chunks: header.leading_full_chunks,
        shuffle_enabled: header.shuffle_enabled,
        chunk_count: header.chunk_layouts.len() as u32,
        mime_type: header.mime_type.clone(),
        audio_sample_rate: header.audio_sample_rate,
        audio_channels: header.audio_channels,
        audio_bits_per_sample: header.audio_bits_per_sample,
        audio_seconds_hint: data_len as f64 / bytes_per_second,
        audio_data_bytes: data_len,
        payload_bytes: payload_len,
        melody_seconds: header.audio_prefix_len as f64 / bytes_per_second,
    }
}

pub(crate) async fn parse_container(path: &Path) -> Result<ParsedContainer> {
    let mut file = File::open(path)
        .await
        .with_context(|| format!("無法開啟容器: {}", path.display()))?;

    let mut riff = [0_u8; 12];
    file.read_exact(&mut riff).await?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        bail!("不是合法的 WAV 容器");
    }

    let mut header = None;
    let mut data_len = None;
    let mut payload_offset = None;
    let mut payload_len = None;

    loop {
        let mut chunk_header = [0_u8; 8];
        match file.read_exact(&mut chunk_header).await {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }

        let chunk_id = &chunk_header[0..4];
        let chunk_size = u32::from_le_bytes(chunk_header[4..8].try_into().unwrap()) as u64;
        let chunk_data_pos = file.stream_position().await?;

        if chunk_id == b"vsec" {
            let mut bytes = vec![0_u8; chunk_size as usize];
            file.read_exact(&mut bytes).await?;
            header = Some(decode_header(&bytes)?);
        } else if chunk_id == b"data" {
            data_len = Some(chunk_size);
            file.seek(std::io::SeekFrom::Current(chunk_size as i64))
                .await?;
        } else if chunk_id == b"vdat" {
            payload_offset = Some(chunk_data_pos);
            payload_len = Some(chunk_size);
            file.seek(std::io::SeekFrom::Current(chunk_size as i64))
                .await?;
        } else {
            file.seek(std::io::SeekFrom::Current(chunk_size as i64))
                .await?;
        }

        if chunk_size % 2 == 1 {
            file.seek(std::io::SeekFrom::Current(1)).await?;
        }
    }

    Ok(ParsedContainer {
        header: header.context("找不到 vsec 自訂資料區塊")?,
        data_len: data_len.context("找不到 data 區塊大小")?,
        payload_offset: payload_offset.context("找不到 vdat payload 區塊")?,
        payload_len: payload_len.context("找不到 vdat payload 區塊大小")?,
    })
}

pub(crate) fn encode_header(header: &Header) -> Result<Vec<u8>> {
    let mime_bytes = header.mime_type.as_bytes();
    let table_bytes = encode_chunk_layout_table(&header.chunk_layouts);

    if mime_bytes.len() > u16::MAX as usize || header.encrypted_name.len() > u16::MAX as usize {
        bail!("檔名或 mime type 過長");
    }
    if header.keycheck_ciphertext.len() > u16::MAX as usize {
        bail!("key-check 區塊過長");
    }

    let mut out = Vec::new();
    out.extend_from_slice(&header.product_magic);
    out.extend_from_slice(header.container_version.as_bytes());
    out.push(header.mode.id());
    out.push(header.flags);
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&header.salt);
    out.extend_from_slice(&header.payload_nonce_seed);
    out.extend_from_slice(&header.keycheck_nonce);
    out.extend_from_slice(&(header.keycheck_ciphertext.len() as u16).to_le_bytes());
    out.extend_from_slice(&header.keycheck_ciphertext);
    out.extend_from_slice(&header.name_nonce);
    out.extend_from_slice(&(header.encrypted_name.len() as u16).to_le_bytes());
    out.extend_from_slice(&header.encrypted_name);
    out.extend_from_slice(&header.chunk_size.to_le_bytes());
    out.extend_from_slice(&header.partial_prefix_bytes.to_le_bytes());
    out.extend_from_slice(&header.leading_full_chunks.to_le_bytes());
    out.push(u8::from(header.shuffle_enabled));
    out.extend_from_slice(&header.audio_channels.to_le_bytes());
    out.extend_from_slice(&header.audio_bits_per_sample.to_le_bytes());
    out.extend_from_slice(&header.audio_sample_rate.to_le_bytes());
    out.extend_from_slice(&header.audio_prefix_len.to_le_bytes());
    out.extend_from_slice(&header.original_size.to_le_bytes());
    out.extend_from_slice(&(header.chunk_layouts.len() as u32).to_le_bytes());
    out.extend_from_slice(&(mime_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&(table_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(mime_bytes);
    out.extend_from_slice(&table_bytes);
    Ok(out)
}

pub(crate) fn decode_header(bytes: &[u8]) -> Result<Header> {
    if bytes.len() < MAGIC_LEN + 2 + 2 + 16 + 8 + 12 + 2 {
        bail!("vsec header 太短");
    }

    let product_magic = bytes[0..4].try_into().unwrap();
    if &product_magic != PRODUCT_MAGIC {
        bail!("找不到 Vimitsu product magic");
    }
    let version = parse_container_version(&bytes[0..MAGIC_LEN]).context("找不到版本資訊")?;
    if version != CONTAINER_VERSION {
        bail!("不支援的 Vimitsu 容器版本: {version}");
    }

    let mode = PackMode::from_id(bytes[8])?;
    let flags = bytes[9];
    let mut cursor = 12;

    let mut salt = [0_u8; 16];
    salt.copy_from_slice(&bytes[cursor..cursor + 16]);
    cursor += 16;

    let mut payload_nonce_seed = [0_u8; 8];
    payload_nonce_seed.copy_from_slice(&bytes[cursor..cursor + 8]);
    cursor += 8;

    let mut keycheck_nonce = [0_u8; 12];
    keycheck_nonce.copy_from_slice(&bytes[cursor..cursor + 12]);
    cursor += 12;

    let keycheck_len = u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap()) as usize;
    cursor += 2;
    if bytes.len() < cursor + keycheck_len {
        bail!("vsec header 缺少 key-check 區塊");
    }
    let keycheck_ciphertext = bytes[cursor..cursor + keycheck_len].to_vec();
    cursor += keycheck_len;

    if bytes.len() < cursor + 12 + 2 {
        bail!("vsec header 缺少檔名加密區塊");
    }
    let mut name_nonce = [0_u8; 12];
    name_nonce.copy_from_slice(&bytes[cursor..cursor + 12]);
    cursor += 12;
    let encrypted_name_len =
        u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap()) as usize;
    cursor += 2;
    if bytes.len() < cursor + encrypted_name_len {
        bail!("vsec header 缺少加密檔名");
    }
    let encrypted_name = bytes[cursor..cursor + encrypted_name_len].to_vec();
    cursor += encrypted_name_len;

    if bytes.len() < cursor + 36 {
        bail!("vsec header 固定欄位不足");
    }

    let chunk_size = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
    cursor += 4;
    let partial_prefix_bytes = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
    cursor += 4;
    let leading_full_chunks = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
    cursor += 4;
    let shuffle_enabled = bytes[cursor] != 0;
    cursor += 1;
    let audio_channels = u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap());
    cursor += 2;
    let audio_bits_per_sample = u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap());
    cursor += 2;
    let audio_sample_rate = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
    cursor += 4;
    let audio_prefix_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
    cursor += 4;
    let original_size = u64::from_le_bytes(bytes[cursor..cursor + 8].try_into().unwrap());
    cursor += 8;
    let chunk_count = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
    cursor += 4;
    let mime_len = u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap()) as usize;
    cursor += 2;
    let table_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
    cursor += 4;

    if bytes.len() < cursor + mime_len + table_len {
        bail!("vsec header 長度不足");
    }

    let mime_type = String::from_utf8(bytes[cursor..cursor + mime_len].to_vec())
        .context("mime type 不是合法 UTF-8")?;
    cursor += mime_len;
    let chunk_layouts = decode_chunk_layout_table(&bytes[cursor..cursor + table_len], chunk_count)?;

    Ok(Header {
        product_magic,
        container_version: version,
        mode,
        flags,
        salt,
        payload_nonce_seed,
        keycheck_nonce,
        keycheck_ciphertext,
        name_nonce,
        encrypted_name,
        chunk_size,
        partial_prefix_bytes,
        leading_full_chunks,
        shuffle_enabled,
        audio_sample_rate,
        audio_channels,
        audio_bits_per_sample,
        audio_prefix_len,
        original_size,
        mime_type,
        original_name: "[encrypted]".to_string(),
        chunk_layouts,
    })
}

pub(crate) fn parse_product_magic(bytes: &[u8]) -> Option<String> {
    if bytes.len() < MAGIC_LEN {
        return None;
    }
    let magic = &bytes[0..4];
    if magic == PRODUCT_MAGIC {
        Some(String::from_utf8_lossy(magic).to_string())
    } else {
        None
    }
}

pub(crate) fn parse_container_version(bytes: &[u8]) -> Option<String> {
    if bytes.len() < MAGIC_LEN || &bytes[0..4] != PRODUCT_MAGIC {
        return None;
    }
    let version = std::str::from_utf8(&bytes[4..8]).ok()?;
    if version.chars().all(|ch| ch.is_ascii_digit()) {
        Some(version.to_string())
    } else {
        None
    }
}

fn encode_chunk_layout_table(entries: &[ChunkLayoutEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(entries.len() * CHUNK_LAYOUT_SIZE);
    for entry in entries {
        out.extend_from_slice(&entry.stored_index.to_le_bytes());
        out.extend_from_slice(&entry.original_index.to_le_bytes());
        out.extend_from_slice(&entry.plain_len.to_le_bytes());
        out.extend_from_slice(&entry.stored_offset.to_le_bytes());
        out.extend_from_slice(&entry.stored_len.to_le_bytes());
        out.extend_from_slice(&entry.encrypted_prefix_len.to_le_bytes());
        out.extend_from_slice(&entry.chunk_flags.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
    }
    out
}

fn decode_chunk_layout_table(bytes: &[u8], chunk_count: usize) -> Result<Vec<ChunkLayoutEntry>> {
    if bytes.len() != chunk_count * CHUNK_LAYOUT_SIZE {
        bail!("chunk layout table 長度不正確");
    }
    let mut entries = Vec::with_capacity(chunk_count);
    let mut cursor = 0;
    for _ in 0..chunk_count {
        let stored_index = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let original_index = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let plain_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let stored_offset = u64::from_le_bytes(bytes[cursor..cursor + 8].try_into().unwrap());
        cursor += 8;
        let stored_len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let encrypted_prefix_len =
            u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        cursor += 4;
        let chunk_flags = u16::from_le_bytes(bytes[cursor..cursor + 2].try_into().unwrap());
        cursor += 2;
        cursor += 2;
        entries.push(ChunkLayoutEntry {
            stored_index,
            original_index,
            plain_len,
            stored_offset,
            stored_len,
            encrypted_prefix_len,
            chunk_flags,
        });
    }
    Ok(entries)
}

pub(crate) fn riff_total_size(header_len: u64, data_len: u64, payload_len: u64) -> Result<u32> {
    let fmt_chunk = 8 + 16;
    let custom_chunk = 8 + header_len + (header_len % 2);
    let data_chunk = 8 + data_len + (data_len % 2);
    let payload_chunk = 8 + payload_len + (payload_len % 2);
    let total = 4 + fmt_chunk + custom_chunk + data_chunk + payload_chunk;
    u32::try_from(total).context("輸出檔太大，超出 RIFF/WAV 可表示範圍")
}

pub(crate) async fn write_riff_header(writer: &mut File, total_size: u32) -> Result<()> {
    writer.write_all(b"RIFF").await?;
    writer.write_all(&total_size.to_le_bytes()).await?;
    writer.write_all(b"WAVE").await?;
    Ok(())
}

pub(crate) async fn write_custom_chunk(
    writer: &mut File,
    id: &[u8; 4],
    bytes: &[u8],
) -> Result<()> {
    write_chunk_header(writer, id, bytes.len() as u64).await?;
    writer.write_all(bytes).await?;
    if bytes.len() % 2 == 1 {
        writer.write_u8(0).await?;
    }
    Ok(())
}

pub(crate) async fn write_chunk_header(
    writer: &mut File,
    id: &[u8; 4],
    data_len: u64,
) -> Result<()> {
    writer.write_all(id).await?;
    writer.write_all(&(data_len as u32).to_le_bytes()).await?;
    Ok(())
}
