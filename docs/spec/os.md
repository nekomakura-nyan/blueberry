# blueberry-os OS 仕様

- Status: Draft 0.1
- Date: 2026-11-27
- 対象: XIAO ESP32-S3（8 MiB flash / 8 MiB PSRAM）+ Seeed Round Display
- 関連: [`script.md`](script.md), [`ui.md`](ui.md), [`usb.md`](usb.md)

## 1. 目的と非目的

### 1.1 目的

blueberry-os は、丸型タッチ画面を持つ電池駆動の小型デバイスで、**小さなアプリを安全に足し引き
できること**を目的とする。

- 起動して 2.5 秒以内にランチャーが出る。
- タッチだけで基本操作が完結する。
- アプリは Berry-Sub スクリプトで書き、LittleFS に置き、再ビルドなしで追加・削除できる。
- スクリプトの暴走（無限ループ、メモリ食い、ファイル破壊）が OS 全体を巻き込まない。
- USB 1 本で給電・シェル・SD カードの読み書きができる。
- 電池残量、RTC、SD、画面、タッチを一貫した API で扱う。
- A/B 更新で、失敗したファームウェアから自動で戻れる。

### 1.2 非目的（v0.1）

- 汎用 OS、POSIX、プロセス分離、仮想記憶。
- マルチユーザー、ログイン、リモートシェル。
- GUI のマルチウィンドウ、ウィンドウマネージャ、アプリ間の画面合成。
- スクリプトによる生 GPIO / I2C / SPI の直接操作。
- スクリプトのバックグラウンド常駐（v0.1 はフォアグラウンド 1 アプリのみ）。
- Berry の全機能（クラス、例外、import、無名関数、bytecode ファイル）。
- LVGL、Python、JavaScript、MicroPython。
- WiFi/BLE の Rust 実装。無線は ESP-IDF の C 実装をそのまま使う。
- セキュアブート、署名付き OTA、暗号化ストレージ（v0.1 では未実装。P6 以降の課題）。

## 2. 用語

| 用語 | 意味 |
|---|---|
| kernel | 起動、サービス登録、監視、イベント、設定、ログ、シェル、権限をまとめた土台。FreeRTOS タスクの集合であり、特権リングではない。 |
| service | 起動順と依存関係を持つ常駐コンポーネント。`display`, `input`, `storage` など。 |
| app | LittleFS 上の `manifest.json` + `main.be`。UI とスクリプト実行を持つ。 |
| script instance | 1 つの app の VM とヒープ。v0.1 では同時に 1 つだけ。 |
| launcher | ネイティブ UI のホーム画面。スクリプトではない。 |
| safe mode | 自動起動・無線・MSC を止めた復旧モード。 |
| maintenance mode | OTA 中だけ入る画面。スクリプトと無線を止める。 |

## 3. ハードウェア前提とピン

### 3.1 ピン表

| 機能 | XIAO ピン | GPIO | 備考 |
|---|---|---|---|
| LCD CS | D1 | GPIO2 | SPI |
| LCD DC | D3 | GPIO4 | |
| LCD SCK | D8 | GPIO7 | SD と共有 |
| LCD MOSI | D10 | GPIO9 | SD と共有 |
| LCD BL | D6 | GPIO43 | PWM 調光 |
| LCD RST | — | — | 基板リセット共有（未検証） |
| Touch SDA | D4 | GPIO5 | I2C、RTC と共有 |
| Touch SCL | D5 | GPIO6 | I2C、RTC と共有 |
| Touch INT | D7 | GPIO44 | active low、プルアップ |
| SD CS | D2 | GPIO3 | |
| SD SCK | D8 | GPIO7 | LCD と共有 |
| SD MOSI | D10 | GPIO9 | LCD と共有 |
| SD MISO | D9 | GPIO8 | LCD は使わない |
| Battery | A0/D0 | GPIO1 | 分圧 1/2 仮定 |
| BOOT button | BOOT | GPIO0 | safe mode 起動に使う |
| USB D- | — | GPIO19 | OTG |
| USB D+ | — | GPIO20 | OTG |

> **注意**: XIAO の D5 = GPIO6、D6 = GPIO43。Seeed Wiki の「D5 (SCL)」を
> 優先し、実装時に `i2c-scan` で `0x2E` と `0x51` が見えることを P1 の
> 受入条件にする。D6 はバックライトなので、SCL に D6 を割り当てない。

### 3.2 バス構成

```
                 +-----------------------------+
                 |        ESP32-S3             |
                 |                             |
  GC9A01 <--SPI--| D8 SCK / D10 MOSI / D1 CS   |
  (240x240)      | D3 DC / D6 BL               |
                 |                             |
  microSD <--SPI-| D8 SCK / D10 MOSI / D9 MISO |
                 | D2 CS                       |
                 |                             |
  CHSC6X <--I2C--| D4 SDA / D5 SCL / D7 INT    |
  PCF8563 <--I2C-| D4 SDA / D5 SCL             |
                 |                             |
  Battery --ADC--| A0/D0 (GPIO1)               |
                 +-----------------------------+
```

- SPI は LCD と SD で **SCK/MOSI を共有**する。CS は別。同時トランザクションは
  バスロックで直列化する。
- LCD の SPI は 80 MHz、mode 0、DMA を目標とする。SD は 20 MHz から開始し、
  安定すれば 40 MHz まで上げる。LCD と SD でクロックを切り替えるときは、
  CS をすべて解除してから `spi_bus_reconfigure()` 相当を行う。
- I2C は 400 kHz。タッチと RTC を同じバスに置く。タッチの INT は
  UI タスクが GPIO 割り込み + 100 Hz ポーリングの併用で読む。
- バックライトは LEDC PWM。0 = 消灯、100 = 最大。起動直後は 0 にして、
  画面初期化後にフェードインする（起動時の白画面を避ける）。

## 4. 全体アーキテクチャ

```
+--------------------------------------------------------------+
| applications                                                  |
|   launcher (native)   app A (Berry-Sub)   app B (not running) |
+--------------------------------------------------------------+
| ui            | script host      | shell        | usb          |
| widget tree   | lexer/parser/VM  | line editor  | CDC + MSC    |
| display list  | native modules   | commands     | SD exclusion |
+---------------+------------------+--------------+--------------+
| event bus | service registry | supervisor | config | log        |
+--------------------------------------------------------------+
| board: display | touch | rtc | sd | battery | power             |
+--------------------------------------------------------------+
| ESP-IDF: FreeRTOS, NVS, LittleFS, FAT, WiFi/BLE (C), OTA       |
+--------------------------------------------------------------+
| ESP32-S3 hardware                                             |
+--------------------------------------------------------------+
```

### 4.1 実行モデル

- カーネルは FreeRTOS タスク群で、ユーザーモード分離はない。Rust の型と
  サービス境界で責務を分ける。
