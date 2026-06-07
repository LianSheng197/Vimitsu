use std::path::Path;

use anyhow::{Context, Result};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::container::audio;
use crate::container::codec::{default_detection_info, parse_container_version, parse_product_magic};
use crate::container::shared::{CONTAINER_VERSION, MAGIC_LEN};
use crate::container::types::{DetectionInfo, WavFormat};

pub async fn detect_file(path: &Path) -> Result<DetectionInfo> {
    let mut file = File::open(path)
        .await
        .with_context(|| format!("無法開啟容器: {}", path.display()))?;

    let mut riff = [0_u8; 12];
    file.read_exact(&mut riff).await?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return Ok(default_detection_info(path));
    }

    let mut wav_format: Option<WavFormat> = None;
    let mut data_chunk_bytes = None;
    let mut has_vsec_chunk = false;
    let mut has_vdat_chunk = false;
    let mut product_magic = None;
    let mut container_version = None;

    loop {
        let mut chunk_header = [0_u8; 8];
        match file.read_exact(&mut chunk_header).await {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }

        let chunk_id = &chunk_header[0..4];
        let chunk_size = u32::from_le_bytes(chunk_header[4..8].try_into().unwrap()) as u64;

        if chunk_id == b"fmt " {
            let mut bytes = vec![0_u8; chunk_size as usize];
            file.read_exact(&mut bytes).await?;
            wav_format = Some(audio::parse_fmt_chunk(&bytes)?);
        } else if chunk_id == b"vsec" {
            has_vsec_chunk = true;
            let mut probe = vec![0_u8; chunk_size.min(16) as usize];
            file.read_exact(&mut probe).await?;
            if probe.len() >= MAGIC_LEN {
                product_magic = parse_product_magic(&probe[..MAGIC_LEN]);
                container_version = parse_container_version(&probe[..MAGIC_LEN]);
            }
            let remain = chunk_size.saturating_sub(probe.len() as u64);
            if remain > 0 {
                file.seek(std::io::SeekFrom::Current(remain as i64)).await?;
            }
        } else if chunk_id == b"data" {
            data_chunk_bytes = Some(chunk_size);
            file.seek(std::io::SeekFrom::Current(chunk_size as i64))
                .await?;
        } else if chunk_id == b"vdat" {
            has_vdat_chunk = true;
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

    let audio_seconds_hint = match (&wav_format, data_chunk_bytes) {
        (Some(format), Some(bytes)) if format.block_align != 0 && format.sample_rate != 0 => {
            let bytes_per_second = format.sample_rate as f64 * format.block_align as f64;
            Some(bytes as f64 / bytes_per_second)
        }
        _ => None,
    };

    Ok(DetectionInfo {
        input_path: path.display().to_string(),
        is_vimitsu: has_vsec_chunk
            && has_vdat_chunk
            && product_magic.is_some()
            && container_version.as_deref() == Some(CONTAINER_VERSION),
        product_magic,
        container_version,
        has_data_chunk: data_chunk_bytes.is_some(),
        data_chunk_bytes,
        audio_sample_rate: wav_format.as_ref().map(|format| format.sample_rate),
        audio_channels: wav_format.as_ref().map(|format| format.channels),
        audio_bits_per_sample: wav_format.as_ref().map(|format| format.bits_per_sample),
        audio_seconds_hint,
        has_vsec_chunk,
        has_vdat_chunk,
    })
}
