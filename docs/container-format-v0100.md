# Vimitsu Container Format v0.1.00

這份文件定義 Vimitsu v0.1.00 容器格式。

版本識別規則：

- `product_magic = "VMSC"`
- `container_version = "0100"`
- `0100` 視為 `0.1.00` 的機器可讀簡寫

## 目標

- 支援 `full`、`balanced`、`fast` 三種模式
- 所有解密所需規則都寫進 `vsec`
- 允許在不知道密碼的情況下快速辨識為 Vimitsu 容器
- 在知道密碼時，能先驗密碼，再區分 `密碼錯誤` 與 `payload 損壞`
- `data` chunk 只承載可播放的 `intro.wav`
- `vdat` chunk 承載真正的隱藏 payload

## 整體檔案結構

外層仍為合法 `RIFF/WAVE`：

1. `RIFF`
2. `WAVE`
3. `fmt `
4. `vsec`
5. `data`
6. `vdat`

說明：

- `fmt `：直接沿用 `assets/audio/intro.wav` 的音訊格式
- `vsec`：容器 metadata、模式規則、key-check、chunk layout table
- `data`：可播放前導音訊
- `vdat`：依 mode 規則儲存的 payload chunk 資料

## 核心概念

### 1. 模式不是推測，而是 header 明示

每個容器都要在 `vsec` 中明確記錄：

- `mode_id`
- `chunk_size`
- `partial_prefix_bytes`
- `leading_full_chunks`
- `shuffle_enabled`

解密端不得猜測模式。

### 2. Chunk 是唯一 payload 單位

原始影片資料先切成多個 logical chunks，再依 mode 決定每個 chunk 如何保存到 `vdat`。

### 3. 解密規則由 chunk layout table 驅動

解密端只做三件事：

1. 讀 `vsec`
2. 驗 `key-check`
3. 依 layout table 還原每個 chunk，再重排回原順序

## Mode 定義

### `full`

- `mode_id = 1`
- 每個 chunk 完整加密
- `partial_prefix_bytes = chunk_size`
- `shuffle_enabled = false`
- 用途：安全優先

建議參數：

- `chunk_size = 1 MiB`
- `leading_full_chunks = chunk_count`

### `balanced`

- `mode_id = 2`
- 前幾個 chunk 完整加密
- 其餘 chunk 只加密前段
- 啟用 chunk 亂序
- 用途：安全與效能折衷

建議參數：

- `chunk_size = 128 KiB`
- `partial_prefix_bytes = 16 KiB`
- `leading_full_chunks = 8`
- `shuffle_enabled = true`

### `fast`

- `mode_id = 3`
- 前幾個 chunk 完整加密
- 其餘 chunk 只加密更短前段
- 啟用 chunk 亂序
- 用途：性能優先

建議參數：

- `chunk_size = 128 KiB`
- `partial_prefix_bytes = 4 KiB`
- `leading_full_chunks = 16`
- `shuffle_enabled = true`

## `vsec` 二進位格式

所有整數皆使用 little-endian。

### 固定欄位

| Offset | Size | Name | 說明 |
|---|---:|---|---|
| 0 | 4 | `product_magic` | 固定為 `VMSC` |
| 4 | 4 | `container_version` | 固定為 ASCII `0100` |
| 8 | 1 | `mode_id` | `1=full, 2=balanced, 3=fast` |
| 9 | 1 | `flags` | bit flags，預留 |
| 10 | 2 | `reserved_u16` | 預留，寫 0 |
| 12 | 16 | `salt` | KDF salt |
| 28 | 8 | `payload_nonce_seed` | 用於 payload chunk nonce 推導 |
| 36 | 12 | `keycheck_nonce` | key-check 專用 nonce |
| 48 | 2 | `keycheck_len` | key-check ciphertext 長度 |
| 50 | N | `keycheck_ciphertext` | 以使用者 key 對固定明文加密所得 |