- パニックは `panic = "abort"`。パニック時は ESP-IDF の coredump を書き、
  再起動する。プロセスを隔離する仕組みは v0.1 では持たない。
- スクリプトの失敗は Rust のパニックにしない。VM のエラーとして捕捉し、
  app を停止してランチャーへ戻す。

### 4.2 タスクと優先度

| タスク | コア | 優先度 | スタック | 役割 |
|---|---:|---:|---:|---|
| `ui` | 1 | 5 | 12 KiB | 入力の確定、レイアウト、描画、SPI DMA |
| `input` | 1 | 7 | 4 KiB | CHSC6X の読み取り、ジェスチャ判定 |
| `supervisor` | 0 | 4 | 6 KiB | ハートビート、再起動、メモリ監視 |
| `script` | 0 | 4 | 16 KiB | Berry-Sub の実行、タイマー、コールバック |
| `shell` | 0 | 3 | 8 KiB | UART/USB CDC の行編集とコマンド |
| `usb` | 0 | 6 | 12 KiB | OTG、CDC、MSC、SD 排他 |
| `storage` | 0 | 3 | 6 KiB | LittleFS / FAT のマウントと排他 |
| `power` | 0 | 4 | 4 KiB | ADC、 idle/sleep 遷移 |
| WiFi/BLE | IDF | IDF | IDF | ESP-IDF のタスク。blueberry-os からは C API 経由 |

優先度は FreeRTOS の値（大きいほど高い）。`ui` を core 1 に固定し、
スクリプトと USB を core 0 に寄せて、描画のジッタを減らす。WiFi 有効時は
core 0 の負荷が上がるため、UI の frame budget を再評価する。

## 5. ブートシーケンス

### 5.1 段階

1. **ROM bootloader** → 2 次ブートローダ（ESP32-S3 では flash offset `0x0`）。
2. 2 次ブートローダが `0x8000` のパーティションテーブルを読み、`otadata` から
   `ota_0` / `ota_1` を選ぶ。`PENDING_VERIFY` のイメージで起動に失敗した場合は
   自動で前のスロットへ戻る（ESP-IDF の rollback 設定が前提）。
3. `app_main()`:
   1. `early_init`: UART0 を 115200 で開く。P0 の骨格は USB Serial/JTAG
      コンソールも使う。P5 で OTG を有効にするときは USB Serial/JTAG
      コンソールを無効化し、UART0 に一本化する。
      NVS 初期化、`esp_timer` 初期化、reset reason の取得、boot counter の加算。
   2. `safe_mode_check`: boot counter ≥ 3、BOOT 長押し、`boot.safe` フラグの
      いずれかなら safe mode に入る。
   3. `board_init`: GPIO、I2C、バックライト 0、LCD の電源/リセット、タッチ、
      RTC、バッテリー ADC、SD CS high。
   4. `core_init`: event bus、config、log sinks、service registry、supervisor。
   5. `services_init`: display、input、storage（LittleFS をマウント）、time、
      power、shell、script host、UI。
   6. `ui_splash`: バックライトをフェードインし、ロゴとバージョンを 300 ms 表示。
   7. `launcher_start`: ネイティブのランチャーを表示。
   8. `app_autostart`: safe mode でなければ、最後に使った app または
      `autostart` 指定の app を起動。
   9. `net_start`: WiFi/BLE は必要になったときだけ初期化（起動はブロックしない）。
   10. `health_timer`: 30 秒後に boot counter をクリアし、OTA の
       `esp_ota_mark_app_valid_cancel_rollback()` を呼ぶ。
4. 以降はイベント駆動。UI は 30 fps のフレームループ、スクリプトは
   コールバックとタイマーで動く。

### 5.2 目標時間

| マイルストーン | 目標 | 備考 |
|---|---:|---|
| 2 次ブートローダ開始 | < 100 ms | ROM から |
| 画面に最初の絵 | < 300 ms | バックライト点灯含む |
| ランチャー表示 | < 2.5 s | LittleFS マウント、フォント初期化含む |
| app 自動起動完了 | < 3.5 s | スクリプトのロード含む |

### 5.3 起動失敗の扱い

- `early_init` より前の失敗は、ESP-IDF の bootloader がリセットを繰り返す。
  これは blueberry-os では制御できない。
- `board_init` で必須デバイス（LCD、I2C）が初期化できない場合:
  - 3 回リトライ（各 100 ms）。
  - それでも失敗なら safe mode。UART に理由を出す。画面は出せない可能性がある。
- `storage` の LittleFS マウント失敗:
  - 1 回目はフォーマットせずに再試行。2 回目も失敗なら `littlefs` を
    フォーマットするかユーザーに確認する。自動フォーマットは**禁止**。
  - safe mode ではフォーマットを許可するが、シェルで明示操作を要求する。
- app の自動起動失敗:
  - ランチャーに戻す。app の crash counter を加算。3 回/60 秒で自動起動を止める。
- boot counter が 3 に達したら safe mode。ユーザーが `safe off` するまで
  通常起動しない。

## 6. カーネルモジュール

| モジュール | 責務 | 主な API |
|---|---|---|
| `boot` | 起動段階、reset reason、boot counter、rollback | `early_init`, `mark_healthy` |
| `board` | ピン、バス、バスロック、バックライト | `Board::take`, `spi_lock`, `i2c_lock` |
| `event` | topic ベースの pub/sub | `publish`, `subscribe` |
| `service` | 登録、依存解決、ライフサイクル | `Registry::register`, `start_all` |
| `supervisor` | ハートビート、再起動、メモリ監視 | `heartbeat`, `tick` |
| `config` | NVS と JSON の型付き設定 | `get`, `set`, `save` |
| `log` | レベル、sink、リングバッファ、ファイル | `log!`, `set_level` |
| `shell` | 行編集、コマンド、履歴 | `Shell::run` |
| `storage` | LittleFS、FAT、排他、クォータ | `mount`, `open`, `unmount_sd` |
| `display` | GC9A01、SPI DMA、バックライト | `init`, `draw_stripe` |
| `input` | CHSC6X、ジェスチャ | `poll`, `next_event` |
| `time` | PCF8563、単調時計、タイマー | `now`, `set`, `after` |
| `power` | ADC、電池残量、sleep | `battery`, `sleep` |
| `script` | Berry-Sub のロード、実行、権限 | `run_app`, `stop`, `call` |
| `ui` | ウィジェット、レイアウト、表示リスト | `WidgetTree`, `render` |
| `usb` | CDC + MSC、SD 排他 | `start`, `msc_enable` |
| `ota` | A/B 更新、検証、rollback | `apply`, `rollback` |
| `net` | WiFi/BLE の C ブリッジ（P6） | `wifi_connect`, `ble_start` |

モジュール間の依存は一方向にする。`ui` は `display` と `input` に依存してよいが、
`display` は `ui` を知らない。`script` は `ui` の公開 API と `storage` の
サンドボックス API だけを見る。

