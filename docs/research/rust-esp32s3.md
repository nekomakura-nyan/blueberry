# Rust on XIAO ESP32-S3 + Round Display — 調査ノート

- 作成: 2026/11/27 (UTC+9)
- 状態: **調査のみ**。コード・Cargo・git は変更していない。
- 対象: Seeed XIAO ESP32-S3（8MB flash / 8MB OPI PSRAM）+ Round Display for XIAO
- 前提: カーネルは Rust std + `esp-idf-svc`。WiFi/BLE は ESP-IDF C。USB は `embassy-usb` + `esp-hal` の S3 OTG ドライバ移植。
- ホスト: Windows 11 / Rust 1.98.1 / cargo 1.98.1 / rustup 1.29.2 / Python 3.14.7 / VSCode。
  依頼時点の未導入: `espup`, `cargo-espflash`, `cmake`, `ninja`, PlatformIO。
  **末尾の「実測ログ (2026/11/27, kuro)」で環境の現状が更新されている**（espup / espflash / cmake / ninja は導入済み）。

表記:

- ✅ = 一次情報（公式ドキュメント / リポジトリ / crates.io API）で確認
- ⚠️ = 未検証、または環境依存で断定できない
- ❌ = 非対応・現実的でない

バージョン情報は特記なき限り **2026/11/27 時点の crates.io API 応答** による。

---

## 0. TL;DR（先に結論）

1. **基底は `esp-idf-svc 0.54.2` + `esp-idf-sys 0.39.0` + ESP-IDF `v5.5.5`** が現実的。
   `esp-idf-svc` は 2026/11/26 に 0.54.2 が出ており、stale ではない。テンプレートはまだ 0.53 固定なので、手で 0.54 に上げる。
2. **USB OTG は「`esp-hal` を依存に追加する」話ではない。**
   プロトコル本体は `embassy-usb-synopsys-otg 0.4.0` にあり、そのまま使える。移植するのは `esp-hal/src/usb/otg/` の **約 15KB の glue**（`mod.rs` 9.9KB + `embassy_usb_device.rs` 4.2KB + `fs_pins.rs` 0.9KB + `ll/esp32s3.rs` 178B）。ただし干渉点が多い（§5）。
3. **最大の制約は USB PHY が 1 つしかないこと。**
   ESP32-S3 の USB-OTG と USB-Serial-JTAG は同一 PHY を共有し、**同時使用不可**。さらに Round Display が GPIO43（backlight）と GPIO44（touch INT）を占有するため、UART0 コンソールへの逃げ道もない。OTG を有効化すると、書き込みは手動 boot モードが基本になる（§5.5 / §8）。
4. **WiFi/BLE は ESP-IDF C のままが正解。**
   純 Rust の `esp-radio` は 1.0.0-beta.1（2026/09）、`unstable` 必須、MSRV 1.100、Wi-Fi/BT の blobs 前提で、
   `esp-idf-svc` との同居は想定されていない。`esp-wifi 0.15.1` は実質 superseded（§6）。
5. **Python 3.14 は「まず試す」でよい。**
   ESP-IDF 6.x の下限は 3.10、EIM は 3.10–3.15 をサポート（Windows 含む）。ただし `esp-idf-sys` が使う IDF 5.5.5 の Python 依存パッケージに cp314 wheel があるかは未検証。詰まったら 3.12 へ落とす手順を §3.4 に用意した。
6. **3MB × 2 app + 約1.9MB LittleFS は成立する。**
   ただし WiFi + BLE + Rhai まで入れると 2.0–2.6MB 級。Slint を足すと 3MB を超える可能性が高い（§7.2）。

---

## 1. バージョンと status（2026/11/27）

### 1.1 一覧

| crate / tool | latest | published | status | 備考 |
|---|---:|---|---|---|
| `esp-idf-svc` | **0.54.2** | 2026-11-26 | ✅ 活発 | WiFi/BLE/HTTP/OTA/NVS/mDNS/SNTP。MSRV 1.82 |
| `esp-idf-sys` | **0.39.0** | 2026-11-23 | ✅ 活発 | IDF build driver。`links = "esp_idf"`。MSRV 1.82 |
| `esp-idf-hal` | **0.48.0** | 2026-11-23 | ✅ 活発 | GPIO/SPI/I2C/UART/SD/LCD 等。`esp-idf-svc` から re-export |
| `esp-hal` | **1.2.3** | 2026-11-26 | ✅ 活発 | no_std。**USB OTG は `unstable` feature 配下** |
| `esp32-nimble` | **0.13.0** | 2026-09-18 | ⚠️ 0.54 と不整合 | `esp-idf-svc ^0.53` 固定。0.54 と混ぜると型が二重化 |
| `embassy-usb` | **0.6.0** | 2026-03-20 | ✅ 安定 | Embassy はリリース間隔が長い。main は 0.7-dev |
| `embassy-usb-synopsys-otg` | **0.4.0** | 2026-05-28 | ✅ 安定 | USB OTG のプロトコル本体。`embassy-usb-driver 0.2.2` |
| `embassy-usb-driver` | **0.2.2** | 2026-05-28 | ✅ 安定 | `embassy-usb 0.6` と整合 |
| `embedded-graphics` | **0.8.2** | 2026-02-15 | ✅ 安定・低頻度 | 0.9 は未リリース。停滞ではない |
| `embedded-sdmmc` | **0.10.0** | 2026-08-10 | ✅ 活発 | FAT。no_std / alloc 不要 |
| `rhai` | **1.27.0** | 2026-10-21 | ✅ 活発 | `no_std` も可。機能削減でサイズ調整 |
| `slint` | **1.19.1** | 2026-11-24 | ✅ 活発 | MCU/ESP-IDF 向けは別レイヤ。§7.4 |
| `espflash` / `cargo-espflash` | **4.7.0** | 2026-10-29 | ✅ 活発 | MSRV 1.95.0 |
| `espup` | **0.19.0** | 2026-10-27 | ✅ 活発 | MSRV 1.88.0 |
| `esp-radio` | **1.0.0-beta.1** | 2026-09-17 | ⚠️ beta | `unstable` 必須、MSRV **1.100.0** |
| `esp-wifi` | **0.15.1** | 2025-10-14 | ❌ superseded | 後継は `esp-radio` |

### 1.2 「stale」の判定

- **`esp32-nimble` はプロジェクトとしては継続**（2026/09 更新）。ただし `Cargo.toml` が
  `esp-idf-svc = { version = "0.53.0" }` を要求しており、0.54 系と組み合わせると
  `esp-idf-svc` が 0.53 と 0.54 の二重解決になる（型の互換性がない）。
  0.54 には NimBLE の型付きラッパー `esp_idf_svc::ble` が入っているので、**`esp32-nimble` は使わない**のが正解。
  ただし `esp_idf_svc::ble` は 0.53（2026/09）で入った新 API で、`esp32-nimble` ほど実績はない。
  BLE が主目的なら、0.53 系に固定して `esp32-nimble` を使う選択肢もある（⚠️ 要比較）。
  - <https://crates.io/crates/esp32-nimble>
  - <https://github.com/taks/esp32-nimble/blob/master/Cargo.toml>
- `embedded-graphics 0.8.2` は 2026/02 リリースで更新間隔が長いが、API は安定しており「捨てられた」わけではない。0.9 は未リリース。
- `embassy-usb 0.6.0` は 2026/03 だが、Embassy 全体のリリース頻度が低いだけで、main は活発。0.7 系の breaking change を先取りしないよう **0.6 に固定**する。
- `esp-hal 1.2.3` は 1.x 安定版だが、**USB OTG モジュールは `unstable_driver!` マクロ配下**で、`esp-hal` の `unstable` feature を有効にしないと使えない。API 互換性の保証は 1.x の他モジュールより弱い。

主なリンク:

- <https://crates.io/crates/esp-idf-svc>
- <https://crates.io/crates/esp-idf-sys>
- <https://crates.io/crates/esp-idf-hal>
- <https://crates.io/crates/esp-hal>
- <https://crates.io/crates/embassy-usb>
- <https://crates.io/crates/embassy-usb-synopsys-otg>
- <https://crates.io/crates/embedded-graphics>
- <https://crates.io/crates/embedded-sdmmc>
- <https://crates.io/crates/rhai>
- <https://crates.io/crates/slint>
- <https://crates.io/crates/espflash>
- <https://crates.io/crates/espup>

---

## 2. Windows での std Rust on ESP32-S3 セットアップ

### 2.1 前提の整理

| 項目 | 現状 | 要否 | 備考 |
|---|---|---|---|
| rustup | 1.29.2 | 必須 | 既存 |
| Rust host | 1.98.1 | 必須 | `espflash` の MSRV 1.95.0 を満たす ✅ |
| Python | 3.14.7 | 必須 | §3 |
| Git | 未確認 | 必須 | `esp-idf-sys` が IDF を clone する |
| VS Build Tools (C++) | 未確認 | 事実上必須 | `cargo install` のリンクに必要。Rust が動いているなら入っている可能性大 |
| cmake / ninja | 依頼時点: 未導入 / 実測: 導入済み | **通常は不要** | `esp-idf-sys` の native builder が自前で入れる。実測では pip 版 CMake 4.4.5 / Ninja 1.13.2 |
| PlatformIO | 未導入 | 不要 | `pio` builder は使わない |
| `espup` | 依頼時点: 未導入 / 実測: 0.19.0 導入済み | 必須 | Xtensa ツールチェーン |
| `cargo-espflash` | 依頼時点: 未導入 / 実測: 4.7.0 導入済み | 必須 | 書き込み |

> ⚠️ cmake/ninja は「ESP-IDF のツールインストールに含まれる」のが通常動作。ネットワークや PATH の問題で入らない場合だけ
> `winget install -e --id Kitware.CMake` / `winget install -e --id Ninja-build.Ninja` を追加する。
> 実測（末尾の kuro ログ）では `py -3.14 -m pip install --user cmake ninja` で導入している
> （CMake 4.4.5 / Ninja 1.13.2）。pip 版は PATH が通らないことがあるので、`where cmake` / `where ninja` で確認する。

### 2.2 ホストツールのインストール

PowerShell:

```powershell
cargo install espup --locked
cargo install ldproxy --locked
cargo install espflash --locked
cargo install cargo-espflash --locked
cargo install cargo-generate --locked
```

- `ldproxy` はリンカドライバ。`.cargo/config.toml` の `linker = "ldproxy"` で使う。
- `cargo install` が `link.exe not found` で落ちる場合:
  Visual Studio Installer →「C++ によるデスクトップ開発」を追加。
- `espflash` は prebuilt を使うと早い（任意）:
  `cargo binstall espflash` または GitHub Releases のバイナリ。
  <https://github.com/esp-rs/espflash/releases>

### 2.3 Xtensa ツールチェーン（espup）

```powershell
espup install --targets esp32s3 --std

# GitHub API のレート制限で失敗する場合（実測ログと同じ回避策）
espup install -k -v 1.98.1.0 -s -t esp32s3
```

- `--std` は **GCC を入れない**（`esp-idf-sys` が ESP-IDF 用 GCC を入れるため）。std 専用ならこれで十分。
- `--targets esp32s3` で不要なチップを省く。全部入れると数 GB になる。
- **Windows では環境変数が自動でユーザー環境に注入される**。Unix のような `export-esp.sh` の source は不要。
  ただし **新しい PowerShell を開かないと反映されない**。
  <https://github.com/esp-rs/espup#environment-variables-setup>
- 実測では `C:\Users\<user>\export-esp.ps1` も生成されるが、ExecutionPolicy で dot-source できない場合がある。
  既存の `scripts/build.ps1` は `RUSTUP_TOOLCHAIN=esp` と `LIBCLANG_PATH` を直接設定して回避している。
- 確認:

```powershell
rustup toolchain list
cargo +esp --version
rustc +esp --version
```

- `espup install` は GitHub API を 1 回叩く。レート制限に当たったら `GITHUB_TOKEN` を設定。
- 既に `esp` ツールチェーンがある場合は `espup install` ではなく `espup update` を使う。
- 更新は `espup update`。