`keycheck_ciphertext` 後，接下列固定欄位：

| Name | Size | 說明 |
|---|---:|---|
| `chunk_size` | 4 | logical chunk 大小 |
| `partial_prefix_bytes` | 4 | 部分加密時的加密前段長度 |
| `leading_full_chunks` | 4 | 前幾個 chunk 強制 full encrypt |
| `shuffle_enabled` | 1 | `0/1` |
| `audio_channels` | 2 | `intro.wav` 聲道數 |
| `audio_bits_per_sample` | 2 | `intro.wav` 位深 |
| `audio_sample_rate` | 4 | `intro.wav` 取樣率 |
| `audio_prefix_len` | 4 | `data` chunk bytes |
| `original_size` | 8 | 原始檔案大小 |
| `chunk_count` | 4 | logical chunk 數量 |
| `mime_len` | 2 | mime type 長度 |
| `name_len` | 2 | 原始檔名長度 |
| `table_len` | 4 | chunk layout table bytes |
| `mime_bytes` | `mime_len` | UTF-8 |
| `name_bytes` | `name_len` | UTF-8 |
| `chunk_layout_table` | `table_len` | 見下節 |

### `flags`

先保留以下位元：

- `bit 0`: `shuffle_enabled` 的鏡像，可選
- `bit 1`: 保留給未來 `payload checksum present`
- `bit 2`: 保留給未來 `table encrypted`

目前未使用位應寫 0。

## Key-check 規則

### 目的

用來在真正解密 payload 前先驗證密碼是否正確。

### 流程

1. 由使用者密碼與 `salt` 導出 key
2. 用 `keycheck_nonce` 對固定明文做 `AES-GCM` 加密
3. 將得到的 `keycheck_ciphertext` 存入 `vsec`
4. 解密時先驗證這段

### 驗證結果

- key-check 失敗：`密碼錯誤`
- key-check 成功但 payload chunk 解密失敗：`payload 損壞`

### 固定明文

建議固定為短字串，例如：

`VIMITSU-KEYCHK-0100`

不需要保密，只需要穩定。

## Chunk Layout Table

每個 logical chunk 一筆，所有欄位固定長度，便於快速定位。

### 每筆結構

| Field | Size | 說明 |
|---|---:|---|
| `stored_index` | 4 | 在 `vdat` 內的儲存順序 |
| `original_index` | 4 | 原始邏輯順序 |
| `plain_len` | 4 | 該 chunk 的原始長度 |
| `stored_offset` | 8 | 該 chunk 在 `vdat` data 區起點的位移 |
| `stored_len` | 4 | 實際存放長度 |
| `encrypted_prefix_len` | 4 | 該 chunk 被加密的前段長度 |
| `chunk_flags` | 2 | full/partial 等標記 |
| `reserved_u16` | 2 | 預留，寫 0 |

每筆固定 `32 bytes`。

### `chunk_flags`

- `bit 0`: `FULLY_ENCRYPTED`
- `bit 1`: `PARTIALLY_ENCRYPTED`
- `bit 2`: `SHUFFLED`
- `bit 3`: `LEADING_FULL_CHUNK`

約束：

- `FULLY_ENCRYPTED` 和 `PARTIALLY_ENCRYPTED` 不能同時為 1
- 若兩者皆為 0，視為無效格式

## `vdat` 中的實際 payload 儲存

`vdat` 只是一個連續 byte 區域，裡面依 `stored_index` 次序放 chunk records。

### Full chunk

儲存內容：

- `AES-GCM(ciphertext of entire plain chunk)`

此時：

- `encrypted_prefix_len = plain_len`
- `stored_len = plain_len + 16`

### Partial chunk

儲存內容：

1. `AES-GCM(ciphertext of plain[0..encrypted_prefix_len])`
2. `plain suffix = plain[encrypted_prefix_len..plain_len]`

此時：