## 7. サービスレジストリ

### 7.1 契約

```rust
// P0 implementation in `host/crates/blueberry-os-core/src/service.rs`.
// `ServiceContext`, dependency declarations and `Send + Sync` are P1 work.
pub trait Service {
    fn name(&self) -> &str;
    fn start(&mut self) -> Result<(), ServiceError>;
    fn stop(&mut self) -> Result<(), ServiceError>;
    fn health(&self) -> Health;
}
```

> **P0 status:** `blueberry-os-core` implements this simplified trait. The
> `ServiceContext` (event bus/config/log/heartbeat injection), dependency graph
> ordering and `Send + Sync` bound are P1 work. The supervisor already starts
> in registration order and stops in reverse order.

以下は P1 の目標契約。P0 の実装は上の簡易版で、依存グラフはまだ無い。

```rust
// P1 target. Not implemented in P0.
pub trait Service: Send + Sync {
    fn name(&self) -> &'static str;
    fn dependencies(&self) -> &'static [&'static str] { &[] }
    fn start(&mut self, ctx: &ServiceContext) -> Result<(), ServiceError>;
    fn stop(&mut self) -> Result<(), ServiceError> { Ok(()) }
    fn health(&self) -> Health { Health::Healthy }
}
```

- サービスは起動時に静的に登録する。動的ロードはしない。
- 最大 32 サービス。名前は `[a-z][a-z0-9_]{0,15}`、重複禁止。
- P1 の `start_all` は依存グラフをトポロジカルソートする。P0 は登録順。
  循環は P1 で起動失敗。
- 依存先が `Unhealthy` の場合:
  - `Required` 依存なら、そのサービスは起動せず `Blocked`（P1）。
  - `Optional` 依存なら、依存なしで起動し、`Degraded` を記録。
- `stop_all` は起動の逆順。UI → script → storage → input → display の順で止める。
- サービスは `ServiceContext` 経由で event bus、config、log、heartbeat を受け取る。
  グローバルなサービスロケータは持たない。

### 7.2 状態

```
Registered -> Starting -> Running -> Stopping -> Stopped
                  |          |
                  v          v
               Failed     Degraded
```

- `Failed` からの自動再起動は supervisor の policy に従う。
- `Degraded` は「動いているが一部機能が欠ける」。例: SD 未挿入、RTC 電池切れ。
- `health()` は `Healthy`, `Degraded(reason)`, `Unhealthy(reason)` を返す。

### 7.3 起動順（標準）

1. `log`
2. `config`
3. `event`
4. `board`
5. `display`
6. `input`
7. `storage`
8. `time`
9. `power`
10. `usb`
11. `shell`
12. `script`
13. `ui`
14. `ota`
15. `net`（任意）

`ui` が `script` より後なのは、スクリプトの `ui` モジュールがウィジェット API を
必要とするため。ただしランチャー自体はネイティブで、`script` が起動していなくても
表示できる。

## 8. スーパーバイザ

### 8.1 ハートビート

> **P0 status:** `blueberry-os-core::Supervisor` has no heartbeat thread. It starts,
> stops, snapshots and counts manual `restart()` calls. Heartbeats, deadlines
> and the watchdog integration below are P1.

- 各サービスは `ctx.heartbeat()` を 1 秒以内に呼ぶ。UI はフレーム完了時、
  script はコールバック完了時、usb は 100 ms ごとに呼ぶ。
- supervisor は 1 秒ごとに期限を確認する。3 秒無応答で `Failed`。
- ハートビートはサービスごとの `AtomicU32` カウンタ。ログは状態遷移時だけ。

### 8.2 再起動ポリシー

> **P0 status:** only `Supervisor::with_max_restarts(n)` and manual
> `restart(name)` exist. There is no automatic time-based backoff. The policy
> table below is the P1 target.

| ポリシー | 動作 |
|---|---|
| `Never` | 再起動しない。`Failed` のまま。 |
| `OnFailure(max)` | 失敗回数が max 以下なら再起動。間隔は 1s, 2s, 4s。 |
| `Always(backoff)` | 常に再起動。ただし 10 分で 5 回を超えたら safe mode。 |

- 再起動回数は NVS の `svc.<name>.fail` に保存する（キー長 15 文字の制約に注意。
  長い名前はハッシュ 8 桁に短縮する）。
- 成功起動から 60 秒経過で失敗カウンタを 0 に戻す。
- supervisor 自身は再起動対象外。supervisor の異常はパニック → 再起動。

### 8.3 監視項目

- **Task watchdog**: ESP-IDF TWDT 10 秒。UI と script は 5 秒以内に
  `esp_task_wdt_reset()` 相当を呼ぶ。シェルやストレージの長い処理は
  watch dog を一時解除するのではなく、チャンク分割する。
- **内部 SRAM 空き**: 32 KiB を下回ったら警告、16 KiB を下回ったら
  UI のキャッシュを落とし、それでも回復しなければ app を停止。
- **PSRAM 空き**: script heap の上限で管理。空きが 64 KiB を下回ったら
  新規スクリプト起動を拒否。
- **スタック**: FreeRTOS の high water mark を 10 秒ごとに記録。
  20% を下回ったら警告。
- **リセット理由**: 起動時に `esp_reset_reason()` をログ。パニックが
  5 分以内に 2 回なら safe mode。

## 9. イベントバス

### 9.1 モデル

> **P0 status:** `blueberry-os-core::event::EventBus` is a `topic -> mpsc::Sender<String>`
> map with unbounded queues. Payloads are `String`, there is no coalescing, and
> `publish` never blocks. The bounded/typed model below is the P1 target.

- topic は静的文字列 `domain.action`。例: `input.touch`, `ui.frame`,
  `power.battery`, `storage.sd`, `script.error`, `usb.state`, `system.boot`。
- 1 イベントの payload は 64 bytes までを inline でコピーする。それを超える
  場合は `Arc<[u8]>` で共有する。イベントバス自体はシリアライズしない。
- `publish(topic, payload)` は同期呼び出し。購読者のコールバックは
  1 ms 以内に戻ることを必須とする。重い処理はキューに積んで自タスクで行う。
- 非同期購読は bounded queue（深さ 16）。あふれた場合:
  - `ui.*` は古いものを捨てて新しいものを残す（coalesce）。
  - `system.*`, `power.critical`, `storage.*` は捨てない。publish 側が
    最大 5 ms ブロックし、それでも入らなければログして継続する。
- 購読は最大 64、1 購読あたり最大 8 topic。ワイルドカードは v0.1 では無い。
- 配信順序は publisher 内で FIFO。publisher 間の順序は保証しない。
- 購読者コールバックのパニックは捕捉しない（`panic = abort`）。イベント
  ハンドラは短く、失敗しないように書く。スクリプトのエラーは VM が捕捉する。

