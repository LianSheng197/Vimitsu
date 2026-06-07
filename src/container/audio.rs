use anyhow::{Context, Result, bail};
use tokio::fs;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use super::shared::INTRO_ASSET_PATH;
use super::types::{IntroAudio, WavFormat};

pub(crate) async fn load_intro_audio() -> Result<IntroAudio> {
    let bytes = fs::read(INTRO_ASSET_PATH)
        .await
        .with_context(|| format!("無法讀取必要的前導音樂素材: {}", INTRO_ASSET_PATH))?;
    decode_intro_wav(&bytes).with_context(|| format!("無法解析前導音樂素材: {}", INTRO_ASSET_PATH))
}

fn decode_intro_wav(bytes: &[u8]) -> Result<IntroAudio> {
    if bytes.len() < 44 {
        bail!("WAV 素材太短");
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        bail!("只支援 RIFF/WAVE 格式");
    }

    let mut cursor = 12_usize;
    let mut fmt_chunk = None;
    let mut data_chunk = None;

    while cursor + 8 <= bytes.len() {
        let chunk_id = &bytes[cursor..cursor + 4];
        let chunk_size =
            u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        cursor += 8;
        if cursor + chunk_size > bytes.len() {
            bail!("WAV chunk 長度超出檔案範圍");
        }

        let chunk_bytes = &bytes[cursor..cursor + chunk_size];
        if chunk_id == b"fmt " {
            fmt_chunk = Some(parse_fmt_chunk(chunk_bytes)?);
        } else if chunk_id == b"data" {
            data_chunk = Some(chunk_bytes);
        }

        cursor += chunk_size;
        if chunk_size % 2 == 1 {
            cursor += 1;
        }
    }

    let fmt = fmt_chunk.context("找不到 fmt chunk")?;
    let data = data_chunk.context("找不到 data chunk")?;
    validate_output_format(&fmt)?;
    Ok(IntroAudio {
        format: fmt,
        pcm_bytes: data.to_vec(),
    })
}

pub(crate) fn parse_fmt_chunk(bytes: &[u8]) -> Result<WavFormat> {
    if bytes.len() < 16 {
        bail!("fmt chunk 太短");
    }

    let audio_format = u16::from_le_bytes(bytes[0..2].try_into().unwrap());
    let channels = u16::from_le_bytes(bytes[2..4].try_into().unwrap());
    let sample_rate = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let block_align = u16::from_le_bytes(bytes[12..14].try_into().unwrap());
    let bits_per_sample = u16::from_le_bytes(bytes[14..16].try_into().unwrap());

    Ok(WavFormat {
        audio_format,
        channels,
        sample_rate,
        bits_per_sample,
        block_align,
    })
}

fn validate_output_format(fmt: &WavFormat) -> Result<()> {
    match (fmt.audio_format, fmt.bits_per_sample) {
        (1, 16) | (3, 32) => {}
        _ => bail!(
            "目前只支援 PCM16 或 Float32 的 WAV，收到 format={} bits={}",
            fmt.audio_format,
            fmt.bits_per_sample
        ),
    }
    if fmt.channels == 0 || fmt.sample_rate == 0 || fmt.block_align == 0 {
        bail!("WAV 音訊格式欄位無效");
    }
    Ok(())
}

pub(crate) async fn write_fmt_chunk(writer: &mut File, format: &WavFormat) -> Result<()> {
    let byte_rate = format.sample_rate * format.block_align as u32;
    writer.write_all(b"fmt ").await?;
    writer.write_all(&16_u32.to_le_bytes()).await?;
    writer.write_all(&format.audio_format.to_le_bytes()).await?;
    writer.write_all(&format.channels.to_le_bytes()).await?;
    writer.write_all(&format.sample_rate.to_le_bytes()).await?;
    writer.write_all(&byte_rate.to_le_bytes()).await?;
    writer.write_all(&format.block_align.to_le_bytes()).await?;
    writer
        .write_all(&format.bits_per_sample.to_le_bytes())
        .await?;
    Ok(())
}
