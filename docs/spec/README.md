# blueberry-os 仕様書

- Status: **Draft 0.1**
- Date: 2026-11-27
- Scope: XIAO ESP32-S3 + Seeed Round Display 上で動く小型アプリOSの仕様
- 実装状況: 仕様のみ。`host/` のクレートはスタブ、`firmware/` の実装は未着手。

このディレクトリは blueberry-os の**実装より先行する仕様**を置く。仕様と実装が食い違った
場合は、まずこの仕様を更新し、その差分をレビューする。推測で埋めた箇所は
「未検証」と明記する。

## 1. ドキュメント一覧

| ファイル | 内容 | 状態 |
|---|---|---|
| [`os.md`](os.md) | 目的、ブート、カーネル、サービス、イベント、設定、ログ、シェル、権限、セーフモード、OTA、電源、パーティション、ロードマップ、受入基準 | Draft 0.1 |
| [`script.md`](script.md) | Berry-Sub v0.1 の字句・型・文・式・スコープ・ネイティブモジュール・資源制限・エラー・互換性 | Draft 0.1 |
| [`ui.md`](ui.md) | 240x240 丸型画面、表示リスト、ウィジェット、レイアウト、タッチ、テーマ、フォント、フレームループ、性能予算 | Draft 0.1 |
| [`usb.md`](usb.md) | CDC + MSC 複合デバイス、ディスクリプタ、エンドポイント、SD 排他、OTG 移植計画、2ターンゲート、代替案 | Draft 0.1 / ゲート未検証 |

補助資料:

- `docs/research/rust-esp32s3.md` — ツールチェーン調査（作成済み）
- `docs/research/usb-otg.md` — OTG 移植調査（未作成。P5 のゲート前に追加）

## 2. 確定事項（変更しない）

以下はプロジェクト開始時に固定した決定であり、仕様書側の都合で変更しない。
変更が必要になった場合は、ユーザーの明示的な承認を別途得る。

1. **カーネル**: Rust（`std`）を ESP-IDF 上で動かす。`esp-idf-svc` を使う。
2. **UI**: pure Rust の `embedded-graphics` と自作の最小ウィジェット群。LVGL は使わない。
3. **スクリプト**: Berry 互換サブセット **Berry-Sub v0.1** を Rust でクリーンルーム実装する。
   Berry の C ソースは使わない。
4. **USB**: pure Rust の `embassy-usb` クラス（CDC + MSC）。ESP32-S3 の USB OTG
   低レベルドライバは `esp-hal` から再利用・移植する。**2ターンゲート**を置き、
   失敗時は C の TinyUSB へ、それも失敗時は MSC を落とす。
5. **WiFi / BLE**: ESP-IDF の C 実装のまま。このハードで Zero-C は不可能。
6. **ツールチェーン**: Cargo + `espup` + `cargo-espflash`。PlatformIO は使わない。
7. **UI 言語**: 英語のみ。日本語フォントは積まない。
8. **バッテリー**: 対応する。ADC は A0/D0。
9. **長期プロジェクト**: P0〜P6 の段階開発。各段階でデバッグと受入基準を満たしてから次へ進む。

## 3. ハードウェア前提

### 3.1 確認済み（Seeed の公開情報）

| 項目 | 値 |
|---|---|
| MCU | ESP32-S3（XIAO ESP32-S3、240 MHz、デュアルコア） |
| 内蔵 SRAM | 512 KiB |
| PSRAM | 8 MiB（XIAO ESP32-S3 の搭載品） |
| Flash | 8 MiB |
| 画面 | GC9A01、240x240、RGB565、SPI |
| タッチ | CHSC6X、I2C 7bit アドレス `0x2E`、INT = D7 |
| RTC | PCF8563、I2C 7bit アドレス `0x51` |
| SD | SPI、CS = D2、SCK = D8、MOSI = D10、MISO = D9 |
| バッテリー | A0/D0、分圧比 1/2 を想定 |
| LCD | CS = D1、DC = D3、SCK = D8、MOSI = D10、BL = D6 |
| LCD RST | 基板リセット共有。専用 GPIO なし（未検証） |
| LCD MISO | 未接続（SD の MISO と共有しない） |
| USB | ESP32-S3 内蔵 OTG、D- = GPIO19、D+ = GPIO20、Full-Speed |

ピンは Seeed の Round Display 回路図・Wiki に基づく。CHSC6X ではなく FT6236 と
書く資料も存在するため、実機の I2C スキャンで **P1 に再確認**する。

### 3.2 未検証（実機で確認する）

- GC9A01 の 80 MHz SPI 動作（基板配線・CS 立ち上がり・DMA の取りこぼし）
- CHSC6X のレポート形式（6 バイト、先頭バイトの意味、座標範囲）
- PCF8563 の INT が XIAO の GPIO に配線されているか（アラーム wake に必要）
- バッテリー分圧比と ADC 校正（`mv = adc_mv * 2` は仮定）
- 充電状態を GPIO で読めるか（Round Display には STAT ピンが見当たらない）
- USB OTG と ESP-IDF の共存（[`usb.md`](usb.md) のゲート）
- ESP-IDF の Python 3.14 対応（3.11/3.12 の venv を推奨）
- Rust `esp-idf-svc` と対象 ESP-IDF バージョンの組み合わせ