> ⚠️ `espup` が入れる Xtensa Rust は upstream の 1.98.1 とは別物（`esp` ツールチェーン）。
> `rust-toolchain.toml` に `channel = "esp"` を書いて、プロジェクト単位で切り替える。

### 2.4 プロジェクトの雛形

本リポジトリではクレート本体は `firmware/blueberry-os/firmware/` にある（`firmware/blueberry-os/` は
README / docs / host / scripts を含むプロジェクトルート）。`cargo generate` を直接そこへ実行しない。
一度テンポラリに生成して、必要なファイルだけ `firmware/blueberry-os/firmware/` へ持ってくるのが安全。

```powershell
cd $env:TEMP
cargo generate esp-rs/esp-idf-template cargo --name blueberry-os-probe --vcs none
```

プロンプト:

| 質問 | 回答 |
|---|---|
| Which MCU to target? | `esp32s3` |
| ESP-IDF Version | `v5.5.5`（安定・`esp-idf-sys 0.39` のデフォルト） |
| Wokwi simulation | `false` |
| Dev Containers | `false` |

生成物から `firmware/blueberry-os/firmware/` へコピーするもの:

- `.cargo/config.toml`
- `build.rs`
- `rust-toolchain.toml`
- `sdkconfig.defaults`（§2.5 で置き換え）
- `Cargo.toml`（§2.4.1 で置き換え）

#### 2.4.1 `Cargo.toml`（最小 + 今回の依存）

> 既存の `firmware/blueberry-os/firmware/Cargo.toml` は `esp-idf-svc 0.54` / `anyhow` /
> `blueberry-os-core` / `berry-sub` / `blueberry-ui` の path deps を持つ。以下は**新規に足す依存**の例。
> 既存にマージする場合は、重複する `esp-idf-svc` のバージョンだけ揃える。

```toml
[package]
name = "blueberry-os-firmware"
version = "0.1.0"
edition = "2021"
resolver = "2"
rust-version = "1.82"

[[bin]]
name = "blueberry-os"
harness = false

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
panic = "abort"
strip = true

[profile.dev]
debug = true
opt-level = "z"

[dependencies]
log = "0.4"

# ESP-IDF std
esp-idf-svc = { version = "0.54.2", features = [
    "critical-section",
    "embassy-time-driver",
    "embassy-sync",
] }

# Embassy（executor は使わず esp-idf-hal の block_on を使う）
embassy-time = { version = "0.5", features = ["generic-queue-8"] }
embassy-sync = "0.8"
embassy-futures = "0.1"
embassy-usb = "0.6.0"
embassy-usb-driver = "0.2.2"
embassy-usb-synopsys-otg = "0.4.0"

# UI / storage
embedded-graphics = "0.8.2"
embedded-sdmmc = "0.10.0"
littlefs2 = "0.8.1"
mipidsi = "0.10.0"
display-interface-spi = "0.5"

# scripting（任意。サイズを見て判断）
rhai = { version = "1.27.0", default-features = false, features = [
    "std",
    "only_i32",
    "no_float",
    "no_module",
    "no_time",
    "no_index",
] }

[build-dependencies]
embuild = "0.33.7"
```

> ⚠️ `mipidsi 0.10` / `display-interface-spi 0.5` の組み合わせは `embedded-hal 1.0` 系。
> `esp-idf-hal 0.48` の SPI は `embedded-hal 1.0` を実装しているので整合する。
> ただし `mipidsi` の GC9A01 対応と `Display` の `DrawTarget` 実装は、実装時に docs.rs で再確認すること。

#### 2.4.2 `.cargo/config.toml`

```toml
[build]
target = "xtensa-esp32s3-espidf"

[target.xtensa-esp32s3-espidf]
linker = "ldproxy"
runner = "espflash flash --monitor --flash-size 8mb --partition-table partitions.csv --target-app-partition app0"

[unstable]
build-std = ["std", "panic_abort"]

[env]
MCU = "esp32s3"
# 既存の firmware/.cargo/config.toml は "v5.5"。再現性のため v5.5.5 固定を推奨。
# 変更すると ESP-IDF を再ダウンロードする可能性がある。
ESP_IDF_VERSION = "v5.5.5"
# global = %USERPROFILE%\.espressif（既存設定）。workspace = .embuild（プロジェクト内）
ESP_IDF_TOOLS_INSTALL_DIR = "global"

# CARGO_TARGET_DIR を外に置く場合だけ有効化する
CARGO_WORKSPACE_DIR = { value = "", relative = true }
```

- `[unstable] build-std` は **std をターゲット向けに再ビルド**するために必須。
  ESP32 ターゲットには公式の std バイナリがない。`espup` が `rust-src` を入れる前提。
  入っていない場合は `rustup component add rust-src --toolchain esp`。
- `ESP_IDF_TOOLS_INSTALL_DIR = "global"` は `%USERPROFILE%\.espressif` に置く（既存設定）。
  `"workspace"` にすると `.embuild/espressif` に閉じ込められる（約 1.5–2GB）が、パスが長くなる。
- `MCU` は `esp-idf-sys` が参照する。
- 既存の `firmware/.cargo/config.toml` は `rustflags = ["--cfg", "espidf_time64"]` を持つが、
  IDF 5.x + `libc` 0.2.162 以降では不要（BUILD-OPTIONS の `espidf_time32`/`espidf_time64` の項）。
  残しても実害はないが、新規なら省略してよい。
- **Windows の 88 文字制限**: `esp-idf-sys` は出力ディレクトリが長すぎると
  `Too long output directory` で失敗する。本リポジトリのパスは長いので、
  `CARGO_TARGET_DIR=C:\t` を設定する（既存の `scripts/` と同じ）。
  ```powershell
  $env:CARGO_TARGET_DIR = "C:\t"
  ```
  `subst` では回避できない（`esp-idf-sys` が実パスを見る）。`CARGO_WORKSPACE_DIR` も併用する。

#### 2.4.3 `rust-toolchain.toml`

```toml
[toolchain]
channel = "esp"
```

#### 2.4.4 `build.rs`

```rust
fn main() {
    embuild::espidf::sysenv::output();
}
```

### 2.5 `sdkconfig.defaults`

8MB flash / 8MB OPI PSRAM / Round Display / WiFi + BLE の前提。

```ini
# ---- target / clock ----
CONFIG_IDF_TARGET="esp32s3"
CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ_240=y

# ---- flash: 8MB QIO 80MHz ----
# QIO で起動しない / 文字化けする場合は DIO に落とす（CONFIG_ESPTOOLPY_FLASHMODE_DIO=y）
CONFIG_ESPTOOLPY_FLASHMODE_QIO=y
CONFIG_ESPTOOLPY_FLASHFREQ_80M=y
CONFIG_ESPTOOLPY_FLASHSIZE_8MB=y

# ---- PSRAM: 8MB Octal (ESP32-S3R8) ----
CONFIG_SPIRAM=y
CONFIG_SPIRAM_MODE_OCT=y
CONFIG_SPIRAM_SPEED_80M=y
CONFIG_SPIRAM_USE_MALLOC=y
CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=16384
CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP=y
CONFIG_SPIRAM_MALLOC_RESERVE_INTERNAL=32768
# 性能より内蔵 RAM 節約を優先する場合のみ（初回は off 推奨）
# CONFIG_SPIRAM_FETCH_INSTRUCTIONS=y
# CONFIG_SPIRAM_RODATA=y

# ---- cache line (PSRAM + DMA の false sharing 低減) ----
CONFIG_ESP32S3_DATA_CACHE_LINE_64B=y
CONFIG_ESP32S3_DATA_CACHE_LINE_SIZE=64

# ---- FreeRTOS / task ----
CONFIG_FREERTOS_HZ=1000
CONFIG_ESP_MAIN_TASK_STACK_SIZE=8192
CONFIG_ESP_SYSTEM_EVENT_TASK_STACK_SIZE=4096
CONFIG_FREERTOS_IDLE_TASK_STACKSIZE=4096
CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT=4096

# ---- console ----
# Phase A（まずは USB-Serial-JTAG で生きていることを確認）:
CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=y
CONFIG_ESP_CONSOLE_UART_DEFAULT=n
CONFIG_ESP_CONSOLE_SECONDARY_NONE=y
#
# Phase B（OTG を有効化したら **上の 3 行を消して** 以下を有効にする。
#          UART0 は Round Display が GPIO43/44 を占有しているため使えない）:
# CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=n
# CONFIG_ESP_CONSOLE_NONE=y
# CONFIG_ESP_CONSOLE_SECONDARY_NONE=y

# ---- BLE: NimBLE only ----
CONFIG_BT_ENABLED=y
CONFIG_BT_NIMBLE_ENABLED=y
CONFIG_BT_NIMBLE_ROLE_CENTRAL=y
CONFIG_BT_NIMBLE_ROLE_PERIPHERAL=y
CONFIG_BT_NIMBLE_ROLE_OBSERVER=y
CONFIG_BT_NIMBLE_ROLE_BROADCASTER=y
CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE=8192
# S3 で NimBLE 初期化時に InstrFetchProhibited が出る場合の回避（⚠️ 環境依存）
# CONFIG_BT_NIMBLE_PINNED_TO_CORE_0=y

# ---- WiFi ----
CONFIG_ESP_WIFI_ENABLED=y

# ---- WiFi + BLE coexistence ----
CONFIG_ESP_COEX_SW_COEXIST_ENABLE=y

# ---- logging ----
CONFIG_LOG_DEFAULT_LEVEL_INFO=y

# ---- partition ----
# 重要: CONFIG_PARTITION_TABLE_CUSTOM は設定しない（§2.6）
```

> ⚠️ `sdkconfig.defaults` を変更しても、既に生成済みの `sdkconfig` が残っていると反映されないことがある。
> Phase A → B の切り替え時は `sdkconfig`（生成物）を削除してから再ビルドする。
> `sdkconfig` は git 管理しない（`.gitignore` 推奨）。

補足:

- `CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP=y` は WiFi/lwIP のバッファを PSRAM に逃がすために重要。
- `CONFIG_SPIRAM_MALLOC_RESERVE_INTERNAL=32768` は DMA 用の内蔵 RAM 予約。USB/SPI を動かすなら 32–64KB で調整。
- `CONFIG_SPIRAM_FETCH_INSTRUCTIONS` / `RODATA` は内蔵 RAM を節約できるが、PSRAM からの命令フェッチは遅く、cache miss で UI がカクつく。初回は off。
- `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=y` は **Phase A 専用**。OTG を有効にすると PHY が切り替わり、このコンソールは使えなくなる（§5.5）。

### 2.6 `partitions.csv`（8MB / 3MB app × 2 / LittleFS）

既存の `firmware/blueberry-os/firmware/partitions.csv` は次の構成（3MB app × 2 + 1.875MB LittleFS + coredump）:

```csv
# Name,   Type, SubType, Offset,   Size,     Flags
nvs,       data, nvs,     0x9000,   0x5000,
otadata,   data, ota,     0xe000,   0x2000,
app0,      app,  ota_0,   0x10000,  0x300000,
app1,      app,  ota_1,   0x310000, 0x300000,
littlefs,  data, spiffs,  0x610000, 0x1E0000,
coredump,  data, coredump,0x7F0000, 0x10000,
```

サイズ検算:

- `0x9000 + 0x5000 = 0xE000`
- `0xE000 + 0x2000 = 0x10000`
- `0x10000 + 0x300000 = 0x310000`（64KB aligned ✅）
- `0x310000 + 0x300000 = 0x610000`（64KB aligned ✅）
- `0x610000 + 0x1E0000 = 0x7F0000`
- `0x7F0000 + 0x10000 = 0x800000` = 8MB ✅

補足:

- 既存の app ラベルは `app0` / `app1`。`espflash --target-app-partition app0` を使う。
  新規に `ota_0` / `ota_1` に改名する場合も、**両方同じサイズ**にする。
- `coredump` を外せば LittleFS を `0x1F0000`（1.9375MB）まで広げられる。
  クラッシュ解析を優先するなら既存構成のまま。