### 9.2 主要イベント

| topic | payload | 発行元 | 主な購読者 |
|---|---|---|---|
| `system.boot` | stage: u8, reason: u8 | boot | log, ui, script |
| `input.touch` | x: u16, y: u16, kind: u8 | input | ui |
| `ui.frame` | frame_no: u32, render_us: u32 | ui | supervisor, shell |
| `power.battery` | mv: u16, pct: u8 | power | ui, script, log |
| `power.low` | mv: u16 | power | ui, script, ota |
| `storage.mounted` | kind: u8, ok: bool | storage | ui, script, shell |
| `storage.sd` | state: u8 | storage | ui, usb |
| `script.error` | app_id hash: u32, code: u16 | script | log, ui |
| `usb.state` | configured: bool, msc: bool | usb | ui, shell, storage |
| `time.tick` | epoch: u32 | time | ui, script |

### 9.3 API

```rust
pub struct Event { pub topic: &'static str, pub payload: Payload, pub ts_ms: u32 }

pub fn publish(ev: Event);
pub fn subscribe(topic: &'static str, mode: Mode, cb: Subscriber) -> SubscriptionId;
pub fn unsubscribe(id: SubscriptionId);
```

`Subscriber` は `Fn(&Event) + Send + Sync`。登録時に `Arc` で保持する。
unsubscribe 後は、そのイベントの配信が完了してから解放する。

## 10. 設定と NVS

### 10.1 層

1. **コンパイル時デフォルト**（Rust の `const` / `Default`）
2. **`/lfs/config/system.json`**（構造化設定、スキーマバージョン付き）
3. **NVS オーバーライド**（小さな値、起動早期に必要、書き換え頻度が低い）

優先順位は 1 < 2 < 3。NVS は起動直後（LittleFS マウント前）に読める必要が
ある値だけに使う。JSON は LittleFS マウント後に読む。

### 10.2 NVS キー

NVS の namespace は `lueberry`。キーは 15 文字以内。

| キー | 型 | 既定 | 意味 |
|---|---|---|---|
| `boot.safe` | u8 | 0 | safe mode フラグ |
| `boot.fail` | u8 | 0 | 連続起動失敗回数 |
| `boot.reason` | u8 | 0 | 直前の reset reason |
| `cfg.schema` | u16 | 1 | 設定スキーマ |
| `ui.theme` | str | `"dark"` | `dark` / `light` |
| `ui.bright` | u8 | 80 | バックライト 0-100 |
| `power.idle_ms` | u32 | 30000 | 暗転まで |
| `power.sleep_ms` | u32 | 120000 | 画面 OFF まで |
| `power.deep_ms` | u32 | 600000 | deep sleep まで、0 で無効 |
| `usb.msc` | u8 | 1 | MSC を有効にする |
| `usb.msc_rw` | u8 | 0 | MSC の書き込み許可 |
| `time.tz_min` | i16 | 540 | 表示用 UTC オフセット（分） |
| `app.last` | str | `""` | 最後に起動した app id |
| `app.auto` | str | `""` | 自動起動する app id |
| `log.level` | u8 | 3 | 0=off .. 5=trace |

`boot.fail` は起動のたびに加算し、30 秒の健全性確認後に 0 にする。NVS の
書き込み回数を減らすため、加算は「起動ごとに 1 回」だけ行い、ログ出力のたびには
書かない。

### 10.3 system.json

```json
{
  "schema": 1,
  "ui": { "theme": "dark", "brightness": 80, "fps": 30 },
  "power": { "idle_ms": 30000, "sleep_ms": 120000, "deep_ms": 600000 },
  "usb": { "cdc": true, "msc": true, "msc_read_only": true },
  "log": { "level": "info", "file": true },
  "time": { "tz_offset_min": 540 },
  "script": { "max_ops": 100000, "max_heap_kib": 128 }
}
```

- 最大 4 KiB。未知キーは**保持**する（将来のバージョンで書かれた設定を壊さない）。
- 読み込み失敗時はデフォルトを使い、`config.load_failed` をログ。壊れた
  JSON を自動削除しない。`config reset` で退避してから作り直す。
- 書き込みは `system.json.tmp` → flush → rename。LittleFS の rename は
  同一ディレクトリ内で行う。
- 変更は 5 秒デバウンス。電源断で失う可能性がある設定は、変更直後に
  `config.save()` を明示的に呼ぶ。

### 10.4 API

```rust
pub trait Config {
    fn get_u32(&self, key: &str) -> Option<u32>;
    fn get_str(&self, key: &str) -> Option<String>;
    fn set_u32(&self, key: &str, v: u32) -> Result<()>;
    fn set_str(&self, key: &str, v: &str) -> Result<()>;
    fn save(&self) -> Result<()>;
    fn reset(&self, scope: ResetScope) -> Result<()>;
}
```

`ResetScope::Config` は NVS の `lueberry` namespace と `system.json` を消す。
`ResetScope::Factory` はさらに `/lfs/apps` と `/lfs/data` を消す。
どちらもシェルで確認プロンプトを出す。

## 11. ログ

### 11.1 形式

```
2026-11-27T12:34:56.789Z [I] [storage] mounted littlefs at /lfs (1832 KiB free)
```

- RTC が未設定なら `+12345ms` の単調時刻を使う。
- レベル: `E` error, `W` warn, `I` info, `D` debug, `T` trace。
- モジュール名はサービス名。スクリプト由来は `[app:<id>]`。
- 1 行 512 bytes まで。超える場合は切り詰めて `...` を付ける。
- 秘密情報（`password`, `token`, `key`, `secret` を含むキー）は `***` に置換する。

### 11.2 Sink

| Sink | 条件 | 保持 |
|---|---|---|
| UART0 | 常時 | なし（115200 8N1） |
| USB CDC | 列挙済みのとき | なし。シェルと共有 |
| RAM ring | 常時 | 16 KiB |
| `/lfs/logs/lueberry.log` | `log.file=true` | 64 KiB x 2、ローテーション |

- UART と CDC は同じ行を出す。CDC が詰まった場合は drop し、drop 数を
  次の行に出す。ログで USB をブロックしない。
- ファイル sink は 1 秒ごと、または error 時に flush。電源断で末尾が
  欠けることは許容する。
- リングバッファは `log tail` で読む。クラッシュ時は coredump と別に、
  最後の 4 KiB を RTC slow memory に退避する（可能なら）。

### 11.3 レート制限

- モジュールごとに token bucket 100 行/秒、burst 20。
- 超過分は捨て、10 秒ごとに「N lines dropped」を 1 行だけ出す。
- スクリプトの `sys.print` は 1 コール 256 bytes、1 コールバック 4 KiB まで。

## 12. シェル

### 12.1 インタフェース

- UART0 と USB CDC の両方で受ける。同時接続時は最後に改行した方を
  アクティブにする。
