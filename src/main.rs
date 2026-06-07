mod app;
mod container;

use std::env;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;
use tokio::fs;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() <= 1 {
        return app::run().await;
    }

    run_cli(&args[1..]).await
}

async fn run_cli(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("pack") => cli_pack(&args[1..]).await,
        Some("detect") => cli_detect(&args[1..]).await,
        Some("inspect") => cli_inspect(&args[1..]).await,
        Some("unpack") => cli_unpack(&args[1..]).await,
        Some("preview") => cli_preview(&args[1..]).await,
        Some("help") | Some("--help") | Some("-h") => {
            print_help();
            Ok(())
        }
        Some(command) => bail!("未知指令: {command}\n\n{}", help_text()),
        None => app::run().await,
    }
}

async fn cli_pack(args: &[String]) -> Result<()> {
    let parsed = parse_pack_like_args(
        args,
        "pack <input> [output.wav] -p <password> [--mode full|balanced|fast]",
    )?;
    let output = parsed
        .output
        .unwrap_or_else(|| container::default_output_for(&parsed.input));
    let info = container::pack_file(&parsed.input, &output, &parsed.password, parsed.mode).await?;
    print_json(&info)
}

async fn cli_detect(args: &[String]) -> Result<()> {
    let input = parse_single_path_arg(args, "detect <input.wav>")?;
    let info = container::detect_file(&input).await?;
    print_json(&info)
}

async fn cli_inspect(args: &[String]) -> Result<()> {
    let input = parse_single_path_arg(args, "inspect <input.wav>")?;
    let info = container::inspect_file(&input).await?;
    print_json(&info)
}

async fn cli_unpack(args: &[String]) -> Result<()> {
    let parsed = parse_pack_like_args(args, "unpack <input.wav> <output> -p <password>")?;
    let output = parsed.output.context("unpack 需要指定輸出路徑")?;
    let info = container::unpack_file(&parsed.input, &output, &parsed.password).await?;
    print_json(&info)
}

async fn cli_preview(args: &[String]) -> Result<()> {
    let parsed = parse_pack_like_args(args, "preview <input.wav> [output] -p <password>")?;
    let decrypted = container::decrypt_to_memory(&parsed.input, &parsed.password).await?;
    let output = parsed
        .output
        .unwrap_or_else(|| default_preview_output(decrypted.header.original_name()));

    fs::write(&output, &decrypted.bytes)
        .await
        .with_context(|| format!("無法寫入 preview 檔案: {}", output.display()))?;

    let result = PreviewCliResult {
        output_path: output.display().to_string(),
        mime_type: decrypted.header.mime_type().to_string(),
        original_name: decrypted.header.original_name().to_string(),
        bytes: decrypted.bytes.len() as u64,
    };
    print_json(&result)
}

fn parse_single_path_arg(args: &[String], usage: &str) -> Result<PathBuf> {
    if args.len() != 1 {
        bail!("用法: {usage}");
    }
    Ok(PathBuf::from(&args[0]))
}

fn parse_pack_like_args(args: &[String], usage: &str) -> Result<PackLikeArgs> {
    let mut positional: Vec<PathBuf> = Vec::new();
    let mut password = None;
    let mut mode = container::PackMode::default_for_pack();
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-p" | "--password" => {
                index += 1;
                let value = args.get(index).context("缺少密碼參數")?;
                password = Some(value.clone());
            }
            "-m" | "--mode" => {
                index += 1;
                let value = args.get(index).context("缺少 mode 參數")?;
                mode = container::PackMode::parse(value)?;
            }
            "-h" | "--help" => {
                bail!("用法: {usage}");
            }
            value if value.starts_with('-') => {
                bail!("未知參數: {value}\n用法: {usage}");
            }
            value => positional.push(PathBuf::from(value)),
        }
        index += 1;
    }

    let password = password.context(format!("缺少密碼參數\n用法: {usage}"))?;
    let input = positional
        .first()
        .cloned()
        .context(format!("缺少輸入路徑\n用法: {usage}"))?;
    let output = positional.get(1).cloned();

    Ok(PackLikeArgs {
        input,
        output,
        password,
        mode,
    })
}

fn default_preview_output(original_name: &str) -> PathBuf {
    let file_name = Path::new(original_name)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("preview.bin");
    PathBuf::from("/tmp").join(format!("vimitsu-preview-{file_name}"))
}

fn print_json<T: Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn print_help() {
    println!("{}", help_text());
}

fn help_text() -> &'static str {
    "\
Vimitsu CLI

用法:
  cargo run -- pack <input> [output.wav] -p <password>
  cargo run -- pack <input> [output.wav] -p <password> --mode full|balanced|fast
  cargo run -- detect <input.wav>
  cargo run -- inspect <input.wav>
  cargo run -- unpack <input.wav> <output> -p <password>
  cargo run -- preview <input.wav> [output] -p <password>

如果不帶子命令，會啟動本地 Web UI。"
}

struct PackLikeArgs {
    input: PathBuf,
    output: Option<PathBuf>,
    password: String,
    mode: container::PackMode,
}

#[derive(Serialize)]
struct PreviewCliResult {
    output_path: String,
    mime_type: String,
    original_name: String,
    bytes: u64,
}