- app partition は **0x10000（64KB）境界**に置く。
- `littlefs` の subtype は `spiffs` にしてある。中身を LittleFS でフォーマットしても実害はない（subtype は識別子）。`littlefs` subtype はツール側の対応が揃っていない可能性があるため、無難に `spiffs`。
- `otadata` は OTA に必須。`esp_idf_svc::ota::EspOta` は `ota_0`/`ota_1` を探す。
- `phy_init` は必須ではない（既存構成にも無い）。PHY キャリブレーションデータを固定したい場合だけ追加する。
- **`CONFIG_PARTITION_TABLE_CUSTOM=y` と `CONFIG_PARTITION_TABLE_CUSTOM_FILENAME` は `sdkconfig.defaults` に書かない。**
  `esp-idf-sys` の README が明示している既知の制限:
  > projects that use a custom `partitions.csv`: do not define `CONFIG_PARTITION_TABLE_CUSTOM=y`, `CONFIG_PARTITION_TABLE_[CUSTOM_]FILENAME` in your `sdkconfig.defaults`. The build would not use your custom partitions - nor does it need to. for flashing use `espflash flash [...] --partition-table partitions.csv`
  - <https://github.com/esp-rs/esp-idf/blob/master/esp-idf-sys/README.md#known-limitations>
- パーティションテーブル自体は `espflash` が CSV から生成して 0x8000 に書く。

### 2.7 書き込み（`espflash --partition-table`）

```powershell
# CSV の構文チェック + binary 化（任意）
espflash partition-table partitions.csv --to-binary -o partitions.bin

# ビルド（CARGO_TARGET_DIR=C:\t を設定している場合）
$env:CARGO_TARGET_DIR = "C:\t"
cargo build --release

# 書き込み + モニタ
espflash flash `
  --chip esp32s3 `
  --flash-size 8mb `
  --flash-mode qio `
  --flash-freq 80mhz `
  --partition-table partitions.csv `
  --target-app-partition app0 `
  --monitor `
  C:\t\xtensa-esp32s3-espidf\release\blueberry-os
```

- `--partition-table` を忘れると、ESP-IDF デフォルトの 1MB app テーブルが書かれ、起動しない（または OTA が壊れる）。
- `--flash-size 8mb` はイメージヘッダの flash size を上書きする。`sdkconfig.defaults` の `CONFIG_ESPTOOLPY_FLASHSIZE_8MB` と一致させる。
- `--flash-mode qio` は `sdkconfig.defaults` の `CONFIG_ESPTOOLPY_FLASHMODE_QIO` と一致させる。QIO で不安定なら両方 DIO にする。
- `--target-app-partition app0` を明示しないと、`factory` がない構成で espflash がどの app を書くか曖昧になる。
  （`ota_0` に改名した場合は `app0` ではなく `ota_0`。）
- `espflash.toml` に固定してもよい:
  ```toml
  [idf]
  partition_table = "partitions.csv"
  target_app_partition = "app0"

  [flash]
  size = "8MB"
  mode = "qio"
  frequency = "80MHz"
  ```
  （`espflash.toml` のキー名はバージョンで変わる。4.7 では `[idf]` / `[flash]`。CLI フラグが確実。）

### 2.8 最初の起動確認

```powershell
espflash board-info
espflash monitor
```

期待:

- `rst:0x1 (POWERON_RESET)` 等の ROM ログ
- `I (xxx) cpu_start: ...`
- `Hello, world!`（テンプレートの main）
- `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=y` なら、XIAO の USB-C ポートに COM が見える。

確認用 PowerShell:

```powershell
Get-PnpDevice -PresentOnly |
  Where-Object { $_.InstanceId -like 'USB\VID_303A*' } |
  Format-Table Status, Class, FriendlyName, InstanceId
```

---

## 3. Python 3.14 の互換性リスクと 3.12 フォールバック

### 3.1 公式サポート状況

| 対象 | Python サポート | 出典 |
|---|---|---|
| ESP-IDF v6.1（2026/08） | **3.10 以上**。EIM は 3.10–3.15 をサポート（Windows 含む） | <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/get-started/windows-setup.html> |
| EIM prerequisites | 3.10, 3.11, 3.12, 3.13, **3.14**, 3.15 | <https://docs.espressif.com/projects/idf-im-ui/en/latest/prerequisites.html> |
| ESP-IDF v5.5（2026/07） | **3.9 以上**（上限の明記なし） | <https://docs.espressif.com/projects/esp-idf/en/v5.5.5/esp32/get-started/windows-setup.html> |
| `esp-idf-sys` / `embuild` | `python --version` が **3.6 以上**かだけチェック。venv を作り、IDF の requirements を入れる | `embuild/src/python.rs`, `embuild/src/espidf.rs` |

つまり **バージョンチェックでは 3.14 は弾かれない**。リスクは「IDF の Python 依存パッケージが cp314 wheel を持っているか」に移る。

### 3.2 具体的に詰まりうる箇所

1. **IDF の Python 依存の wheel 不足**
   - `tools/requirements/requirements.core.txt` はバージョンを pin しないが、リリース時の constraints で固定される。
   - `cryptography`, `cffi`, `pyclang`, `tree-sitter` などが cp314 wheel を持たないと、pip がソースビルドに走る。
   - Windows のソースビルドは MSVC Build Tools + Rust（cryptography の場合）が必要で、失敗しやすい。
   - 2026/11 時点の PyPI では `esp-idf-kconfig 3.14.0` と `idf-component-manager 3.1.2` が 3.14 を明示サポート。`pyclang 0.7.0` は 3.14 classifier なし（⚠️）。
2. **free-threaded build（`python3.14t`）は非対応**。通常の GIL ありビルドを使う。
3. **Windows Store の `python.exe` スタブ**
   - `python --version` が Microsoft Store を開く場合、`embuild` の `python --version` パースが失敗する。
   - 「アプリ実行エイリアス」で `python.exe` / `python3.exe` を無効化するか、python.org 版を入れる。
4. **venv の中からさらに venv を作るエラー**
   - `idf_tools.py install-python-env` は既に venv 内だと
     `ERROR: This script was called from a virtual environment, can not create a virtual environment again`
     で落ちる。
   - **自分で `.venv` を作って activate しない**。`esp-idf-sys` に作らせる。
5. **`IDF_PYTHON_ENV_PATH` / `VIRTUAL_ENV` / `PYTHONHOME` の残留**
   - `embuild` は `IDF_PYTHON_ENV_PATH` を remove するが、`VIRTUAL_ENV` は消さない。シェルから未設定にする。

### 3.3 まず 3.14 で試す手順

```powershell
python --version
where python
python -c "import venv, ssl, ctypes; print('python-ok')"
```

- `where python` が `WindowsApps\python.exe` を指すなら Store スタブ。先に無効化する。
- そのまま `cargo build --release -vv` を実行し、`install-python-env` のログを見る。
- 実測（末尾の kuro ログ）では **Python 3.14.7 で `esp-idf-sys` のビルドスクリプトまで到達**している。
  ESP-IDF 本体のビルドは `C:\xo` で再試行中で、3.14 が最終的に通るかは未確定（⚠️）。
- 成功すれば 3.14 のままでよい。**ESP-IDF v5.5.5 で最後まで成功した実績は未検証**（⚠️）。

### 3.4 3.12 へのフォールバック（推奨手順）

```powershell
# 1) Python 3.12 を入れる
winget install -e --id Python.Python.3.12

# 2) 新しい PowerShell を開く
py -0p

# 3) 3.12 を PATH の先頭に置く（venv は作らない）
$env:PATH = "$env:LOCALAPPDATA\Programs\Python\Python312;$env:PATH"
python --version    # Python 3.12.x

# 4) 壊れた IDF Python env を消す（ビルドキャッシュのみ）
#    ESP_IDF_TOOLS_INSTALL_DIR = "global" の場合:
Remove-Item -Recurse -Force "$env:USERPROFILE\.espressif\python_env" -ErrorAction SilentlyContinue
#    "workspace" の場合:
# Remove-Item -Recurse -Force .embuild\espressif\python_env -ErrorAction SilentlyContinue

# 5) 再ビルド
cargo build --release -vv
```

- **`py -3.12 -m venv .venv` → `Activate.ps1` はしない。**
  `esp-idf-sys` が `.embuild/espressif/python_env/idf5.5_py3.12_env` を自分で作る。
  外側 venv を activate すると上記の「venv in venv」エラーになる。
- どうしても外側 venv を使いたい場合は、`VIRTUAL_ENV` を unset し、`IDF_PYTHON_ENV_PATH` も unset する。
- PATH を恒久化するなら「システム環境変数」で 3.12 を 3.14 より前に置く。ただし他の Python ツールに影響するので、セッション限定を推奨。

### 3.5 判断フロー

```
cargo build -vv
├─ OK → 3.14 のまま
├─ pip の wheel build で失敗
│   └─ 3.12 へ（§3.4）
├─ venv 作成で失敗
│   ├─ Store スタブ → エイリアス無効化
│   └─ 外側 venv → deactivate / VIRTUAL_ENV unset
└─ idf_tools.py で失敗
    └─ python_env を削除 → 3.12 へ
```

---

## 4. `esp-idf-sys` の `extra_components`（C コンポーネント連携）

### 4.1 仕組み

`esp-idf-sys` は ESP-IDF の CMake ビルドを cargo から駆動する。追加の ESP-IDF コンポーネントを
ビルドし、必要なら bindgen で Rust バインディングを生成できる。

`Cargo.toml` の root crate（または直接依存）に書く:

```toml
[[package.metadata.esp-idf-sys.extra_components]]
# ローカルのコンポーネントディレクトリ（Cargo.toml からの相対パス）
component_dirs = ["components/my_component"]

# もしくは IDF Component Registry の remote component
remote_component = { name = "espressif/mdns", version = "1.*" }

# bindgen 用の C ヘッダ（任意）
bindings_header = "bindings.h"

# 独立した Rust モジュールに分ける（任意）
bindings_module = "my_component"
```

フィールド:

| フィールド | 意味 |
|---|---|
| `component_dirs` | コンポーネントディレクトリ、またはコンポーネントを含むディレクトリ。複数可 |
| `remote_component` | `idf_component.yml` の dependencies に相当。`name`, `version`, `git`, `path`, `service_url` |
| `bindings_header` | このヘッダから bindgen で Rust FFI を生成 |
| `bindings_module` | 生成先を `esp_idf_sys::<module>` に分離。省略時は crate root に混ぜる。同じ IDF ヘッダを再度 include すると bindings が重複する点に注意 |

- 設定は **root crate と直接依存の `Cargo.toml`** だけが見られる（推移的依存は無視）。
- 環境変数 `ESP_IDF_SYS_EXTRA_COMPONENTS_FILE` でも指定できる。
- remote component は IDF Component Manager が `.embuild/.../managed_components` に落とし、
  workspace に `components_<chip>.lock` を作る。
- 公式ドキュメント: <https://github.com/esp-rs/esp-idf/blob/master/esp-idf-sys/BUILD-OPTIONS.md#extra-esp-idf-components>

### 4.2 すぐ関係する例: mDNS

`esp-idf-svc` の `EspMdns` は、`espressif/mdns` コンポーネントが有効なときだけ実体を持つ
（`#[cfg(esp_idf_comp_espressif__mdns_enabled)]`）。使うなら:

```toml
[[package.metadata.esp-idf-sys.extra_components]]
remote_component = { name = "espressif/mdns", version = "1.*" }
```

### 4.3 TinyUSB（USB の Plan B）

```toml
[[package.metadata.esp-idf-sys.extra_components]]
remote_component = { name = "espressif/esp_tinyusb", version = "3.*" }
bindings_header = "tinyusb_bindings.h"
bindings_module = "tinyusb"
```

`tinyusb_bindings.h`:

```c
#pragma once
#include "tinyusb.h"

#if CONFIG_TINYUSB_CDC_ENABLED
#include "tinyusb_cdc_acm.h"
#endif

#if CONFIG_TINYUSB_MSC_ENABLED
#include "tinyusb_msc.h"
#endif
```

`sdkconfig.defaults`:

```ini
CONFIG_TINYUSB_CDC_ENABLED=y
CONFIG_TINYUSB_MSC_ENABLED=y
```

- 2026/11 時点の `espressif/esp_tinyusb` は **3.0.1**（2026-11-13）、IDF >= 5.3 要求。
  <https://components.espressif.com/components/espressif/esp_tinyusb>