- 行編集: Backspace、Ctrl-C（行破棄）、Ctrl-D（EOF/ログアウトしない）、
  Ctrl-L（画面クリア）、上下キー（履歴 16 件）。
- 最大行長 256 bytes。超過はベルを鳴らして破棄。
- 引用: `"..."` と `'...'`。`\"` `\\` `\n` `\t` を解釈する。パイプ、リダイレクト、
  変数展開は**無い**。
- コマンドは空白区切り。最初のトークンがコマンド名。大文字小文字は区別する。
- 終了コード: 0 成功、1 実行エラー、2  Usage エラー、3 権限エラー。

### 12.2 コマンド

| コマンド | 説明 |
|---|---|
| `help [cmd]` | 一覧または個別ヘルプ |
| `version` | OS、VM、ESP-IDF、ビルド日時 |
| `uptime` | 起動からの時間、reset reason |
| `free` | 内部 SRAM / PSRAM / 各ヒープ |
| `ps` | タスク、優先度、スタック残、CPU |
| `svc list` | サービス状態 |
| `svc start|stop|restart <name>` | ライフサイクル操作（危険） |
| `svc health` | ヘルスとハートビート |
| `log level <off|error|warn|info|debug|trace>` | レベル変更 |
| `log tail [n]` | リングバッファの末尾 |
| `log clear` | リングを消す |
| `cfg list` | 設定一覧 |
| `cfg get <key>` | 値 |
| `cfg set <key> <value>` | 型は既存値に合わせる |
| `cfg unset <key>` | オーバーライド削除 |
| `cfg save` | 即時保存 |
| `cfg reset [config|factory]` | 確認付き |
| `fs ls <path>` | 一覧 |
| `fs cat <path>` | 最大 4 KiB 表示 |
| `fs rm <path>` | 確認付き |
| `fs df` | LittleFS / SD の使用量 |
| `fs mount sd` / `fs umount sd` | SD の手動マウント |
| `script list` | app 一覧、crash 回数 |
| `script run <app>` | 起動 |
| `script stop` | 停止 |
| `script reload` | 再ロード |
| `script status` | VM の ops、heap、タイマー |
| `ui status` | 画面、fps、frame time |
| `ui theme <dark|light>` | テーマ |
| `ui brightness <0-100>` | バックライト |
| `ui stats` | frame time のヒストグラム |
| `usb status` | 列挙、CDC、MSC、SD 排他 |
| `usb msc on|off` | MSC の有効化（再列挙） |
| `usb rw on|off` | MSC 書き込み許可（危険） |
| `power status` | 電池 mV / %、状態 |
| `power sleep` / `power deep` | 手動遷移 |
| `power off` | deep sleep（電源断ではない） |
| `rtc get` | UTC epoch とローカル表示 |
| `rtc set <epoch>` | RTC 設定（権限） |
| `ota status` | スロット、状態 |
| `ota apply <path>` | SD 上のイメージを適用 |
| `ota rollback` | 前スロットへ |
| `reboot [normal|safe]` | 再起動 |
| `safe on|off` | フラグ設定（次回起動） |

- `svc stop display` のような操作は shell から可能だが、確認プロンプトを出す。
- `cfg reset factory` は 2 段階確認（`yes` を要求）。
- `ota apply` は maintenance mode に入り、進捗を表示する。

## 13. パーミッション

### 13.1 能力

P0 の `blueberry-manifest` と `blueberry-runtime` が解釈する能力は以下。UI は
フォアグラウンド app に暗黙で許可され、個別の能力にはしない。

| 能力 | 許可する操作 |
|---|---|
| `time` | `time.now()` など時計の読み取り |
| `fs:app` | `/apps/<app>/` の読み書き |
| `fs:shared` | `/data/shared/` の読み書き（P1） |
| `net` | WiFi / HTTP（P6。v0.1 では未使用） |
| `ble` | BLE（P6。v0.1 では未使用） |
| `gpio` | 生 GPIO。マニフェストには書けるが、v0.1 に native module は無い |
| `power` | 電池、バックライト、sleep（P1） |

- P0 の `blueberry-runtime` が実際に強制するのは `fs:app` / `fs:shared` だけ。
  `time` はフラグだけがあり、`time.now` はまだ権限チェックしない。
  他は P1 以降でブリッジ境界に実装する。
- `sys.control`、`usb.msc`、`ui.render` という名前は**使わない**。
  シェルとシステムサービスは能力チェックの外にある。
- GPIO / I2C / SPI の生操作は v0.1 では公開しない。`gpio` は予約であり、
  native module を追加するときに有効化する。

### 13.2 マニフェスト

`/lfs/apps/<id>/manifest.json`:

```json
{
  "id": "clock",
  "name": "Clock",
  "version": "1.0.0",
  "entry": "main.be",
  "icon": "icon.bmp",
  "permissions": ["time", "fs:app"],
  "min_os": "0.1.0"
}
```

- `id` は最大 64 bytes、`[a-z0-9._-]`、`.` / `..` で始まらない、
  `..` を含まない。ディレクトリ名と一致必須。