## 4. 読み順

1. [`os.md`](os.md) — 全体像、用語、ブート、資源配分
2. [`script.md`](script.md) — アプリの書き方と実行モデル
3. [`ui.md`](ui.md) — 画面と入力の契約
4. [`usb.md`](usb.md) — 外部インタフェースと最大の技術リスク

## 5. 表記規約

- 要求レベルは RFC 2119 に倣う。
  - **MUST / 必須**: 満たさなければ受入不可。
  - **MUST NOT / 禁止**。
  - **SHOULD / 推奨**: 例外は理由を記録する。
  - **MAY / 任意**。
- コード識別子、API 名、型名、パス、コマンドは英語のまま書く。
- 時刻は特に断らない限り UTC。ログのタイムスタンプは UTC、表示だけローカル変換する。
- サイズは KiB / MiB（1 KiB = 1024 bytes）。フラッシュのオフセットは 16 進。
- 「未検証」は、実機・ツールチェーン・上流クレートのいずれかで確認していない主張を指す。

## 6. バージョニングと変更手続き

- 仕様書全体のバージョンは `0.x`。破壊的変更は minor を上げる。
- 各ドキュメントは独立に `Draft` / `Review` / `Frozen` を持つ。
- 実装中に見つかった仕様の穴は、実装を止めて該当ドキュメントに追記し、変更理由を
  `CHANGELOG.md` に記録する（この仕様書群の外の運用）。
- 未検証事項を「検証済み」に変えるときは、確認方法と日付を同じ行に追記する。

## 7. 現時点の実装状況

P0 のホスト実装は `host/` にあり、`cargo test` で 138 テストが通る
（`docs/STATUS.md`、2026-11-27 時点）。ファームウェアはビルド・書き込みに成功し、
実機起動は BOOT (GPIO0) ストラップ解除待ち。

| 領域 | 状態 |
|---|---|
| `host/crates/berry-sub` | lexer/parser/evaluator、スコープ/クロージャ、list/map、資源制限。22 テスト |
| `host/crates/blueberry-os-core` | event bus、service、supervisor、shell parser。46 + 3 doc テスト |
| `host/crates/blueberry-ui` | geometry、color、display list、widget、円クリップ、hit-test。26 + 1 doc |
| `host/crates/blueberry-drivers` | GC9A01 init/window/pixel streaming、CHSC6X decode、電池 %、backlight。14 |
| `host/crates/blueberry-runtime` | Berry native `ui`/`fs`、permissions、path sandbox。7 |
| `host/crates/blueberry-manifest` | 依存なし JSON parser、`manifest.json` 検証。8 |
| `host/crates/blueberry-pkg` | package scan、重複検出、permission mapping、runtime 生成。6 |
| `host/crates/blueberry-render` | `embedded-graphics` renderer、RGB565 framebuffer、launcher demo。5 |
| `firmware/` | `esp-idf-svc` の骨格。ビルド検証中、書き込み未検証 |
| 仕様 | 本ディレクトリ（Draft 0.1） |

P0 の意図的な簡略化:

- `Service` は `start/stop/health` の簡易 trait。`ServiceContext`、依存グラフ、
  高度な再起動ポリシーは P1。
- `ui` は `title/label/button/list/toast/progress/clear` の簡易 API。
  座標、widget id、`opts` は P1。
- `fs` は `/apps/<id>/...` の絶対パスのみ。`..`、`\`、相対パスを拒否する。
- Berry VM は `Rc<RefCell<...>>` で、app 終了時に VM ごと破棄する。
  循環 GC は P1。
- ファームウェアのツールチェーンは未導入。現在の環境には Python 3.14.7
  しか無く、ESP-IDF のツールが 3.14 で動くかは**未検証**。3.11/3.12 の
  venv を用意する（`docs/research/rust-esp32s3.md`、`scripts/setup.ps1`）。

## 8. この仕様で決めたこと（要約）

- 単一のフォアグラウンド script アプリ。バックグラウンド script は v0.1 では動かさない。
- カーネルはマイクロカーネルではなく、FreeRTOS 上の協調サービス集合。
- 画面は full framebuffer（RGB565、115.2 KiB）を内部 SRAM に置く。確保失敗時は
  16 ラインのストライプ描画へ落とす。
- パーティションは 3 MiB アプリ x2 + 1.875 MiB LittleFS + 64 KiB coredump。
- USB は CDC + MSC を常時複合。MSC は SD のみを露出し、FAT をアンマウントして排他する。
- Berry-Sub はクラス・例外・ユーザー import・無名関数を v0.1 の非目標とする。
- セーフモードは「3 回連続の起動失敗」「BOOT 長押し」「明示コマンド」で入る。
- OTA は A/B とロールバック。v0.1 は署名検証をせず SHA-256 とイメージ整合性のみ。