- `esp-idf-sys 0.39.0` は esp_tinyusb **v2.x** のヘッダ差異（`tinyusb_types.h` / `tusb_tasks.h` の廃止）を
  吸収する修正が入っている（CHANGELOG 0.39.0 の Fixed）。v3.x は `bindings.h` の
  `__has_include` 分岐で扱う実装になっているが、**3.0.1 での実ビルドは未検証**（⚠️）。
- IDF 内蔵の TinyUSB ではなく **remote component** 扱い。`CONFIG_TINYUSB_*` を有効にしないと
  ヘッダが存在せず bindgen が失敗する。
- `esp-idf-sys` の `bindings.h` は `ESP_IDF_COMP_ESPRESSIF__ESP_TINYUSB_ENABLED` が立っていれば
  `tinyusb.h` / `tinyusb_cdc_acm.h` / `tinyusb_msc.h` を include する（`__has_include` で v2/v3 を分岐）。
  そのため、`bindings_header` を付けずに crate root の `esp_idf_sys::tusb_*` を使える可能性がある。
  上記の `bindings_module` 方式は「TinyUSB だけを別モジュールに隔離したい」場合の例（⚠️ 重複 bindings に注意）。

### 4.4 LVGL / Berry（将来用。今回は使わない）

LVGL:

```toml
[[package.metadata.esp-idf-sys.extra_components]]
remote_component = { name = "lvgl/lvgl", version = "9.*" }
bindings_header = "lvgl_bindings.h"
bindings_module = "lvgl"
```

- LVGL は C。`bindings_header` で `lvgl.h` を include し、`esp_idf_sys::lvgl` から unsafe で叩く。
- `esp_lvgl_port` も使うなら `espressif/esp_lvgl_port` を追加。
- ただし本プロジェクトは `embedded-graphics` + 自作ウィジェットの方針なので、**今は不要**。

Berry:

```toml
[[package.metadata.esp-idf-sys.extra_components]]
component_dirs = ["components/berry"]
bindings_header = "berry_bindings.h"
bindings_module = "berry"
```

- Berry は Component Registry に無いので vendoring が必要。
- Berry の Makefile ベースのビルドを `CMakeLists.txt` + `idf_component_register()` で包む必要がある。
- 本プロジェクトは Berry 互換サブセットを Rust (`berry-sub`) で再実装する方針なので、**C の Berry は入れない**。

### 4.5 `extra_components` の限界

| 制限 | 内容 |
|---|---|
| 対象が C のみ | bindgen は C++ をそのまま解析できない。C++ コンポーネントは `extern "C"` の薄いラッパーを書く必要がある |
| root + 直接依存のみ | 推移的依存の `Cargo.toml` メタデータは見られない |
| 安全ラッパーなし | 生成されるのは `unsafe extern "C"` のみ。型安全・ライフタイム保証は自分で書く |
| Kconfig の順序 | コンポーネントの `Kconfig` シンボルは `sdkconfig.defaults` に書けるが、コンポーネント追加前は未定義。ビルド順に依存 |
| 名前衝突 | IDF 本体と同名のコンポーネントは追加できない |
| サイズ | コンポーネントのコードはそのまま app partition を消費する |
| offline build | remote component は Component Manager のキャッシュ / lock file に依存。CI では事前取得が必要 |
| bindgen の前提 | libclang が必要。`espup` が入れる LLVM と `LIBCLANG_PATH` に依存 |
| ビルドフラグ | コンポーネント側の C/C++ フラグ（例外、RTTI、最適化）が IDF 全体と一致しないとリンク時に壊れることがある |
| `main` コンポーネント不可 | `app_main` を持つ `main` コンポーネントの置き換えはできない |

> 本プロジェクトでは **今は何も追加しない**。mDNS が必要になった時点で `espressif/mdns` だけ追加する。
> TinyUSB は USB 移植が失敗した場合の Plan B（§5.7）。

---

## 5. USB OTG 移植計画

### 5.1 `esp-hal` の S3 USB OTG ドライバの場所

`esp-hal 1.2.3` のツリー（tag `esp-hal-v1.2.3` を想定。monorepo のタグ規約。違う場合は Releases で確認）:

| パス | サイズ（main 時点） | 役割 |
|---|---:|---|
| `esp-hal/src/usb/mod.rs` | 164B | `otg` と `usb_serial_jtag` の振り分け |
| `esp-hal/src/usb/otg/mod.rs` | 9,886B | `Usb::new_fs`、PHY/clock 初期化、割り込みハンドラ、`UsbOtgInfo` |
| `esp-hal/src/usb/otg/embassy_usb_device.rs` | 4,244B | `embassy_usb_driver::Driver` 実装。`OtgDriver` への橋渡し |
| `esp-hal/src/usb/otg/fs_pins.rs` | 922B | GPIO19/20 の drive strength 設定 |
| `esp-hal/src/usb/otg/ll/esp32s3.rs` | 178B | `LPWR.usb_conf` の PHY select |
| `esp-hal/src/usb/usb_serial_jtag/` | — | **別物**。今回は使わない |

リンク:

- <https://github.com/esp-rs/esp-hal/tree/main/esp-hal/src/usb/otg>
- <https://github.com/esp-rs/esp-hal/blob/main/esp-hal/src/usb/otg/mod.rs>
- <https://github.com/esp-rs/esp-hal/blob/main/esp-hal/src/usb/otg/embassy_usb_device.rs>
- <https://github.com/esp-rs/esp-hal/blob/main/esp-hal/src/usb/otg/fs_pins.rs>
- <https://github.com/esp-rs/esp-hal/blob/main/esp-hal/src/usb/otg/ll/esp32s3.rs>

**プロトコル本体はここではない。** `embassy-usb-synopsys-otg 0.4.0` が
DWC OTG のコア制御・エンドポイント・FIFO・割り込み処理を持つ。`esp-hal` 側は
「SoC 固有の PHY/clock/割り込み/ペリフェラルをどう初期化するか」の glue に過ぎない。

### 5.2 依存関係

`esp-hal` の `Cargo.toml`（main）:

```toml
embassy-usb-driver       = { version = "0.2", optional = true }
embassy-usb-synopsys-otg = { version = "0.4.0", optional = true, features = ["host"] }
```

公開されている `embassy-usb-synopsys-otg 0.4.0` の依存（crates.io API）:

| crate | 要求 | 必須 |
|---|---|---|
| `embassy-usb-driver` | `^0.2.2` | yes |
| `embassy-time` | `^0.5.1` | **yes**（device でも必須） |
| `embassy-sync` | `^0.8.0` | yes |
| `portable-atomic` | `^1` | yes |
| `critical-section` | `^1.1` | yes |

したがって、IDF 側でも **`embassy-time` のドライバが必要**。
`esp-idf-svc` の `embassy-time-driver` feature を使う（§2.4.1）。

`embassy-usb 0.6.0` も `embassy-usb-driver ^0.2.0` / `embassy-time ^0.5.1` / `embassy-sync ^0.8.0` なので整合する。

### 5.3 移植対象（glue）と置換表

`esp-hal` のコードをそのまま IDF プロジェクトにコピーすると、以下の依存で壊れる。
1 つずつ IDF の API に置き換える。

| `esp-hal` の要素 | 何に依存しているか | IDF 側の置換 |
|---|---|---|
| `USB_FS::PTR` | `esp-hal` PAC のペリフェラル定数 | **生ポインタ `0x6008_0000`**（S3 の OTG base。`USB0`） |
| `PeripheralGuard::new(Peripheral::UsbFs)` | `esp-hal` のペリフェラル参照カウント | `periph_module_enable(PERIPH_USB_MODULE)` + `OnceLock` で一回だけ |
| `#[handler(priority = Priority::max())]` | `esp-hal-procmacros` の割り込みベクタ生成 | `esp_intr_alloc(ETS_USB_INTR_SOURCE, ESP_INTR_FLAG_LEVEL1, handler, arg, &handle)` |
| `bind_peri_interrupt` / `disable_peri_interrupt_on_all_cores` | `esp-hal` の `InterruptHandler` | `esp_intr_alloc` / `esp_intr_free` |
| `InputSignal::USB_FS_IDDIG.connect_to(&Level::High)` 等 | `esp-hal` の GPIO matrix 抽象化 | `gpio_matrix_in` に定数（`GPIO_MATRIX_CONST_ONE_INPUT` / `ZERO`）を渡す、または `esp_rom_gpio_connect_in_signal` |
| `fs_pins::configure()` | `esp-hal` の `Pin` trait + `IO_MUX` | `gpio_set_drive_capability(GPIO_NUM_19/20, GPIO_DRIVE_CAP_3)` |
| `USB_WRAP::regs().otg_conf()` | `esp-hal` PAC | 同じ `USB_WRAP` base `0x6003_9000` を直接 R/W |
| `LPWR::regs().usb_conf()` | `esp-hal` PAC | `RTCCNTL.usb_conf`（同じレジスタ） |
| `property!("usb_otg.fifo_depth_words")` | `esp-metadata` 生成定数 | **256**（S3 の `usb_otg.fifo_depth_words`） |
| `rx_fifo_extra_words: 30` | 固定値 | そのまま |
| `StateStorage<7>` | `embassy-usb-synopsys-otg` | そのまま（CDC+MSC なら 5 endpoint で足りる） |
| `calculate_trdt_fn`（常に `5`） | FS 用固定値 | そのまま |
| `Peripheral::UsbFs` の clock | `esp-hal` の clock control | `periph_module_enable(PERIPH_USB_MODULE)`（`PCR.usb`） |

重要なアドレス（S3）:

| レジスタブロック | アドレス | 出典 |
|---|---:|---|
| USB OTG (`USB0`) | `0x6008_0000` | ESP-IDF `esp32s3.peripherals.ld` の `USB0 = 0x60080000` |
| USB_WRAP | `0x6003_9000` | 同上 `USB_WRAP = 0x60039000` |
| USB_SERIAL_JTAG / USB_DEVICE | `0x6003_8000` | **混同注意**。OTG ではない |
| OTG interrupt source | `ETS_USB_INTR_SOURCE` | ESP-IDF `soc/esp32s3/include/soc/interrupts.h` |
| USB-Serial-JTAG interrupt | `ETS_USB_SERIAL_JTAG_INTR_SOURCE` | 同上 |

> ⚠️ `docs.rs` の `esp32s3-hal::peripherals::USB_DEVICE::PTR` は `0x60038000` を指すが、これは
> **USB Serial/JTAG** のブロック。OTG は `USB_FS` / `USB0` 側の `0x60080000`。
> ここを取り違えると「レジスタは読めるが enumerate しない」になる。

### 5.4 IDF 側の統合コード（イメージ）

```rust
use core::sync::atomic::{AtomicBool, Ordering};
use esp_idf_svc::sys;

const USB_OTG_BASE: usize = 0x6008_0000;
const USB_WRAP_BASE: usize = 0x6003_9000;

static INIT: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn otg_isr(_arg: *mut core::ffi::c_void) {
    // embassy-usb-synopsys-otg::on_interrupt(Otg::from_ptr(...), &STATE)
    // STATE は 'static。ISR 内では block しない。
}

fn usb_init_once() -> Result<(), esp_idf_svc::sys::EspError> {
    if INIT.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    unsafe {
        // 1) OTG のペリフェラル clock を有効化
        sys::periph_module_enable(sys::periph_module_t_PERIPH_USB_MODULE);

        // 2) PHY を OTG 側へ（USB_WRAP.otg_conf / RTCCNTL.usb_conf）
        //    esp-hal の common_init() と同じビットを立てる:
        //    pad_enable=1, phy_sel=0, clk_en=1,
        //    ahb_clk_force_on=1, phy_clk_force_on=1
        //    RTCCNTL.usb_conf.sw_hw_usb_phy_sel=1, sw_usb_phy_sel=1

        // 3) D+/D- の drive strength
        sys::gpio_set_drive_capability(19, sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_3);
        sys::gpio_set_drive_capability(20, sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_3);

        // 4) VBUS/ID の定数入力
        //    gpio_matrix_in(GPIO_MATRIX_CONST_ONE_INPUT, USB_FS_VBUSVALID, false) 等

        // 5) 割り込み
        let mut handle: sys::intr_handle_t = core::ptr::null_mut();
        let err = sys::esp_intr_alloc(
            sys::ETS_USB_INTR_SOURCE as i32,
            sys::ESP_INTR_FLAG_LEVEL1 as i32,
            Some(otg_isr),
            core::ptr::null_mut(),
            &mut handle,
        );
        if err != 0 {
            return Err(esp_idf_svc::sys::EspError::from(err).unwrap());
        }
    }

    Ok(())
}
```