- `entry` は app ディレクトリ内の相対パス。`..`、先頭 `/`、`\` は禁止。
- `permissions` は上の表の値のみ。未知の能力は**エラー**（無視しない）。
- `min_os` が現在より新しければ起動しない。既定は `0.1.0`。
- マニフェストの SHA-256 を `/lfs/config/grants.json` に保存し、変更されたら
  再確認する（P1。P0 は毎回そのまま読む）。

### 13.3 付与

- 初回起動時に UI で「Allow / Deny」を出す。既定は Deny（P1）。
- システム app（`launcher`, `settings`, `files`）はビルド時に全能力を付与。
- 付与結果は `/lfs/config/grants.json`:
  ```json
  { "clock": { "perms": ["time", "fs:app"], "hash": "..." } }
  ```
- 拒否された能力を使う呼び出しは `E008 permission denied`。app は停止しない。
- 権限の変更は app の再起動後に反映。実行中の能力追加はしない。
- safe mode では新規付与をしない。既存の付与だけを使う。

### 13.4 パスのサンドボックス

- パッケージの論理ルートは `/apps/<id>`。LittleFS 上は
  `/lfs/apps/<id>` に対応する。
- P0 の `fs` は `/apps/<id>/...` の絶対パスのみ受け付ける。runtime は
  `..`、`\`、NUL を拒否し、先頭 `/` を必須とする。app ルートの強制は
  実ストレージの `FsBridge` が行う。
- P1 で `/data/<id>/` を app のデータルートにし、`fs` のパスを相対化する。
  その移行までは `/apps/<id>/` への書き込みを許可する（P0 の制約）。
- LittleFS に symlink は無いが、将来のために `realpath` 相当で正規化する。
- 書き込みクォータ: app あたり 256 KiB 既定、最大 1 MiB。合計 1.5 MiB で
  LittleFS の空きを 300 KiB 以上残す（P1）。
- 1 回の書き込みは 64 KiB まで。`fs.write` は tmp + rename、`fs.append` は
  直接追記（電源断で末尾が欠ける可能性を仕様として許容）。P0 は
  上書きのみで、tmp + rename は未実装。

## 14. セーフモード

### 14.1 入る条件

- `boot.fail` ≥ 3（30 秒の健全性確認前にリセットされた回数）。
- 起動時に BOOT (GPIO0) を 3 秒以上押している。
- NVS の `boot.safe` が 1。
- シェルの `safe on` の後の再起動。
- パニックが 5 分以内に 2 回。

### 14.2 動作

- スクリプトの自動起動をしない。ランチャーは出さず、復旧画面を出す。
- WiFi/BLE を初期化しない。USB MSC を無効にする（CDC は可）。
- 画面: 「Safe mode」、理由、`Reboot` / `Rollback` / `Logs` / `Factory reset`。
  タッチが壊れている場合に備え、UART シェルを常に出す。
- シェルは全コマンド利用可。`fs mount` は手動のみ。
- OTA の rollback は許可。新規 OTA は許可しない（まず復旧）。
- `safe off` でフラグを消し、再起動すると通常モード。

### 14.3 復旧画面の操作

- `Reboot`: 通常再起動（フラグは消さない）。
- `Rollback`: 前の OTA スロットへ切り替えて再起動。
- `Logs`: リングバッファと最後のクラッシュ要約を表示。
- `Factory reset`: 2 段階確認。設定と app データを消す。LittleFS 全体は
  消さない（アプリ本体は残す）。

## 15. OTA と A/B パーティション

### 15.1 構成

- `ota_0` と `ota_1` の 3 MiB x 2。`otadata` で起動スロットを選ぶ。
- 更新は**非アクティブスロット**へ書く。実行中のスロットには書かない。
- アプリイメージの最大サイズは 3 MiB 未満。ビルド時にサイズを検査し、
  超えたらビルドを失敗させる。

### 15.2 状態

```
Idle -> Downloading -> Verifying -> Pending -> Testing -> Valid
                          |            |          |
                          v            v          v
                        Failed       Failed    RolledBack
```

- `Downloading`: 4 KiB チャンクで `esp_ota_write`。進捗を `ota.progress`
  イベントと画面に出す。
- `Verifying`: イメージヘッダ（magic `0xE9`、chip ID、segment 数）、
  全長、SHA-256 を確認。ESP-IDF のイメージ末尾の SHA-256 を使う。
- `Pending`: `esp_ota_set_boot_partition()`。再起動。
- `Testing`: 新イメージで起動。30 秒の自己テスト。
- `Valid`: `esp_ota_mark_app_valid_cancel_rollback()`。boot counter をクリア。
- `RolledBack`: bootloader が自動で戻した、または `ota rollback` を実行。

### 15.3 自己テスト（30 秒）

1. 画面に既知のパターンを描き、SPI エラーがない。
2. タッチの I2C 通信が成功する（タッチ入力自体は不要）。
3. LittleFS の `/lfs` を読み、1 KiB の tmp ファイルを書いて消す。
4. Berry-Sub で `var x = 1 + 1` を実行し、結果が 2。
5. 5 秒間、UI が 20 fps 以上で回る。
6. 10 秒間、watchdog リセットとパニックがない。

失敗したら `esp_ota_mark_app_invalid_rollback_and_reboot()` を呼ぶ。

### 15.4 取得元

- v0.1: SD カードの `/sdcard/blueberry-os.bin` のみ。
- 将来: USB CDC の XMODEM、WiFi HTTP。どちらも同じ `ota` サービスに
  ストリームを渡す。
- SD から読む場合、MSC は無効化する（SD の排他）。OTA 中は maintenance mode。

### 15.5 セキュリティ

- v0.1 は**署名検証をしない**。SHA-256 は破損検出であり、改ざん検出ではない。
- 信頼境界は「物理的にアクセスできる人」。SD を差し替えられる状況では
  任意コード実行と同じ。README とリリースノートに明記する。
- P6 以降で secure boot v2 と署名付きイメージを検討する。eFuse を切るのは
  不可逆なので、ユーザー確認なしに行わない。

## 16. 電源管理

### 16.1 状態

| 状態 | 画面 | WiFi/BLE | CPU | 遷移条件 |
|---|---|---|---|---|
| Active | ON | 必要時 | 240 MHz | 既定 |
| Dim | 30% | 維持 | 240 MHz | 無操作 30 s |
| Sleep | OFF | OFF | 80 MHz | 無操作 2 min |
| Deep sleep | OFF | OFF | OFF | 無操作 10 min、または `power deep` |
| Charging | ON | 任意 | 任意 | 充電検出（未対応。v0.1 では状態を持たない） |

- タッチ、BOOT、タイマーで Active に戻る。Dim/Sleep からの復帰は
  画面を再初期化せず、バックライトと描画再開だけで行う。
- Deep sleep は ESP32-S3 の deep sleep。復帰はコールドブートと同じ経路。
  RTC slow memory に「deep sleep から戻った」フラグと画面状態を保存する。
- 充電状態は GPIO で読めないため、v0.1 では `charging` を提供しない。
  電池電圧の上昇傾向で推定するのは P4 の研究項目。

### 16.2 電池

- ADC: 12 bit、ATTEN 11 dB、`adc_oneshot`。8 サンプルの中央値。
- `battery_mv = adc_mv * 2`（分圧 1/2 仮定）。実測で係数を補正する。
- 残量は電圧の区分線形:

| 電圧 (mV) | 残量 (%) |
|---:|---:|
| 4200 | 100 |
| 4100 | 90 |
| 4000 | 80 |
| 3900 | 65 |
| 3800 | 50 |
| 3700 | 35 |
| 3600 | 20 |
| 3500 | 10 |
| 3400 | 3 |
| 3300 | 0 |

- 3.5 V で `power.low`（トースト + ログ）、3.4 V で critical。
  critical では書き込みを止め、画面を消し、deep sleep に入る。
- 放電カーブは電池の個体差・温度で変わる。±10% は許容誤差とする。

### 16.3 電流目標（未検証）

| 状態 | 目標 | 備考 |
|---|---:|---|
| Active（画面 80%、WiFi OFF） | < 90 mA | バックライト含む |
| Active（WiFi 接続） | < 180 mA | ピークは 300 mA |
| Sleep（画面 OFF、WiFi OFF） | < 15 mA | |
| Deep sleep | < 2 mA | 基板のクエセント含む |

実測は P4 の受入。Round Display のLEDバックライトと LDO の損失で
目標を超える可能性がある。超えた場合は目標を再設定し、仕様に追記する。

### 16.4 Wake ソース

| ソース | ピン | 状態 | 備考 |
|---|---|---|---|
| タッチ INT | D7 / GPIO44 | active low | `esp_sleep_enable_ext1_wakeup` |
| BOOT | GPIO0 | active low | 長押しで safe mode |
| タイマー | — | — | `esp_sleep_enable_timer_wakeup` |
| RTC アラーム | PCF8563 INT | **未検証** | 配線されていれば ext1 に追加 |

## 17. ファイルレイアウト

### 17.1 フラッシュ

```
/lfs/                         LittleFS (1.875 MiB)
  config/
    system.json               4 KiB 上限
    grants.json               権限
  apps/
    clock/
      manifest.json
      main.be
      icon.bmp
    notes/
  data/
    clock/                    app ごとのサンドボックス（P1）
    notes/
  shared/                      app 間の読み取り共有（書き込みは権限）
  logs/
    lueberry.log
    lueberry.log.1
  tmp/                        再起動で消してよい
