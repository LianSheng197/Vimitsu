# TODO: Universal File Preprocess Layer

這份文件記錄 Vimitsu 未來若從「影片隱藏工具」擴大成「通用檔案隱藏工具」時，應考慮加入的預處理層設計。

目前狀態：

- `0100` 容器已可技術上承載任意檔案
- `full` 模式下，payload 會完整加密
- `balanced` / `fast` 模式下，部分 chunk 仍會保留明文尾段
- 對高可讀內容或格式特徵明顯的檔案，這些明文尾段可能造成內容洩漏

這份文件先記錄方向，不代表目前版本已實作。

## 背景

當輸入類型從影片擴大到所有檔案時，`balanced` / `fast` 的風險會更明顯，例如：

- 純文字檔可能直接殘留可讀內容
- `json` / `xml` / `html` / 原始碼可能出現明顯結構
- `pdf` / `svg` / `zip` / office 文件可能殘留 metadata 或格式特徵

因此，未來在進入 chunk 加密流程前，應評估是否先對原始檔案做可逆預處理。

## 目標

- 降低 `balanced` / `fast` 模式下的明文洩漏風險
- 讓通用檔案模式下的使用者，不必自行判斷哪些格式適合 partial encryption
- 兼顧效能，避免為了防護而讓批量處理速度明顯惡化
- 保持完整可逆，不能破壞原始檔案內容

## 核心想法

在真正切 chunk 與加密前，加入一層 `preprocess`：

`原始檔案 -> 預處理 -> chunking -> mode-aware encrypt -> WAV container`

解密時則反向處理：

`WAV container -> decrypt -> 還原預處理結果 -> 原始檔案`

## 建議模式

### `none`

- 不做預處理
- 適合：
  - `full` 模式
  - 已知為高熵或本來就不易辨識的二進位資料

### `auto`

- 根據檔案特徵決定是否先做預處理
- 這是未來最適合當預設值的模式
- 特別適合：
  - `balanced`
  - `fast`
  - 批量處理

### `compress`

- 強制先壓縮，再進入加密流程
- 適合使用者明確知道自己在處理文字類或結構明顯的可壓縮檔案

## 為什麼優先考慮壓縮

壓縮的優點：

- 對文字、JSON、CSV、XML、原始碼這類內容非常有效
- 可直接打散原本可讀的 byte pattern
- 有機會降低總資料量，減少後續寫入與加密量
- 比自製混淆規則更容易維護與驗證

壓縮的缺點：

- 對 `mp4`、`jpg`、`png`、`zip` 等已壓縮格式，收益可能很低
- 會增加額外 CPU 成本
- 若演算法選得太重，會抵消 partial encryption 想節省的時間

因此未來方向應該是：

- 把壓縮視為 `partial mode` 的輔助保護層
- 優先選擇「速度優先」而非「壓縮率優先」的設定

## 建議偵測條件

未來 `auto` 可先基於便宜的 heuristic 做決策，例如：

- 抽樣前 `8 KiB` 到 `64 KiB`
- 可列印 ASCII 比例
- UTF-8 合法比例
- `NUL` byte 比例
- Shannon entropy 粗估
- 副檔名與 MIME 類型

若樣本顯示為：

- 高可讀
- 低熵
- 明顯可壓縮

則優先進入 `compress` 路徑。

## 建議的未來 CLI 方向

未來若補完整 CLI，可考慮加入：

```bash
vimitsu pack input output.wav -p secret --mode full --preprocess none
vimitsu pack input output.wav -p secret --mode balanced --preprocess auto
vimitsu pack input output.wav -p secret --mode fast --preprocess compress
```

建議預設值：

- `full` -> `--preprocess none`
- `balanced` -> `--preprocess auto`
- `fast` -> `--preprocess auto`

## 批量處理考量

未來若提供批量 CLI，預處理層要注意：

- 不能為每個檔案做太重的前置分析
- 應避免高成本整檔掃描
- 只做少量抽樣判斷
- 壓縮演算法應以低延遲為優先

這樣才能維持 partial encryption 原本的速度優勢。

## 容器格式可能需要新增的 metadata

若將來實作預處理，`vsec` 可能需要新增：

- `preprocess_mode`
  - `0 = none`
  - `1 = auto-selected compress`
  - `2 = forced compress`
- `preprocess_flags`
  - 保留給未來擴充
- `preprocess_original_size`
  - 如有需要，可保留原始與預處理後大小資訊

## 安全觀點

這層預處理不是要取代真正加密，而是降低 partial encryption 下的明文風險。

因此原則應該是：

- `full` 仍然是安全性基準
- `balanced` / `fast` 即使加入 preprocess，也只是改善風險，不代表等同 full
- 對高度敏感內容，仍應建議使用 `full`

## 待定事項

- 採用哪個壓縮演算法
- 是否只對明顯文字類檔案壓縮，或擴大到更多格式
- 是否要加入更多可逆變換，而不只壓縮
- Web UI 是否要暴露 `preprocess` 選項，或僅在 CLI 提供