実際の `on_interrupt` 呼び出し・`State` の保持は `embassy_usb_device.rs` の構造をそのまま使う。
`Usb` 型は「`UsbOtgInfo` を持つだけのゼロサイズに近い構造体」に置き換える。

`embassy_usb_device::Driver::new` に渡す `ep_out_buffer` は、**全 OUT endpoint の max packet size の合計以上**が必要。
CDC (64B) + MSC (64B) なら 128B 以上。必ず内蔵 RAM に置く（`static mut` か `MALLOC_CAP_INTERNAL`）。

Phase B（`CONFIG_ESP_CONSOLE_NONE=y`）では `EspLogger` の出力先がない。
`log::set_logger` で「CDC の TX に書く logger」を自作するか、`esp_println` 相当の実装を CDC に向ける。
起動直後（USB 初期化前）のログは失われる前提で、`esp_rom_printf` は使わない（UART0 を汚す）。

> ⚠️ 上記の `sys::periph_module_t_PERIPH_USB_MODULE` / `sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_3` は
> bindgen が生成する名前の**想定**。実際の名前は `cargo doc -p esp-idf-sys --open` で確認する。
> `esp_intr_alloc` のハンドラ型・`intr_handle_t` の型も同様。
>
> ⚠️ `ETS_USB_INTR_SOURCE` が `esp_idf_sys` の bindings に含まれない場合がある。
> その場合は `[[package.metadata.esp-idf-sys.extra_components]] bindings_header = "bindings.h"` で
> `#include "soc/interrupts.h"` を足すか、`soc/interrupts.h` の数値を直書きする。
> `ETS_USB_INTR_SOURCE` は `soc/interrupts.h` の enum で、S3 では USB OTG のレベル割り込み源。

### 5.5 リスク（clock / interrupt / peripheral ownership）

| リスク | 内容 | 対策 |
|---|---|---|
| **PHY の排他** | S3 は USB-OTG と USB-Serial-JTAG が同一 PHY を共有。同時使用不可。OTG 有効時は Serial-JTAG のダウンロードも不可 | `CONFIG_ESP_CONSOLE_NONE=y`、`usb_serial_jtag_driver_install` を呼ばない。書き込みは手動 boot（§8） |
| **割り込みベクタの二重管理** | `#[handler]` は `esp-hal` のベクタテーブルに置く。IDF は `esp_intr_alloc` で管理する。混ぜるとベクタが壊れる | `esp_intr_alloc` + `extern "C" fn` に書き換える。`esp-hal` の `InterruptHandler` は使わない |
| **割り込み優先度** | `Priority::max()` は Xtensa の最高レベル相当。FreeRTOS の critical section と衝突する | `ESP_INTR_FLAG_LEVEL1` を使う。USB FS には十分 |
| **clock の二重制御** | `PeripheralGuard` の Drop が clock を切る。IDF の `periph_module_disable` と競合 | `PeripheralGuard` を削除し、`OnceLock` で一回だけ enable。Drop で disable しない |
| **PHY レジスタの競合** | `USB_WRAP` / `RTCCNTL.usb_conf` は IDF の `usb_phy` / `usb_serial_jtag` も触る | OTG 初期化前に Serial-JTAG を完全に止める。`usb_phy` の deinit を呼ばない |
| **DMA バッファの場所** | `embassy-usb` に渡す `&mut [u8]` が PSRAM だと DMA 非対応・cache 不整合の可能性 | `heap_caps_aligned_alloc(64, size, MALLOC_CAP_INTERNAL)`（必要なら `MALLOC_CAP_8BIT` も OR）で内蔵 RAM に確保。`Vec` をそのまま渡さない |
| **flash 書き込み中の ISR** | NVS/OTA の flash 書き込み中は cache が止まる。USB ISR が flash 上のコードを実行すると落ちる | `ESP_INTR_FLAG_IRAM` は embassy 全体を IRAM に置けないため使わない。flash 操作中は USB 割り込みを mask するか、`esp_ota` を USB 停止中に実行 |
| **watchdog** | USB タスクが `block_on` で長時間戻らないと TWDT に踏まれる | USB タスクを TWDT の監視対象外にするか、定期的に `esp_task_wdt_reset` |
| **Windows の列挙** | 複合デバイスで IAD がないと COM が作られない | `embassy_usb::Builder::composite_with_iads()` を使う。CDC の functional descriptor を正しく出す |
| **`esp-hal` PAC のバージョン差** | `esp-hal` 1.2.3 と IDF 5.5.5 でレジスタ定義が微妙に違う可能性 | コピーするのは 1.2.3 のタグから。IDF 側の `soc/usb_reg.h` と突き合わせる |
| **`embassy-time` ドライバ未初期化** | `Timer::after` が panic する | `esp-idf-svc` の `embassy-time-driver` feature を必ず有効化 |
| **`block_on` の waker** | `embassy-executor` の `arch-std` waker は ISR 安全でない | `esp_idf_svc::hal::task::block_on` を使う。`Notifier` は `interrupt::active()` を見て `xTaskGenericNotifyFromISR` を呼ぶ実装になっている（`esp-idf-hal/src/task.rs`） |

### 5.6 2ターン実験計画（CDC + MSC の enumerate）

#### Turn 1: glue を IDF に載せ、CDC だけで enumerate させる

目的: **「esp-hal の OTG glue が IDF の clock/割り込み/ペリフェラル管理と共存できるか」**を最短で判定する。
MSC はまだ入れない。

作業:

1. `firmware/blueberry-os/firmware/src/usb/` に `esp-hal 1.2.3` の以下をコピー:
   - `otg/mod.rs`
   - `otg/embassy_usb_device.rs`
   - `otg/fs_pins.rs`
   - `otg/ll/esp32s3.rs`
2. §5.3 の置換表に従って、PAC / `#[handler]` / `PeripheralGuard` を IDF API に置換。
3. `esp_idf_svc::hal::task::block_on` を専用 `std::thread`（stack 16KB）で回し、
   `UsbDevice::run()` を poll する。
4. `embassy_usb::class::cdc_acm::CdcAcmClass` のみの descriptor を構築。
5. `CONFIG_ESP_CONSOLE_NONE=y`、`CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=n`。
6. ファームウェアは CDC に 1 行ログを出し、受信したバイトをそのまま返す echo にする。

ビルド:

```powershell
$env:CARGO_TARGET_DIR = "C:\t"
cargo build --release -vv
espflash flash --chip esp32s3 --flash-size 8mb --flash-mode qio --flash-freq 80mhz `
  --partition-table partitions.csv --target-app-partition app0 `
  C:\t\xtensa-esp32s3-espidf\release\blueberry-os
```

確認:

```powershell
# 1) デバイスが見えるか
Get-PnpDevice -PresentOnly |
  Where-Object { $_.InstanceId -like 'USB\VID_303A*' } |
  Format-Table Status, Class, FriendlyName, InstanceId

# 2) COM ポート
[System.IO.Ports.SerialPort]::GetPortNames()

# 3) echo（COMx は環境に合わせる）
$p = [System.IO.Ports.SerialPort]::new(
  "COM7", 115200,
  [System.IO.Ports.Parity]::None,
  8,
  [System.IO.Ports.StopBits]::One
)
$p.Open()
$p.WriteLine("ping")
Start-Sleep -Milliseconds 200
$p.ReadLine()
$p.Close()
```

**Pass（Turn 1 成功）:**

- `cargo build --release` がリンクまで通る（`esp_intr_alloc` の未定義参照なし）。
- 起動から **3 秒以内**に Windows がデバイスを認識する。
- VID/PID が期待値（既存仕様は `303A:82A0`）。デバイスクラスが CDC として見える。
  - ⚠️ `303A` は Espressif の VID。開発中の流用はよいが、製品では自分の VID/PID を取得する
    （例: <https://pid.codes/>）。`303A:1001` は ROM の USB-Serial-JTAG なので使わない。
  - PID は `docs/spec/usb.md` のプレースホルダ。リリース前に確定する。
- `COMx` が現れ、`ping` に対して 1 行以内に応答する。
- 1KB の送受信が **100ms 以内**、連続 100KB が **10 秒以内**（≒10KB/s 以上）。
- 5 分間、panic / `Guru Meditation` / WDT reset がない。
- アイドル時の CPU 使用率が過度に高くない（割り込みストームがない）。

**Fail（Turn 1 失敗）:**

- リンク時に `esp_intr_alloc` / `periph_module_enable` の型不一致。
- 起動直後に `Guru Meditation` / `Interrupt wdt timeout`。
- デバイスが全く列挙されない（60 秒待っても `USB\VID_303A*` が出ない）。
- 列挙はするが `This device cannot start (Code 10)`。
- `ping` が返らない、または数秒で disconnect を繰り返す。

Fail 時の切り分け:

1. USB_WRAP の `phy_sel` を読んで、OTG 側になっているか確認。
2. `ETS_USB_INTR_SOURCE` の割り込みが発火しているか、`esp_intr_alloc` の戻り値を確認。
3. `embassy-usb-synopsys-otg` の `StateStorage` サイズと FIFO depth を確認。
4. `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG` が残っていないか確認。
5. それでもダメなら Plan B（§5.7）へ。

#### Turn 2: CDC + MSC 複合、SD カードを丸ごと見せる

目的: **「CDC と MSC を同時に動かし、ホストから見た SD カードが再マウント後も壊れないか」**を判定する。
既存の `docs/spec/usb.md` の方針（MSC = SD カード全体、LUN 0、512B セクタ）に合わせる。

作業:

1. `embassy_usb::class::msc` の `MscClass` を追加。CDC + MSC の composite descriptor（IAD 付き）。
2. MSC の backing store は **Round Display の microSD（SPI, CS = GPIO3）**。
   - `embedded-sdmmc` の `SdCard` を、`embassy-usb` MSC が要求する block device trait に
     合わせるアダプタを書いて渡す（`embedded-storage` の `NorFlash` 相当。512B 単位）。
   - 既定は **read-only**。書き込みは `usb msc rw` で明示的に有効化する。
   - SD は LCD と SPI バスを共有する。`Mutex` でバスを排他し、MSC 転送中は UI の描画を止める。
3. 挿入されていない場合は `TEST UNIT READY` に `0x02/0x3A`（Medium not present）を返す。
4. CDC はログ + 簡易シェルに使う。`usb msc on/off` を実装。
5. 10 分間の soak（CDC echo + MSC 読み書き + WiFi/BLE 初期化）。

> 代替案: SD ではなく LittleFS 内の FAT イメージ（`disk.img`）を MSC で見せることもできる。
> ただし既存仕様は「SD を丸ごと見せる」なので、Turn 2 では SD を優先する。
> `disk.img` 方式は「内部ストレージをホストに見せたい」場合の将来オプション。

確認:

```powershell
Get-Disk | Where-Object { $_.BusType -eq 'USB' } | Format-Table Number, FriendlyName, Size, PartitionStyle
Get-Volume | Where-Object { $_.DriveType -eq 'Removable' } | Format-Table DriveLetter, FileSystem, Size

# 書き込み
$d = "E:\"
"hello" | Out-File "$d\test.txt"
Get-FileHash "$d\test.txt"

# 1MB のスループット
fsutil file createnew "$d\1mb.bin" 1048576
Measure-Command { Copy-Item "$d\1mb.bin" "$d\1mb-copy.bin" }
```

**Pass（Turn 2 成功）:**

- Windows が MSC を **5 秒以内**にマウントする（「フォーマットしますか」が出ない）。
- 1MB の書き込みが **10 秒以内**（≒100KB/s 以上）。
- アンマウント → 再マウント後も `test.txt` のハッシュが一致する。
- CDC echo が MSC 転送中も **1% 未満の取りこぼし**で動き続ける。
- 10 分間の soak で panic / WDT / ヒープリーク（空きヒープの変動が ±4KB 以内）がない。
- `espflash monitor` を CDC に対して開いてログが読める（書き込みは別途手動 boot）。

