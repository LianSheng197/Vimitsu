# Vimitsu

`Vimitsu` 是一個把任意檔案封進偽裝 `WAV` 的本地工具。  

它的重點不是把檔案藏到找不到，而是讓檔案就放在那裡，但沒有專用工具就不能正常存取。

所有經過 Vimitsu 產出的 wav 檔案都是一段能被播放器正常播放的音樂，時長取決於 [intro.wav](assets/audio/intro.wav)

雖然理論上能藏任何檔案，但在 not full 的加密模式下仍可能暴露原始內容。

## 目前版本 (v0.1.0)

- 以 Rust 實作，基礎功能已初步完成
- 外層偽裝格式是 `WAV`
- 有極簡 Web UI，也有 CLI
- 目前主線已支援 `full`、`balanced`、`fast`

## 啟動

```bash
cargo run
```

## CLI

```bash
cargo run -- pack <input> [output.wav] -p <password> [--mode full|balanced|fast]
cargo run -- detect <input.wav>
cargo run -- inspect <input.wav>
cargo run -- unpack <input.wav> <output> -p <password>
cargo run -- preview <input.wav> [output] -p <password>
```
