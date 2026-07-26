# Vimitsu

`Vimitsu` 是一個以 Rust 製作的影片隱藏工具原型。

目前 MVP 路線：

- 原始影片以分段方式做 `AES-256-GCM` 加密
- 加密後封裝成帶 `data + vsec + vdat` 的偽裝 `WAV`
- 若存在 `assets/audio/intro.wav`，會先把它當成前導音樂節錄塞進輸出 `WAV`
- 提供本地 Web UI，走本機路徑操作，不強迫把大檔搬進瀏覽器
- 支援 `pack`、`detect`、`inspect`、`unpack`、`preview`
- `pack` 支援 `full`、`balanced`、`fast` 三種模式

## 啟動

```bash
cargo run
```

預設會啟動在 `http://127.0.0.1:3847`。

## CLI

```bash
cargo run -- pack <input> [output.wav] -p <password> [--mode full|balanced|fast]
cargo run -- detect <input.wav>
cargo run -- inspect <input.wav>
cargo run -- unpack <input.wav> <output> -p <password>
cargo run -- preview <input.wav> [output] -p <password>
```

- `pack`：封裝成 Vimitsu 偽裝 `wav`，預設 mode 為 `balanced`
- `detect`：不需要密碼，快速辨認是否為 Vimitsu 容器
- `inspect`：讀取容器資訊
- `unpack`：還原原始影片到指定路徑
- `preview`：解密後輸出預覽檔；若不指定輸出，會落到 `/tmp`

## 格式說明

- 容器外層是合法 `RIFF/WAVE`
- 若存在 `assets/audio/intro.wav`，輸出 `fmt ` 會沿用它的音訊格式
- `data` chunk 只放可播放的前導音樂
- `vsec` 保存 `0100` 版 header、mode 規則、key-check、chunk layout table
- 自訂 `vdat` chunk 保存真正的加密影片 payload

## 前導音樂素材

- 固定路徑：`assets/audio/intro.wav`
- 建議格式：`WAV`，`PCM 16-bit` 或 `Float32`
- 支援 `mono` / `stereo`
- 目前輸出容器會直接沿用這個素材的 `sample rate / channels / bits per sample`
- 這個檔案現在是必要條件；若不存在或格式不支援，封裝會直接失敗

這一版先重視原型清晰度與可擴充性，後續可以再加：

- 裝置綁定
- 分段亂序
- 假 metadata
- 背景索引快取
- 真正的串流式 HTTP 解密播放

## 相依性原則

- 以最小相依性為主
- 若現有功能可自行穩定實作，優先不新增第三方套件
- 新增套件前，先確認是否只是為了省少量樣板碼
- 能縮小 feature 範圍時，優先縮小而不是直接開 `full`

## 設計文件

- `0100` 三模式容器設計稿：`docs/container-format-v0100.md`
- 通用檔案預處理待辦設計：`docs/todo-universal-file-preprocess.md`