**Fail（Turn 2 失敗）:**

- ホストが「フォーマットが必要」と表示する（FAT イメージのジオメトリ不正）。
- MSC の write で `CSW` が返らずタイムアウトする。
- 再マウントでファイルが消える / ハッシュが変わる。
- CDC が MSC 転送中に落ちる（バッファ不足 / endpoint 競合）。
- 10 分以内に `LoadProhibited` / `StoreProhibited`。

### 5.7 Plan B: `espressif/esp_tinyusb`（C 実装）

Turn 1 が Fail した場合、あるいはスケジュール優先なら、**IDF の TinyUSB を C のまま使う**。

- `esp-idf-sys 0.39.0` は `esp_tinyusb` v2.x の bindings を生成できる（v3.0.1 は未検証。§4.3）。
- Rust からは `tinyusb_driver_install` / `tinyusb_cdcacm_write_queue` / `tinyusb_msc_*` を unsafe で呼ぶ。
- `embassy-usb` ではないが、CDC + MSC の機能は同等。実績が多い。
- デメリット: C の記述量が増える、Rust の型安全がない、`embassy-usb` の non-blocking API ではない。

判断基準:

| 状況 | 選択 |
|---|---|
| Turn 1 が Pass | そのまま Turn 2 へ（純Rust路線を継続） |
| Turn 1 が Fail し、原因が割り込み/clock の 1 点 | 修正して Turn 1 を再試行（1 回まで） |
| Turn 1 が 2 回 Fail | Plan B（`esp_tinyusb`）に切り替え |
| スケジュール優先 | 最初から Plan B。純Rustは後続フェーズで再挑戦 |

---

## 6. WiFi/BLE の境界

### 6.1 `esp-idf-svc` が提供するもの

`esp-idf-svc 0.54.2` の `src/` にあるモジュール:

| モジュール | 提供物 | 前提 |
|---|---|---|
| `wifi` | `EspWifi`, `WifiDriver`, `BlockingWifi`, `AsyncWifi`, `Configuration::{Client, AccessPoint, Mixed}`, `AuthMethod`, `Protocol`, `PowerSave` | `esp_wifi`（IDF 内蔵） |
| `ble` | NimBLE の型付きラッパー: GAP / GATT Server / GATT Client / L2CAP | `CONFIG_BT_ENABLED=y`, `CONFIG_BT_NIMBLE_ENABLED=y` |
| `bt` | Bluedroid（Classic + BLE） | 不要なら無効化 |
| `http` | `client::EspHttpConnection`, `server::EspHttpServer`, TLS | `esp_http_client` / `esp_http_server` |
| `ota` | `EspOta`, `EspOtaUpdate` | `otadata` + `app0`/`app1`（または `ota_0`/`ota_1`） |
| `nvs` | `EspNvs`, `EspNvsPartition`, `NvsDefault` | `nvs` partition |
| `mdns` | `EspMdns` | **`espressif/mdns` コンポーネントが必要**（§4.2） |
| `sntp` | `EspSntp` | lwIP SNTP |
| `mqtt` | `EspMqttClient` | `mqtt` コンポーネント（IDF 6 では external 化） |
| `ws` | WebSocket client/server | `esp_http_server` 等 |
| `eth` | `EspEth` | Ethernet |
| `espnow` | ESP-NOW | `esp_wifi` |
| `timer` | `EspTimer` | `esp_timer` |
| `tls` | `EspTls`, `EspAsyncTls` | mbedTLS |
| `fs` | VFS マウント（FAT / SPIFFS 等） | `esp_vfs_*` |
| `partition` | `EspPartition` | `esp_partition` |
| `eventloop` | イベントループ | `esp_event` |
| `hal` | `esp-idf-hal` の re-export | — |

### 6.2 境界の引き方

- **Rust が持つもの**: 状態機械、ポリシー、UI、ファイル管理、USB CDC/MSC、スケジューラ、シェル。
- **C が持つもの**: WiFi/BT のコントローラ + ホスト、RF キャリブレーション、coexistence、lwIP/netif、DHCP、mbedTLS、OTA の flash 操作。
- **モデムの分割**:
  S3 では `peripherals.modem.split()` で `(WifiModem, BluetoothModem)` に分けられる
  （`esp-idf-hal/src/modem.rs`）。`EspWifi::new(wifi_modem, ...)` と `BleDriver::new(bt_modem, ...)` に
  それぞれ渡す。`Modem` を片方に丸ごと渡すと、もう片方が作れない。
- **スレッド境界**:
  - `EspWifi` は IDF の event loop / WiFi タスクの上で動く。Rust 側は `BlockingWifi` を専用スレッドに置くか、`AsyncWifi` を `block_on` で回す。
  - BLE は NimBLE のホストタスクが C 側で動く。Rust の `BleDriver` + `ble::gap` / `ble::gatt` はコールバックでイベントを受ける。
    コールバックは NimBLE のホストタスク上で走るので、重い処理は `std::sync::mpsc` / `embassy_sync::Channel` で
    Rust のワーカースレッドに渡す。コールバック内で block しない。
  - USB は Rust の専用スレッド（§5.4）。WiFi/BLE の C タスクと Rust の USB タスクを混ぜない。
- **`std::net` は使えない**:
  Rust の `std::net` は ESP-IDF では `unsupported` バックエンドに落ちる（`library/std/src/sys/net/connection/mod.rs` の `_ => unsupported`）。
  TCP/UDP は `esp-idf-svc::http` / `mqtt` / `tls` を使うか、`esp_idf_sys` の lwIP socket API を直接叩く。
  <https://github.com/rust-lang/rust/blob/master/library/std/src/sys/net/connection/mod.rs>
- **`std::fs` は VFS 経由で動く**:
  FAT / SPIFFS / LittleFS を `esp_vfs_*` でマウントすれば、`std::fs` の `File` / `OpenOptions` が使える。
  LittleFS を Rust の `littlefs2` で直接使う場合は VFS を通らないので、`std::fs` とは別 API になる。
  `std::thread` / `std::sync` / `std::time` は FreeRTOS の上で動く。

### 6.3 なぜ純Rust WiFi/BLE が現実的でないか

1. **`esp-radio 1.0.0-beta.1` は beta**（2026/09）。`esp-hal` の `unstable` feature が必須。
2. **MSRV 1.100.0**。手元の Rust 1.98.1 ではビルドできない。`esp` ツールチェーンのバージョンも別途確認が必要。
   <https://github.com/esp-rs/esp-hal/blob/main/esp-radio/README.md>
3. **Wi-Fi/BT の blobs 前提**。`esp-radio` は `esp-wireless-drivers-3rdparty` の C バイナリをリンクする。
   「純Rust」と言っても RF 部分は blobs。
4. **`esp-radio` は no_std 前提**で、`esp_netif` / lwIP / DHCP / mDNS / SNTP を持たない。
   `embassy-net` + `smoltcp` を自分で組み合わせる必要がある。
5. **BLE ホストは TrouBLE**。NimBLE ではない。GATT/GAP のカバレッジ、ペアリング、ボンディング、L2CAP の挙動が IDF と異なる。
6. **`esp-wifi 0.15.1` は superseded**（2025/10 が最後）。新規採用しない。
7. **`esp-radio` と `esp-idf-svc` の同居は想定されていない**。両方が radio / ペリフェラルを所有する。
8. **認証・coexistence・WPA3・ESP-NOW** は C スタックが成熟。再実装はスコープ外。

結論: **WiFi/BLE は ESP-IDF C のまま**。Rust は「上物」だけを持つ。これは README の方針（零Cは不可）と一致する。

---

## 7. パーティション / flash / PSRAM の制約

### 7.1 8MB flash のマップ

```
0x000000  bootloader (最大 0x8000)
0x008000  partition table (0x1000)
0x009000  nvs           0x5000  (20KB)
0x00E000  otadata       0x2000  (8KB)
0x010000  app0 / ota_0  0x300000 (3MB)
0x310000  app1 / ota_1  0x300000 (3MB)
0x610000  littlefs      0x1E0000 (1.875MB)
0x7F0000  coredump      0x10000  (64KB)
0x800000  end
```

- app slot は 3MB。Rust std + WiFi + BLE + USB + UI なら 1.5–2.2MB に収まる見込み（§7.2）。
- LittleFS は 1.875MB（coredump を外せば 1.9375MB）。UI アセット / ログ / スクリプトを置く。
  MSC は SD カードを見せる設計（`docs/spec/usb.md`）なので、LittleFS に `disk.img` を置く必要はない。
- coredump は 64KB。クラッシュ解析に使う。不要なら LittleFS に回す。
- OTA を諦めれば `factory` 6MB + LittleFS 1.9MB も可能。ただし A/B 更新ができなくなる。

### 7.2 app サイズの予算（推定）

以下は **推定**。実際は `cargo build --release` 後に `espflash save-image` で測る。

| 要素 | 推定 flash | 備考 |
|---|---:|---|
| ESP-IDF core + FreeRTOS + lwIP + mbedTLS | 350–500KB | C の最小構成 |
| WiFi | +200–300KB | 参考: IDF の `wifi/power_save` 例は S3 で約 757KB（C のみ） |
| BLE NimBLE（S3、controller は ROM） | +150–250KB | 参考: `bluetooth/nimble/power_save` 例は S3 で約 570KB（C のみ） |
| Rust std + panic_abort | +300–500KB | `-Zbuild-std`、`opt-level="s"` |
| `esp-idf-svc` / `esp-idf-hal` | +80–150KB | |
| `embassy-usb` + CDC/MSC + glue | +30–60KB | |
| `embedded-graphics` + `mipidsi` | +40–80KB | |
| LittleFS | +30–50KB | |
| `rhai`（機能削減） | +300–600KB | フロート/モジュール/インデックスを切る |
| Slint（software renderer + fonts） | +1.2–2.0MB | WiFi/BLE と同居すると 3MB 超の可能性大 |
| アプリロジック | +100–300KB | |
| **合計（Rhai なし、Slint なし）** | **約 1.5–2.0MB** | 3MB に余裕 |
| **合計（Rhai あり）** | **約 2.0–2.6MB** | 3MB に収まるが余裕は少ない |
| **合計（Slint あり）** | **約 3.0–4.5MB** | 3MB slot には収まらない可能性が高い |

参考: ESP-IDF の実測例（S3、C のみ）
- BLE NimBLE power_save: total image 570,161 bytes
- WiFi power_save: total image 756,517 bytes
- WiFi + BLE + libmad: total image 1,086,257 bytes
  <https://github.com/espressif/esp-idf/issues/16220>

Rust std の分は別途 300–500KB 乗る。Rhai を入れるなら、`only_i32` / `no_float` / `no_module` / `no_time` / `no_index` で削る。
Slint を入れるなら、3MB × 2 を諦めて `factory` 6MB 構成にするか、WiFi/BLE のどちらかを落とす。

### 7.3 PSRAM と DMA のルール

- PSRAM は **8MB Octal**（ESP32-S3R8）。`CONFIG_SPIRAM_MODE_OCT=y`。
- `CONFIG_SPIRAM_USE_MALLOC=y` により、大きな `malloc` は PSRAM に落ちる。Rust の `Vec` / `Box` も同様。
- **DMA バッファは内蔵 RAM に置く**:
  - USB OTG の descriptor / FIFO / `ep_out_buffer`
  - SPI LCD の DMA 転送バッファ
  - SD の DMA バッファ
  - 対策: `heap_caps_aligned_alloc(64, size, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT)`。
    `Vec<u8>` をそのまま渡さない。
- **cache line 64B** に合わせて、共有バッファは 64B アラインにする。
- **framebuffer は PSRAM でよい**（CPU が描画し、SPI DMA は内蔵 RAM の bounce buffer 経由）。
  240×240×2B = 115,200B。1 枚なら PSRAM、2 枚なら 230KB で内蔵 RAM は厳しい。