- `stored_len = encrypted_prefix_len + 16 + (plain_len - encrypted_prefix_len)`

說明：

- 只有前段加密
- 後段保留明文
- 解密端須先解出 prefix，再接回 suffix

## Nonce 規則

### Payload chunks

每個 chunk 的 `AES-GCM nonce` 由：

- `payload_nonce_seed`（8 bytes）
- `original_index`（4 bytes）

組成固定 `12 bytes nonce`。

也就是：

- `nonce[0..8] = payload_nonce_seed`
- `nonce[8..12] = original_index.to_le_bytes()`

理由：

- 與實際儲存順序無關
- shuffle 不影響 nonce 推導
- 解密規則穩定

### Key-check

使用獨立 `keycheck_nonce`，不可和 payload nonce 共用。

## Chunk 切分規則

對原始影片 bytes 直接切分。

規則：

- 除最後一個 chunk 外，其餘長度皆為 `chunk_size`
- 最後一個 chunk 可小於 `chunk_size`

### 實務規則

若 mode 是 `balanced` 或 `fast`：

- `original_index < leading_full_chunks` 的 chunk
  必須視為 full chunk
- 其餘 chunk
  視為 partial chunk，`encrypted_prefix_len = partial_prefix_bytes`

但如果最後一個 chunk 比 `partial_prefix_bytes` 還小：

- 直接當 full chunk 處理

## Shuffle 規則

若 `shuffle_enabled = true`：

- 實作端生成一個 chunk permutation
- 將每個 chunk 的 `stored_index` 寫進 table
- `vdat` 依 `stored_index` 順序排列

解密端一律依 table 還原，不自行推導 permutation。

## Detect 規則

在不知道密碼的情況下，`detect` 應至少檢查：

1. 是合法 `RIFF/WAVE`
2. 存在 `fmt `
3. 存在 `data`
4. 存在 `vsec`
5. 存在 `vdat`
6. `vsec` 開頭是：
   - `product_magic = VMSC`
   - `container_version = 0100`

### Detect 回傳建議

- `is_vimitsu`
- `product_magic`
- `container_version`
- `has_data_chunk`
- `data_chunk_bytes`
- `audio_sample_rate`
- `audio_channels`
- `audio_bits_per_sample`
- `audio_seconds_hint`
- `has_vsec_chunk`
- `has_vdat_chunk`

## 解密流程

### 通用流程

1. 解析 `RIFF/WAVE`
2. 讀取 `vsec`
3. 檢查 `product_magic`
4. 檢查 `container_version == 0100`
5. 依 `salt` 導出 key
6. 驗 `key-check`
7. 讀取 layout table
8. 逐筆讀 `vdat`
9. 依 `chunk_flags` 還原 chunk
10. 按 `original_index` 重排
11. 拼接原始檔案

### Full chunk 解密

整段 `AES-GCM decrypt`

### Partial chunk 解密

1. 取出前段 ciphertext
2. 用 chunk nonce 解出明文 prefix
3. 接上明文 suffix

## 錯誤訊息策略

### 0100 容器

- `key-check` 失敗：`密碼錯誤`
- `key-check` 成功，但某個 full/partial encrypted 區段驗證失敗：`密碼正確，但 payload 已損壞`
- `vsec/vdat` 缺失：`容器結構不完整`
- `container_version` 不符：`不支援的容器版本`

這是使用者端工具的建議策略，目標是讓提示盡可能準確。

## 建議實作順序

1. 先重構 `vsec` 到 `0100`
2. 先做 `full`
3. 驗證 key-check 流程
4. 再做 `balanced`
5. 最後做 `fast`
6. 再把 CLI / Web UI 加上 `mode` 選項

## 非目標

以下內容不在 `0100` 首版必做範圍：

- 與舊容器相容
- 額外整檔 checksum
- chunk table 加密
- 自動挑選最佳 mode
- 真正串流式 preview