/sdcard/                      FAT (ホストと排他)
  blueberry-os.bin                 OTA イメージ
  apps/                       手動で置く app パッケージ
```

### 17.2 ソースツリー（予定）

```
firmware/blueberry-os/
  Cargo.toml
  partitions.csv
  sdkconfig.defaults
  src/
    main.rs
    kernel/
      mod.rs boot.rs board.rs event.rs service.rs supervisor.rs
      config.rs log.rs shell.rs power.rs storage.rs ota.rs
    drivers/
      display_gc9a01.rs touch_chsc6x.rs rtc_pcf8563.rs
      sd_spi.rs battery_adc.rs
    ui/
      mod.rs widget.rs layout.rs display_list.rs render.rs theme.rs font.rs
    script/
      mod.rs lexer.rs parser.rs value.rs vm.rs native/{ui,sys,fs,time,json}.rs
    usb/
      mod.rs cdc.rs msc.rs otg_fs/        # esp-hal からの移植
    net/
      mod.rs                              # C ブリッジ
  host/                                   # 既存。ホストテスト用
    crates/berry-sub blueberry-os-core blueberry-ui
```

`host/` のクレートは ESP-IDF に依存しない。`firmware/` は `host/` の
クレートを path 依存で使う。ロジック（字句解析、VM、レイアウト、イベント）は
ホストでテストし、ハードウェア依存だけを `firmware/` に残す。

## 18. パーティションテーブル

### 18.1 CSV

```csv
# Name,   Type, SubType,  Offset,    Size,      Flags
nvs,      data, nvs,      0x9000,    0x4000,
otadata,  data, ota,      0xD000,    0x2000,
phy_init, data, phy,      0xF000,    0x1000,
ota_0,    app,  ota_0,    0x10000,   0x300000,
ota_1,    app,  ota_1,    0x310000,  0x300000,
littlefs, data, spiffs,   0x610000,  0x1E0000,
coredump, data, coredump, 0x7F0000,  0x10000,
```

### 18.2 計算

| 領域 | 開始 | サイズ | 終了 |
|---|---:|---:|---:|
| bootloader | 0x0 | 0x8000 | 0x8000 |
| partition table | 0x8000 | 0x1000 | 0x9000 |
| nvs | 0x9000 | 16 KiB | 0xD000 |
| otadata | 0xD000 | 8 KiB | 0xF000 |
| phy_init | 0xF000 | 4 KiB | 0x10000 |
| ota_0 | 0x10000 | 3 MiB | 0x310000 |
| ota_1 | 0x310000 | 3 MiB | 0x610000 |
| littlefs | 0x610000 | 1.875 MiB | 0x7F0000 |
| coredump | 0x7F0000 | 64 KiB | 0x800000 |

- ESP32-S3 の 2 次ブートローダは `0x0`。パーティションテーブルは `0x8000`。
- app パーティションは 64 KiB 境界に置く。`0x10000`, `0x310000` は満たす。
- LittleFS は ESP-IDF の `esp_littlefs` が `spiffs` subtype を要求するため
  `data, spiffs` とする。ツール側の表示は LittleFS でも subtype は `spiffs`。
- NVS は 16 KiB と小さめ。WiFi の calibration data も入るため、枯渇したら
  LittleFS を 64 KiB 削って NVS を 20 KiB に広げる選択肢を残す（その場合は
  LittleFS が 1.8125 MiB になり、この仕様の「1.875 MiB」から変わる。
  変更にはユーザー承認が必要）。
- coredump は 64 KiB。ESP-IDF の coredump 形式。ホストで `esp-coredump` を
  使って読む。P1 で実際にパニックを起こして書き込みを確認する。

## 19. ロードマップ P0〜P6

### P0: 仕様とホスト骨格（現在）

成果物:

- 本仕様書 4 本。
- `host/crates/berry-sub`: lexer/parser/evaluator、スコープ/クロージャ、list/map、資源制限。
- `host/crates/blueberry-os-core`: event/service/shell/supervisor のホスト実装。
- `host/crates/blueberry-ui`: geometry/color/display_list/widget のホスト実装。
- `host/crates/blueberry-drivers`: GC9A01 / CHSC6X / battery / backlight のホスト側ロジック。
- `host/crates/blueberry-runtime`: `ui` / `fs` native module、permissions、path sandbox。
- `host/crates/blueberry-manifest` / `blueberry-pkg`: `manifest.json` 検証と package scan。
- `host/crates/blueberry-render`: RGB565 framebuffer と display list 描画。
- CI（ホスト）: `cargo test`、`cargo fmt --check`、`cargo clippy`。

受入:

- `cargo test` が通る（P0 時点で 133 テスト）。
- Berry-Sub の字句・構文の正例/負例が各 20 件以上。
- UI の display list のゴールデンテストが 5 件以上。
- 仕様の未検証項目が列挙されている。

### P1: 起動・画面・シェル

成果物:

- `esp-idf-svc` のビルド、`cargo-espflash` で書き込み。
- GC9A01 初期化、単色/テストパターン、バックライト PWM。
- UART0 シェル、ログ、reset reason、panic 時の coredump。
- パーティションテーブル、NVS、LittleFS のマウント。

受入:

- 起動から画面表示 < 300 ms、シェル受付 < 1.5 s。
- `help`, `version`, `free`, `log tail` が動く。
- 意図的な panic で coredump が残り、再起動する。
- 24 時間連続でメモリリークがない（`free` の内部 SRAM が ±8 KiB 以内）。
- 画面の 80 MHz SPI が 1 時間エラーなし。失敗時は 40 MHz に落として記録。

### P2: UI ツールキットとランチャー

成果物:

- `embedded-graphics` バックエンド、表示リスト、6 ウィジェット。
- タッチ入力、ジェスチャ、ヒットテスト。
- ランチャー（app 一覧、設定、時計）。
- テーマ dark/light、フォント 3 種。

受入:

- 30 fps（frame time ≤ 28 ms、p95）。
- タップ位置誤差 ≤ 4 px、取りこぼし < 0.5%。
- 6 ウィジェットのゴールデン画像がホストで一致。
- 1 時間の連続タッチでフレームバッファのリークなし。
- 円形セーフエリア外に操作要素を置かないテストがある。

### P3: Berry-Sub v0.1

成果物:

- lexer/parser/compiler or tree-walk VM、値、GC/アリーナ、資源制限。
- native modules `ui`, `sys`, `fs`, `time`, `json`。
- app マニフェスト、権限プロンプト、クラッシュカウンタ。
- サンプル app 5 本（時計、メモ、設定、タイマー、JSON ビューア）。

受入:

- 適合テスト 100 件以上（正例・負例・エラー位置）。
- 無限ループ、深い再帰、巨大文字列、巨大リスト、map 爆発の各テストで
  OS が落ちず、E007 を返す。
- スクリプトの panic 0 件（fuzz 10 万入力）。
- 1 app あたり 128 KiB ヒープで 5 本が同時にロードできる（実行は 1 本）。
- 権限拒否のテストが全 native module にある。

### P4: ストレージ・RTC・電源

成果物:

- LittleFS の power-loss テスト、SD の hot-plug、FAT マウント。
- PCF8563 の読み書き、アラーム（配線されていれば）。
- 電池 ADC、残量、低電圧警告、Dim/Sleep/Deep sleep。
- `fs`, `power`, `rtc` シェルコマンド。

受入:

- 電源断 100 回で LittleFS が壊れない（fsck 相当のマウント成功）。
- SD の抜き差し 100 回で panic しない。
- RTC の日送り誤差 < 2 秒/日（室温、校正後）。
- 電池残量の誤差 ±10%（3.5〜4.2 V）。
- Sleep < 15 mA、Deep sleep < 2 mA（実測。未達なら目標を再設定）。

### P5: USB 複合（2 ターンゲート）

成果物:

- `esp-hal` OTG ドライバの移植、`embassy-usb` の CDC + MSC。
- SD 排他、MSC の read-only 既定、CDC シェル。
- 3 OS の列挙テスト。

受入:

- Windows 11 / Ubuntu 24.04 / macOS 15 で CDC + MSC が列挙。
- CDC でシェルが動き、MSC で SD の先頭 16 MiB が読める。
- 同時に CDC と MSC を使って 10 分間安定。
- MSC read ≥ 300 KiB/s、CDC ≥ 300 KiB/s。
- ゲート詳細は [`usb.md`](usb.md)。2 ターンで達しない場合は C TinyUSB、
  それも失敗なら MSC を落とす。

### P6: OTA・セーフモード・無線・硬化

成果物:

- A/B OTA、自己テスト、rollback、maintenance mode。
- safe mode の全経路、復旧画面、`safe` コマンド。
- WiFi/BLE の C ブリッジ（必要最小限。WiFi 設定、NTP、HTTP OTA は任意）。
- セキュリティレビュー（パス沙箱、ログ秘密、権限、fuzz）。

受入:

- OTA 成功 20 回、意図的な失敗 20 回で、すべて前スロットに戻る。
- safe mode の 5 トリガーすべてをテスト。
- 72 時間 soak で panic 0、watchdog 0、メモリリークなし。
- スクリプトから `/lfs/config` と他 app のデータにアクセスできない。
- ログに秘密情報が出ない（テスト用のダミー secret で確認）。

## 20. 受入基準（全体）

| 項目 | 基準 | 検証段階 |
|---|---|---|
| 起動 | ランチャーまで < 2.5 s | P1/P2 |
| 画面 | 30 fps、p95 frame ≤ 28 ms | P2 |
| タッチ | 誤差 ≤ 4 px、取りこぼし < 0.5% | P2 |
| スクリプト | 暴走で OS が落ちない、E007 | P3 |
| ファイル | 電源断 100 回で LittleFS 破損なし | P4 |
| 電池 | 残量 ±10%、低電圧で安全停止 | P4 |
| USB | 3 OS で CDC + MSC、MSC ≥ 300 KiB/s | P5 |
| OTA | 失敗時に自動 rollback | P6 |
| 安定性 | 72 h soak、panic 0、watchdog 0 | P6 |
| メモリ | idle 時 内部 SRAM 空き ≥ 64 KiB | P2 以降 |
| セキュリティ | パス脱出・権限昇格・秘密ログなし | P6 |

「未検証」の項目は、P4/P5 の実測で数値を更新する。目標を下回る場合は、
黙って基準を下げず、理由と代替案をこの文書に追記する。

## 21. リスクと未検証事項

| リスク | 影響 | 対応 |
|---|---|---|
| USB OTG の `esp-hal` 移植が ESP-IDF と共存しない | P5 全体 | 2 ターンゲート。C TinyUSB → MSC 断念 |
| 80 MHz SPI が SD 共有で不安定 | 画面のちらつき、SD エラー | 40 MHz へフォールバック。バスロックを厳格化 |
| CHSC6X のレポート形式が資料と違う | タッチ不能 | P1 で I2C キャプチャ。FT6236 の可能性も |
| PCF8563 の INT が未配線 | RTC アラーム wake 不可 | タイマー wake で代替。仕様から外す |
| 3 MiB app に Rust + WiFi が収まらない | OTA 不可 | 機能を削る、またはパーティション再設計（要承認） |
| NVS 16 KiB が WiFi で枯渇 | 設定不能 | LittleFS を 64 KiB 削って NVS 拡張（要承認） |
| Python 3.14 で ESP-IDF ツールが動かない | ビルド不能 | Python 3.11/3.12 の venv を使う。`espup` の対応を確認 |
| `esp-idf-svc` と ESP-IDF のバージョン不整合 | ビルド不能 | バージョンを `Cargo.toml` と `sdkconfig` に固定 |
| LittleFS の電源断耐性 | 設定・app 消失 | P4 で 100 回テスト。tmp+rename、fsync |
| バッテリー分圧比が 1/2 でない | 残量誤表示 | 実測で係数補正。P4 |
| 丸画面の端でテキストが切れる | UX | 円形セーフエリアのレイアウト制約（[`ui.md`](ui.md)） |

## 22. 将来拡張（v0.2 以降の候補）

- スクリプトのバックグラウンド実行（フォアグラウンド 1 本 + バックグラウンド 1 本）。
- Berry-Sub のクラス/例外/import（互換性テストを増やしてから）。
- 署名付き OTA、secure boot v2。
- WiFi HTTP OTA、NTP、簡易 HTTP API。
- BLE の GATT サービス（設定、通知）。
- 画面の部分更新（dirty rect）と 60 fps。
- 複数 app の同時起動と画面分割（非目標を解除する場合）。
- SD 上の画像/フォントの動的ロード（メモリ予算とセキュリティの再評価が必要）。