- **WiFi/lwIP のバッファ**は `CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP=y` で PSRAM に逃がす。
- **PSRAM の GPIO**: OPI PSRAM は GPIO33–37 を使う。Round Display は GPIO2–9, 43, 44 なので衝突しない。
- **USB の D+/D-** は GPIO19/20。Round Display は使わない。

### 7.4 UI スタックの選択

| 選択肢 | 長所 | 短所 | 判断 |
|---|---|---|---|
| `embedded-graphics 0.8.2` + `mipidsi` | 軽い、no_std、決定的、Rust だけで完結 | ウィジェットなし、テキスト/レイアウトは自作 | **本命**（README 方針） |
| Slint 1.19 + `renderer-software` | 宣言的 UI、アニメーション、豊富なウィジェット | サイズ大、ESP-IDF std 向けの公式サポートは薄い、カスタム Platform 実装が必要 | 将来の選択肢。3MB slot とは両立しにくい |
| LVGL 9（C + `esp_lvgl_port`） | 実績、ウィジェット、日本語フォント | C 依存、`extra_components`、サイズ | 却下（README 方針） |

Slint を Rust std + ESP-IDF で使う実例:

- Slint 公式の Waveshare ESP32-S3 + `esp-idf-hal` 例:
  <https://github.com/slint-ui/Waveshare-ESP32-S3-Touch-LCD-5-esp-idf-hal-Slint>
  - `slint = { version = "1.10", default-features = false, features = ["compat-1-2", "unsafe-single-threaded", "libm", "renderer-software"] }`
  - `slint-build` で `embed_resources(EmbedForSoftwareRenderer)` + `with_sdf_fonts(true)`
  - `esp-idf-svc 0.51` ベース。0.54 でも同様の構成は可能と推測（⚠️ 未検証）。
- Slint の MCU ドキュメント:
  <https://docs.slint.dev/latest/docs/slint/guide/platforms/embedded/>
- Slint の C++ ESP-IDF コンポーネント:
  <https://docs.slint.dev/latest/docs/cpp/mcu/esp-idf/>

Slint の注意:

- `mcu-board-support` は crates.io 未公開（git 依存）で、no_std + esp-hal 前提。
  ESP-IDF std では使えない。
- ESP-IDF std では `renderer-software` + 自前 `Platform` 実装が必要。
- `unsafe-single-threaded` は「UI を 1 スレッドからだけ触る」約束。USB/WiFi スレッドから UI を触らない。
- フォント/画像を埋め込むと flash が増える。SDF フォント + 圧縮を検討。

**推奨**: まず `embedded-graphics` で 240×240 の Round Display を動かす。Slint は「UI が複雑になって、かつ 3MB slot を捨てられる」段階で再評価する。

### 7.5 OTA を維持するか

| 構成 | app | storage | OTA | 向き |
|---|---|---|---|---|
| A/B OTA（本ドキュメント） | 3MB × 2 | 1.9MB | 可 | 製品。WiFi 経由の更新 |
| 単一 app | 6MB | 1.9MB | 不可 | UI 大規模 / Slint / デバッグ |
| A/B 縮小 | 2.5MB × 2 | 2.9MB | 可 | app を 2.5MB 以下に抑える場合 |

- `EspOta` は `otadata` + `ota_0`/`ota_1` を要求する。
- `espflash` で書き込むのは `app0`（既存ラベル）。OTA 後は `app1` から起動する。
- OTA 中は USB MSC を止める（flash 書き込みと USB ISR の競合を避ける）。

---

## 8. 最初のビルド手順と既知のブロッカー

### 8.1 コピペ用シーケンス（PowerShell）

```powershell
# 0) 前提確認
rustc --version          # 1.98.1
cargo --version
python --version         # 3.14.7
git --version

# 1) ホストツール
cargo install espup --locked
cargo install ldproxy --locked
cargo install espflash --locked
cargo install cargo-espflash --locked
cargo install cargo-generate --locked

# 2) Xtensa ツールチェーン
espup install --targets esp32s3 --std

# 3) 新しい PowerShell を開く（環境変数の反映）
rustup toolchain list
cargo +esp --version

# 4) プロジェクトへ移動（クレート本体は firmware/blueberry-os/firmware/）
cd firmware/blueberry-os/firmware

# 4.1) Windows の 88 文字制限を回避
$env:CARGO_TARGET_DIR = "C:\t"

# 5) 雛形（未作成なら）
#    TEMP で cargo generate し、.cargo/ build.rs rust-toolchain.toml をコピー
#    Cargo.toml / sdkconfig.defaults / partitions.csv は本ドキュメントの内容で置く
#    既存の scripts/setup.ps1 / scripts/build-short.cmd があればそれを使う

# 6) ビルド（初回は IDF のダウンロード + コンパイルで 20–40 分）
cargo build --release -vv

# 7) サイズ確認（ELF のサイズ。正確な app image サイズは save-image で）
Get-Item C:\t\xtensa-esp32s3-espidf\release\blueberry-os | Select-Object Length

# 参考: llvm-size が入っていればセクション別に見られる
# llvm-size C:\t\xtensa-esp32s3-espidf\release\blueberry-os

# 参考: app image の実サイズを測る場合は `espflash save-image --help` を見て
#       4.7 の引数（--chip / --merge / 出力先）を確認してから実行する

# 8) 書き込み（Phase A: USB-Serial-JTAG コンソール）
espflash flash `
  --chip esp32s3 `
  --flash-size 8mb `
  --flash-mode qio `
  --flash-freq 80mhz `
  --partition-table partitions.csv `
  --target-app-partition app0 `
  --monitor `
  C:\t\xtensa-esp32s3-espidf\release\blueberry-os
```

> `CARGO_TARGET_DIR` を設定しない場合、ELF は
> `target\xtensa-esp32s3-espidf\release\blueberry-os` にある。ただし本リポジトリのパスでは
> `esp-idf-sys` の 88 文字制限に当たる可能性が高い。
>
> 実測ログ（末尾の kuro ログ）では `C:\xo` にミラーする `scripts/build-short.cmd` を使っている。
> `STATUS.md` は `C:\t` と書いている。**どちらでもよいが、`scripts/` の実装を正とする**。
> 書き込みは `scripts/flash.cmd COMx` が用意されている。

初回ビルドの目安:

| 段階 | 時間（推定） |
|---|---|
| `espup install`（ダウンロード含む） | 5–15 分 |
| 初回 `cargo build`（IDF clone + tools + コンパイル） | 20–40 分 |
| 2 回目以降（インクリメンタル） | 1–3 分 |
| `cargo clean` 後 | 10–20 分 |

### 8.2 既知のブロッカー

| # | ブロッカー | 症状 | 対策 |
|---|---|---|---|
| 1 | **USB PHY の排他** | OTG を有効にすると `espflash monitor` / 書き込みができない | `CONFIG_ESP_CONSOLE_NONE=y`。書き込みは BOOT を押しながら RESET → `espflash` |
| 2 | **UART0 ピンの占有** | Round Display が GPIO43（BL）と GPIO44（touch INT）を使う。UART0 コンソールの逃げ道がない | USB CDC をログ兼コンソールにする。UART は諦める |
| 3 | **`esp-hal` の割り込みベクタ** | `#[handler]` をそのまま使うとリンク/起動時に壊れる | `esp_intr_alloc` + `extern "C" fn` に置換（§5.3） |
| 4 | **`PeripheralGuard` の Drop** | USB タスク終了時に clock が切られ、再初期化できない | `PeripheralGuard` を削除。`OnceLock` で一回だけ init |
| 5 | **DMA バッファが PSRAM** | 列挙はするが転送が途中で止まる / 文字化け | `MALLOC_CAP_INTERNAL` で確保。64B アライン |
| 6 | **`esp32-nimble` と 0.54** | `esp-idf-svc` の型が二重化、または 0.53 にダウングレードされる | `esp_idf_svc::ble` を使う。`esp32-nimble` を依存から外す |
| 7 | **Python 3.14 の wheel 不足** | `pip install` がソースビルドで失敗 | 3.12 にフォールバック（§3.4） |
| 8 | **venv in venv** | `This script was called from a virtual environment...` | 外側 venv を activate しない。`VIRTUAL_ENV` を unset |
| 9 | **`CONFIG_PARTITION_TABLE_CUSTOM`** | ビルドは通るが、書き込んだテーブルと食い違う | `sdkconfig.defaults` に書かない。`espflash --partition-table` を使う |
| 10 | **`--partition-table` 忘れ** | 起動直後に `invalid header` / `partition table` エラー | 書き込みコマンドに必ず付ける |
| 11 | **`embassy-time` ドライバ未初期化** | 起動直後に panic（`embassy-time` の driver 不在） | `esp-idf-svc` の `embassy-time-driver` feature を有効化 |
| 12 | **`std::net` 非対応** | `TcpStream::connect` が `Unsupported` を返す | `esp-idf-svc::http` / `mqtt` / `tls` を使う |
| 13 | **NimBLE の core pin** | `InstrFetchProhibited` で起動ループ | `CONFIG_BT_NIMBLE_PINNED_TO_CORE_0=y` を試す（⚠️ 環境依存） |
| 14 | **`espflash` の MSRV** | `cargo install espflash` が Rust 1.95 未満で失敗 | Rust 1.98.1 なので問題なし。古い場合は `rustup update` |
| 15 | **VS Build Tools 不在** | `cargo install` が `link.exe` 不在で失敗 | VS Installer で C++ ワークロードを追加 |
| 16 | **GitHub API rate limit** | `espup install` が 403 | `GITHUB_TOKEN` を設定 |
| 17 | **長いパス / 日本語パス** | IDF の CMake が失敗 | リポジトリを ASCII パスに置く。本リポジトリは ASCII で OK |
| 18 | **PSRAM の ECC / 温度** | 8MB の一部が使えない | XIAO は通常 ECC off。`CONFIG_SPIRAM_ECC_ENABLE` を入れない |
| 19 | **Round Display の LCD reset** | 画面が点かない | Round Display は LCD reset が GPIO に出ていない（基板リセット共有）。`mipidsi` の reset は `None` |
| 20 | **backlight の UART 干渉** | 起動時に画面が flicker する | UART0 を使わない。`CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG` または NONE |
| 21 | **`esp-idf-sys` の 88 文字制限** | `Too long output directory` でビルドできない | `CARGO_TARGET_DIR=C:\t` か `C:\xo` ミラー + `CARGO_WORKSPACE_DIR`。`subst` は不可。`scripts/build-short.cmd` を正とする |
| 22 | **`ESP_IDF_VERSION` の差** | 既存は `v5.5`、本書は `v5.5.5`。変更すると IDF を再取得 | 既存環境に合わせるなら `v5.5` のまま。再現性優先なら `v5.5.5` |
| 23 | **`partitions.csv` のラベル** | 既存は `app0`/`app1`。`--target-app-partition ota_0` は失敗 | `--target-app-partition app0` を使う |

### 8.3 手動 boot モード（OTG 有効後の書き込み）

1. XIAO の **BOOT** ボタンを押したままにする。
2. **RESET** を押して離す。
3. **BOOT** を離す。
4. `espflash flash ...` を実行（ROM の USB-Serial-JTAG が見える）。
5. 書き込み後、RESET で通常起動。

> OTG アプリが動いている間は、ホストからは CDC/MSC に見える。ROM のダウンロードモードに入るには上記の手動操作が必要。
> eFuse `USB_PHY_SEL` を焼いて OTG 側を既定にすることもできるが、**不可逆**なのでやらない。
> <https://docs.espressif.com/projects/esp-usb/en/latest/esp32s3/usb_device.html>

---

## 9. 参考リンク（一次情報）

### Rust / ESP-IDF

- Rust on ESP Book: <https://docs.espressif.com/projects/rust/book/>
- `esp-idf` monorepo: <https://github.com/esp-rs/esp-idf>
- `esp-idf-sys` BUILD-OPTIONS: <https://github.com/esp-rs/esp-idf/blob/master/esp-idf-sys/BUILD-OPTIONS.md>
- `esp-idf-sys` README（Known limitations）: <https://github.com/esp-rs/esp-idf/blob/master/esp-idf-sys/README.md>
- `esp-idf-template`: <https://github.com/esp-rs/esp-idf-template>
- `esp-idf-template` prerequisites: <https://github.com/esp-rs/esp-idf-template#prerequisites>
- `espflash`: <https://github.com/esp-rs/espflash>
- `espup`: <https://github.com/esp-rs/espup>
- `embuild`（Python チェック / venv）: <https://github.com/ivmarkov/embuild>

### ESP-IDF（C 側）

- Windows setup: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/get-started/windows-setup.html>
- v5.5 Windows setup（Python 3.9+）: <https://docs.espressif.com/projects/esp-idf/en/v5.5.5/esp32/get-started/windows-setup.html>
- EIM prerequisites（Python 3.10–3.15）: <https://docs.espressif.com/projects/idf-im-ui/en/latest/prerequisites.html>
- Partition tables: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/partition-tables.html>
- External RAM: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/external-ram.html>
- USB Device Stack（PHY 共有）: <https://docs.espressif.com/projects/esp-usb/en/latest/esp32s3/usb_device.html>
- USB Serial/JTAG console: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-guides/usb-serial-jtag-console.html>
- DFU / USB PHY: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-guides/dfu.html>
- `esp_tinyusb` component: <https://components.espressif.com/components/espressif/esp_tinyusb>

### esp-hal / embassy

- `esp-hal` USB OTG: <https://github.com/esp-rs/esp-hal/tree/main/esp-hal/src/usb/otg>
- `esp-hal` S3 metadata（`fifo_depth_words = 256`）: <https://github.com/esp-rs/esp-hal/blob/main/esp-metadata/devices/esp32s3/soc.toml>
- `embassy-usb`: <https://github.com/embassy-rs/embassy/tree/main/embassy-usb>
- `embassy-usb-synopsys-otg`: <https://crates.io/crates/embassy-usb-synopsys-otg>
- `esp-radio` README（MSRV 1.100 / blobs）: <https://github.com/esp-rs/esp-hal/blob/main/esp-radio/README.md>
- `esp-wifi`（superseded）: <https://crates.io/crates/esp-wifi>

### ハードウェア

- XIAO ESP32-S3 wiki（8MB PSRAM + 8MB flash）: <https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/>
- Round Display wiki: <https://wiki.seeedstudio.com/get_start_round_display/>
- Round Display pin config（espp）: <https://github.com/esp-cpp/espp/blob/main/components/seeed-studio-round-display/include/seeed-studio-round-display.hpp>
- ESP32-S3 datasheet: <https://documentation.espressif.com/esp32-s3_datasheet_en.pdf>

### UI

- `embedded-graphics`: <https://github.com/embedded-graphics/embedded-graphics>
- `mipidsi`: <https://github.com/almindor/mipidsi>
- Slint MCU: <https://docs.slint.dev/latest/docs/slint/guide/platforms/embedded/>
- Slint ESP-IDF C++: <https://docs.slint.dev/latest/docs/cpp/mcu/esp-idf/>
- Slint Rust + esp-idf-hal example: <https://github.com/slint-ui/Waveshare-ESP32-S3-Touch-LCD-5-esp-idf-hal-Slint>

### Rust std

- `std::net` の ESP-IDF 非対応（`_ => unsupported`）: <https://github.com/rust-lang/rust/blob/master/library/std/src/sys/net/connection/mod.rs>

---

## 10. 未検証・要確認リスト

| # | 項目 | なぜ未検証か | 確認方法 |
|---|---|---|---|
| 1 | Python 3.14.7 + ESP-IDF v5.5.5 の組合せ | v5.5 の docs は 3.9+ としか書いていない。constraints の wheel は未確認 | `cargo build -vv` で `install-python-env` を通す |
| 2 | `esp-hal 1.2.3` の OTG glue が IDF 5.5.5 でリンクできるか | 実際にコピーしていない | Turn 1 のビルド |
| 3 | `ETS_USB_INTR_SOURCE` の割り込み優先度 | `ESP_INTR_FLAG_LEVEL1` で足りるか未検証 | Turn 1 で割り込み発火を確認 |
| 4 | `USB_WRAP` / `RTCCNTL.usb_conf` の IDF 側初期化との競合 | IDF の `usb_phy` 実装を読んでいない | Turn 1 で PHY レジスタをダンプ |
| 5 | `embassy-usb 0.6` の MSC API の正確な trait bound | docs.rs の該当ページが 404。main は 0.7-dev | 実装時に `cargo doc --open` で確認 |
| 6 | `mipidsi 0.10` の GC9A01 対応と reset なし設定 | 実機で動かしていない | 画面点灯テスト |
| 7 | Round Display の LCD reset が本当に未接続か | espp の設定と Seeed の TFT_eSPI 設定からの推定 | 実機の schematic 確認 |
| 8 | `rhai 1.27` の実サイズ（機能削減時） | ビルドしていない | `cargo bloat` / `espflash save-image` |
| 9 | Slint 1.19 + esp-idf-svc 0.54 の組合せ | 公式例は 0.51 / Slint 1.10 | 小さい Slint サンプルで検証 |
| 10 | `esp32-nimble 0.13` と `esp-idf-svc 0.54` の二重解決の実挙動 | 実際にビルドしていない | `cargo tree -d` で確認 |
| 11 | `CONFIG_BT_NIMBLE_PINNED_TO_CORE_0` の必要性 | 第三者の sdkconfig 例のみ | NimBLE 初期化ログを確認 |
| 12 | 8MB PSRAM の実効容量 / ECC | 実機で `esp_psram_get_size()` を呼んでいない | `espflash monitor` で確認 |
| 13 | USB MSC の Windows 挙動（FAT イメージ） | 実装していない | Turn 2 |
| 14 | `espflash 4.7` の `--target-app-partition` の正確な挙動 | ソースのフラグ定義は確認したが実機未確認 | `espflash flash --help` |
| 15 | `esp-idf-svc 0.54.2` の `ble` が IDF 5.5.5 で有効か | 0.53 の CHANGELOG に 5.5+ の修正がある | `CONFIG_BT_NIMBLE_ENABLED=y` でビルド |

---

## 付録 A. Round Display のピン（実装メモ）

| 信号 | XIAO 名 | GPIO | 備考 |
|---|---|---:|---|
| LCD SCK | D8 | 7 | SPI2 (FSPI) |
| LCD MOSI | D10 | 9 | |
| LCD MISO | D9 | 8 | SD と共用 |
| LCD CS | D1 | 2 | |
| LCD DC | D3 | 4 | |
| LCD BL | D6 | 43 | active high。UART0 TX と衝突 |
| LCD RST | — | — | 基板リセット共有（推定） |
| Touch SDA | D4 | 5 | I2C, 0x2E (CHSC6X) |
| Touch SCL | D5 | 6 | |
| Touch INT | D7 | 44 | UART0 RX と衝突 |
| SD CS | D2 | 3 | FAT32, SPI 共用 |
| RTC | — | 5/6 | PCF8563（I2C。アドレスは実装時に確認） |
| USB D- | — | 19 | OTG / Serial-JTAG 共用 |
| USB D+ | — | 20 | OTG / Serial-JTAG 共用 |

出典:

- <https://github.com/esp-cpp/espp/blob/main/components/seeed-studio-round-display/include/seeed-studio-round-display.hpp>
- <https://github.com/Seeed-Studio/Seeed_Arduino_RoundDisplay/blob/main/src/lv_xiao_round_screen.h>
- <https://wiki.seeedstudio.com/get_start_round_display/>

注意:

- GPIO3（SD CS）は S3 の strapping pin（JTAG signal source）。起動時に high である必要がある。SD カード未挿入でも CS は pull-up で high。
- GPIO43/44 は UART0 の既定ピン。Round Display を付けたまま UART0 コンソールを使うと、backlight が点滅したり touch INT と衝突する。
- LCD と SD は SPI バスを共有する。`SpiDriver` を 1 つ作り、CS を切り替える。`&mut` の排他が必要なので、`Mutex` でバスを包む。

---

## 付録 B. 参考: 最小 `main.rs` の形

```rust
use esp_idf_svc::log::EspLogger;

fn main() {
    // これを 1 回呼ばないと esp-idf-sys のランタイムパッチがリンクされない
    esp_idf_svc::sys::link_patches();
    EspLogger::initialize_default();

    log::info!("blueberry-os boot");

    // Phase A: USB-Serial-JTAG console でここまで来ることを確認
    // Phase B: USB OTG 初期化 → CDC/MSC

    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
```

`?` を使いたい場合は `Cargo.toml` に `anyhow = "1"` を追加し、
`fn main() -> anyhow::Result<()>` に変える（テンプレートの構成に合わせる）。

---

## 付録 C. 判断サマリ

| 質問 | 回答 |
|---|---|
| std + `esp-idf-svc` は今も現役か | ✅ はい。0.54.2 が 2026/11/26 に出ている |
| `esp-hal` の OTG をそのまま依存にできるか | ❌ できない。`no_std` 前提で IDF と共存できない。glue をコピーする |
| 移植量はどれくらいか | 約 15KB / 4 ファイル。プロトコル本体は `embassy-usb-synopsys-otg` |
| 最大のリスクは | USB PHY の排他（Serial-JTAG と同時使用不可）+ UART ピン占有 |
| WiFi/BLE を純Rustにできるか | ❌ 現実的でない。`esp-radio` は beta / MSRV 1.100 / blobs |
| Python 3.14 でいけるか | ⚠️ 試す価値あり。ダメなら 3.12。ESP-IDF 6.x は公式サポート |
| 3MB × 2 + 1.9MB LittleFS は足りるか | ✅ WiFi + BLE + Rhai までなら足りる見込み。Slint は厳しい |
| 最初にやるべきことは | `espup install --targets esp32s3 --std` → テンプレートをビルド → USB-Serial-JTAG コンソールで L チカ |
| その次は | Turn 1（CDC のみ）→ Turn 2（CDC + MSC） |


---

## 実測ログ (2026/11/27, kuro)

このリポジトリで実際に試した結果。

### 導入済み

- `espup` 0.19.0 / `cargo-espflash` 4.7.0 (`cargo install --locked`)
- Xtensa Rust `1.98.1.0`:
  `espup install -k -v 1.98.1.0 -s -t esp32s3`
  - 通常の `espup install` は GitHub API のレート制限で失敗した。`-k` で回避。
  - `C:\Users\<user>\export-esp.ps1` が生成されるが、実行ポリシーで
    dot-source できない環境がある。`scripts/build.ps1` は
    `RUSTUP_TOOLCHAIN=esp` と `LIBCLANG_PATH` を直接設定する。
- CMake 4.4.5 / Ninja 1.13.2:
  `py -3.14 -m pip install --user cmake ninja`
  - `cmake.exe` は `%APPDATA%\Python\Python314\Scripts`、
    `ninja.exe` は `%LOCALAPPDATA%\Python\pythoncore-3.14-64\Scripts`。

### 判明したブロッカー

- **Windows のパス長**: `esp-idf-sys 0.39.0` が
  `Error: Too long output directory ... Shorten your project path ...`
  で失敗する。`subst` は不可。`C:\xo` にミラーしてビルドする
  `scripts/build-short.cmd` を用意した。
- `esp-idf-svc 0.54.2` のRust側ビルドは成功。ESP-IDF本体のビルドは
  `C:\xo` で再試行中。
- Python 3.14.7 で `esp-idf-sys` のビルドスクリプトまでは到達。
  ESP-IDF が 3.14 を拒否する場合は 3.12 を追加する。

### 実機

- まだ書き込みしていない。USB接続とCOMポートを確認後、
  `scripts/flash.cmd COMx` で書き込む。


### ESP-IDF submodule clone (Windows Git/MSYS)

- Windows の Git for Windows では `git submodule` が
  `dofork: child -1 ... died unexpectedly` /
  `fork: Resource temporarily unavailable` で失敗した。
- WSL Ubuntu-26.04 の git 2.53 で
  `/mnt/c/Users/<user>/.espressif/esp-idf/v5.5` の submodule を初期化する
  回避策を `scripts/fix-idf-submodules.cmd` に用意した。
- `CARGO_TARGET_DIR` を crate root の外に置くと `esp-idf-sys` の
  `cargo metadata` が crate root を見失う。`.cargo/config.toml` に
  `CARGO_WORKSPACE_DIR = { value = "", relative = true }` を追加して解決。
