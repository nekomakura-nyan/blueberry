# blueberry-os USB 仕様（CDC + MSC）

- Status: Draft 0.1 / **P5 ゲート未検証**
- Date: 2026-11-27
- 対象: ESP32-S3 内蔵 USB OTG（Full-Speed、D- = GPIO19、D+ = GPIO20）
- 実装: `embassy-usb` の `CdcAcmClass` + `MscClass`
- 関連: [`os.md`](os.md), [`ui.md`](ui.md)

## 1. 目的と非目的

### 1.1 目的

USB 1 本で以下を同時に提供する。

1. **CDC-ACM**: シェル、ログ、簡易データ転送。
2. **MSC**: SD カードのブロックデバイスとしての読み書き（既定は読み取り専用）。
3. 複合デバイスとして 1 回の列挙で両方を見せる。
4. MSC 使用中は OS 側の FAT をアンマウントし、ホストに SD を排他で渡す。
5. ホストが CDC と MSC を同時に使っても安定する。

### 1.2 非目的（v0.1）

- USB Host モード。
- HID、MIDI、Audio、WebUSB、DFU。
- 複数 LUN、CD-ROM エミュレーション、ISO イメージ。
- 内部 LittleFS の露出。
- USB 経由のファームウェア更新（OTA は SD から。CDC XMODEM は将来）。
- 認証、暗号化、アクセス制御。USB は物理アクセスと同じ信頼境界。
- USB 3.x / High-Speed。ESP32-S3 は Full-Speed（12 Mbps）のみ。

## 2. 全体構成

```
+----------------------------- ESP32-S3 -----------------------------+
|                                                                    |
|  shell/log <--- CDC TX/RX ---> +----------------+                  |
|                                | embassy-usb    |                  |
|  storage  <--- MSC req/res --> | Device         | <-- OTG FS --> PC |
|   |                            |  CdcAcmClass   |                  |
|   |                            |  MscClass      |                  |
|   v                            +----------------+                  |
|  SD (SPI, CS=D2) <--- block device ---+                            |
|                                                                    |
|  LCD (SPI, shared SCK/MOSI) <--- bus lock ---> SD                  |
+--------------------------------------------------------------------+
```

- USB タスクが `embassy-usb` の `Device` を回す。
- CDC はシェルとログのバイトストリーム。フレーミングは持たない。
- MSC は SD の 512-byte セクタをそのまま見せる。
- SD は LCD と SPI バスを共有する。MSC と UI はバスロックで直列化する。

## 3. ディスクリプタ

### 3.1 Device descriptor

| フィールド | 値 | 備考 |
|---|---|---|
| `bLength` | 18 | |
| `bDescriptorType` | 0x01 | DEVICE |
| `bcdUSB` | 0x0200 | USB 2.0 |
| `bDeviceClass` | 0xEF | Miscellaneous |
| `bDeviceSubClass` | 0x02 | Common Class |
| `bDeviceProtocol` | 0x01 | Interface Association Descriptor |
| `bMaxPacketSize0` | 64 | EP0 |
| `idVendor` | 0x303A | Espressif。**開発用** |
| `idProduct` | 0x82A0 | **仮**。リリース前に PID を確定する |
| `bcdDevice` | 0x0100 | 1.00 |
| `iManufacturer` | 1 | `"blueberry-os"` |
| `iProduct` | 2 | `"XIAO-OS Composite"` |
| `iSerialNumber` | 3 | MAC から生成した 12 hex |
| `bNumConfigurations` | 1 | |

- `0x303A:0x82A0` は**開発用のプレースホルダ**。Espressif の VID を
  私的プロジェクトで使うことは保証されない。配布前に PID を確定し、
  必要なら pid.codes 等で VID/PID を取得する。v0.1 は自己使用に限る。
- シリアル番号は `esp_read_mac()` の 6 bytes を大文字 hex 12 桁。
  同一ホストに複数台つないでも区別できる。
- USB 認証（USB-IF）は取らない。hobby 用途。

### 3.2 Configuration descriptor

`wTotalLength = 106`（IAD を CDC と MSC の 2 つ持つ場合）。

| # | ディスクリプタ | 長さ | 主な値 |
|---:|---|---:|---|
| 1 | Configuration | 9 | `bNumInterfaces=3`, `bConfigurationValue=1`, `bmAttributes=0x80`, `bMaxPower=250` |
| 2 | IAD (CDC) | 8 | first=0, count=2, class=0x02, sub=0x02, proto=0x01 |
| 3 | Interface 0 (CDC control) | 9 | class=0x02, sub=0x02, proto=0x01, 1 EP |
| 4 | CDC Header Functional | 5 | bcdCDC=0x0110 |
| 5 | CDC Call Management | 5 | caps=0x00, data if=1 |
| 6 | CDC ACM | 4 | caps=0x02 |
| 7 | CDC Union | 5 | master=0, slave=1 |
| 8 | EP1 IN | 7 | `0x81`, interrupt, 8 bytes, interval=16 |
| 9 | Interface 1 (CDC data) | 9 | class=0x0A, 2 EP |
| 10 | EP2 OUT | 7 | `0x02`, bulk, 64 |
| 11 | EP2 IN | 7 | `0x82`, bulk, 64 |
| 12 | IAD (MSC) | 8 | first=2, count=1, class=0x08, sub=0x06, proto=0x50 |
| 13 | Interface 2 (MSC) | 9 | class=0x08, sub=0x06, proto=0x50, 2 EP |
| 14 | EP3 OUT | 7 | `0x03`, bulk, 64 |
| 15 | EP3 IN | 7 | `0x83`, bulk, 64 |

- `bmAttributes=0x80`: bus powered、remote wakeup なし。
- `bMaxPower=250`: 500 mA を要求。実測は 200 mA 未満を目標。
  SD のピークを考慮して余裕を取る。ホストによっては 100 mA しか
  供給しないので、その場合は SD を read-only / 低速に落とす。
- CDC の `bmCapabilities=0x02`: line coding と serial state。
  break 制御は使わない。
- CDC の notification EP は 8 bytes。`SERIAL_STATE` のみ。
- MSC の `bInterfaceProtocol=0x50`: Bulk-Only Transport。
- MSC の `bInterfaceSubClass=0x06`: SCSI transparent command set。
- MSC は LUN 0 のみ。`Get Max LUN` は 0 を返す。

### 3.3 String descriptors

| Index | 文字列 |
|---:|---|
| 1 | `blueberry-os` |
| 2 | `XIAO-OS Composite` |
| 3 | 12 hex（MAC） |
| 4 | `XIAO-OS Config` |

- UTF-16LE。最大 32 文字。
- 言語 ID は `0x0409`（English US）のみ。UI が英語のみなのに合わせる。

## 4. エンドポイント予算

| EP | 方向 | タイプ | MaxPacket | 用途 |
|---|---|---|---|---|
| 0 | IN/OUT | control | 64 | 標準 |
| 1 | IN | interrupt | 8 | CDC notification |
| 2 | OUT | bulk | 64 | CDC data OUT |
| 2 | IN | bulk | 64 | CDC data IN |
| 3 | OUT | bulk | 64 | MSC data OUT |
| 3 | IN | bulk | 64 | MSC data IN |

- ESP32-S3 の USB OTG は EP0 + 6 個の追加 EP（IN/OUT 設定可能）。
  最大 5 IN（EP0 含む）。本構成は **IN 4（EP0,1,2,3） / OUT 2（EP2,3）** で
  上限内。
- IN FIFO: EP0 64 + EP1 8 + EP2 64 + EP3 64 = 200 bytes。
  OUT は共有 RX FIFO。合計 512 bytes 程度を想定。1 KiB の FIFO に収まる
  はずだが、実機の DWC2 FIFO サイズは**未検証**。収まらない場合は
  CDC の notification を 8→16、MSC のバッファを調整する。
- MSC の 1 回の SCSI 転送は最大 128 セクタ（64 KiB）。ソフトウェア
  バッファは 1 セクタ（512 B）+ 転送リング 4 KiB。
- CDC の TX/RX リングは各 1 KiB。シェルとログで共有するが、
  ログは drop 可能、シェル入力は drop しない。

## 5. CDC-ACM の動作

- ホストから見ると 1 つの COM ポート（`/dev/ttyACM0` など）。
- ボーレート等の line coding は受け取るが、実際の速度には影響しない。
  `115200 8N1` を既定として返す。
- 改行は `\n`。ホストが `\r\n` を送っても `\r` は無視する。
- 出力はシェルの応答とログが混ざる。プロンプトは `blueberry> `。
- ログは `[I] ...` 形式。シェル出力と区別できる。
- バイナリ転送は v0.1 ではサポートしない（UTF-8/ASCII のみ）。
  OTA を CDC でやる場合は XMODEM を追加する（P6 以降）。
- フロー制御は無い。ホストが読まない場合、TX リングがあふれたら
  ログを drop し、シェル応答は 100 ms 待ってから drop する。
- DTR の変化は無視する。DTR=0 でもシェルは動く。
- `SERIAL_STATE` の `bOverRun` などは送らない（0 固定）。

### 5.1 同時使用

- CDC と MSC は独立したインタフェース。ホストは同時に開ける。
- CDC のシェルコマンド `usb status` は MSC の状態を出す。
- MSC 有効化中も CDC は使える。ただし `usb msc off` は
  ホストがマウント中なら失敗させる（アンマウントを促す）。

## 6. MSC の動作

### 6.1 ブロックデバイス

- LUN 0 = SD カード全体。パーティションは解析しない。
- ブロックサイズ 512 bytes。容量は SD の CSD から取得。
- 挿入されていない場合:
  - `TEST UNIT READY` は sense `0x02/0x3A`（Medium not present）。
  - `READ CAPACITY(10)` は全 0 を返す。
  - ホストは「メディアなし」と表示する。
- カードを抜いたら、次のコマンドから medium not present。panic しない。
- カードを挿したら、再初期化して容量を更新する。

### 6.2 SCSI コマンド

| コマンド | 対応 | 備考 |
|---|---|---|
| `INQUIRY` (0x12) | 必須 | vendor `"blueberry-os"`, product `"SD Card"`, rev `"0.1"` |
| `TEST UNIT READY` (0x00) | 必須 | メディア有無 |
| `REQUEST SENSE` (0x03) | 必須 | 固定フォーマット |
| `READ CAPACITY(10)` (0x25) | 必須 | 最終 LBA |
| `READ(10)` (0x28) | 必須 | 最大 128 セクタ/コマンド |
| `WRITE(10)` (0x2A) | 任意 | `msc_rw=1` のときだけ。既定は拒否 |
| `MODE SENSE(6)` (0x1A) | 必須 | write protect ビット |
| `START STOP UNIT` (0x1B) | 必須 | eject 検出 |
| `PREVENT ALLOW MEDIUM REMOVAL` (0x1E) | 必須 | ロック状態 |
| `SYNCHRONIZE CACHE(10)` (0x35) | 任意 | RW 時に実装 |
| `VERIFY(10)` (0x2F) | 任意 | 未対応なら ILLEGAL REQUEST |

- 未対応コマンドは sense `0x05/0x20`（Invalid command operation code）。
- 不正な LBA/長さは sense `0x05/0x21`（LBA out of range）。
- 読み取りエラーは sense `0x03/0x11`（Unrecovered read error）。
- 書き込み保護は sense `0x07/0x27`（Write protected）。
- CBW/CSW の整合性を検查し、壊れた CBW は STALL してリセットする。
- `bCBWCBLength` の範囲外は ILLEGAL REQUEST。

### 6.3 読み取り専用が既定

- `usb.msc_rw` の既定は `0`。ホストは書き込めない。
- 理由: ホストの書き込みキャッシュや強制アンマウントで FAT が壊れる
  リスクを避ける。v0.1 は「SD の中身を PC にコピーする」用途を優先。
- 書き込みを有効にする手順:
  1. シェルで `usb rw on`（確認プロンプト）。
  2. 設定 `usb.msc_rw=1` を保存。
  3. MSC を再列挙（`usb msc off` → `on`）。
- 書き込み有効時も、OS 側は FAT をアンマウントしたまま。ホストが
  eject するまで再マウントしない。
- 書き込み中にカードを抜いた場合は、ホストに I/O エラーを返し、
  OS 側はカードを再初期化する。ファイルシステムの修復はしない。

## 7. SD 排他

### 7.1 状態

```
NoMedia <-> MountedFs <-> MscActive <-> MscSuspended
                 ^                          |
                 +--------------------------+
```

| 状態 | OS の `/sdcard` | USB MSC | 説明 |
|---|---|---|---|
| `NoMedia` | なし | medium not present | カード未挿入 |
| `MountedFs` | FAT マウント | medium not present | 通常 |
| `MscActive` | **アンマウント** | ホストが所有 | 排他 |
| `MscSuspended` | アンマウント | 一時停止 | eject 処理中 |
| `Error` | なし | I/O エラー | 再初期化待ち |

### 7.2 遷移

1. **MSC 有効化**（`usb msc on` またはホストの `START STOP UNIT`）:
   1. `/sdcard` を利用中のファイルをすべて閉じる。閉じられなければ失敗。
   2. `fsync` して FAT をアンマウント。
   3. SD のブロックデバイスを storage から USB タスクへ移譲。
   4. 状態を `MscActive` に。UI は「USB storage」画面に切り替える。
   5. スクリプトの `fs` は SD を見ないので影響なし。設定アプリの
      SD ブラウザは「使用中」を表示する。
2. **ホストが eject**（`START STOP UNIT` の LoEj=1、または
   `PREVENT ALLOW MEDIUM REMOVAL` の解除）:
   1. 書き込みキャッシュを flush。
   2. ブロックデバイスを storage に返す。
   3. 1 秒後に FAT を再マウント。失敗したら `Error`。
3. **MSC 無効化**（`usb msc off`）:
   - ホストがマウント中なら拒否。`usb status` で「in use」を出す。
   - アンマウント済みなら 2 と同じ。
4. **カード抜去**:
   - `MscActive` 中: medium not present。ホストにエラー。
   - `MountedFs` 中: FAT をアンマウントし `NoMedia`。
5. **カード挿入**:
   - `NoMedia` から初期化。`MountedFs` へ。MSC は次のコマンドで
     容量を返す。

### 7.3 禁止事項

- MSC 有効中に OS が SD を読むこと。
- MSC 有効中に OTA が SD からイメージを読むこと。
- MSC 有効中に UI のファイルブラウザが SD を開くこと。
- 内部 LittleFS を MSC で見せること。
- ホストの書き込み中にカードを物理的に抜くこと（ユーザー操作）。

## 8. SPI バス仲裁（LCD と SD）

- LCD と SD は SCK (D8) と MOSI (D10) を共有する。MISO は SD のみ。
- `SpiBus` は排他ロック。1 トランザクションの間だけ保持する。
- LCD の 1 フレームは 115,200 bytes。80 MHz で約 12 ms、バスを占有する。
- SD の 1 セクタは 512 bytes。20 MHz で約 0.2 ms（オーバーヘッド除く）。
- 仲裁:
  - UI はフレーム転送を開始したら完了まで譲らない（途中で CS を
    切り替えない）。
  - MSC は 1 セクタごとにバスを取得・解放する。UI の 12 ms 待ちは許容。
  - MSC が待っている場合、UI は次のフレームを 10 fps に落とす
    （`usb.msc` 有効時）。これで MSC のレイテンシを 100 ms 未満に保つ。
  - クロック切り替えは CS をすべて high にし、DMA 完了を待ってから
    `spi_bus_reconfigure()`。LCD 80 MHz / SD 20 MHz。
- SD が 40 MHz で安定するなら、MSC 有効時だけ 40 MHz に上げる。
  ただし LCD との切り替え回数が増えるため、P5 で測定して決める。
- バスロックの保持中に I2C や USB の処理をしない。デッドロック防止の
  ため、ロック順は `spi -> sd_state -> ui` の一方向。

## 9. OTG ドライバの移植計画

### 9.1 前提

- ESP32-S3 の USB OTG は Synopsys DWC2 互換。`esp-hal` 1.0 の `otg_fs`
  モジュールは `esp_synopsys_usb_otg`（blocking）と
  `embassy_usb_synopsys_otg`（async）を使っている。
- カーネルは `esp-idf-svc`（std）であり、`esp-hal` をそのまま依存に
  加えると PAC・割り込み・ペリフェラル所有権が衝突する。**最終的な
  ファームウェアは `esp-hal` に依存しない**。
- 移植するのは低レベルglue（PHY、clock、interrupt、register block）と、
  `embassy-usb-synopsys-otg` への `Instance` 実装。DWC2 のプロトコル
  実装そのものは再利用する。

### 9.2 手順

1. **調査と固定**
   - `esp-hal` の `otg_fs` と `embassy-usb-synopsys-otg` の該当バージョンを
     特定し、`docs/research/usb-otg.md` にコミットハッシュとライセンスを記録。
   - `esp-hal` は MIT/Apache-2.0。移植コードに著作権表示とライセンスを残す。
2. **レジスタブロック**
   - ESP32-S3 の `USB_OTG` レジスタ（DWC2 の GCFG/GOTG/GINTMSK/
     DCFG/DCTL/DIEP/DOEP）を PAC または `volatile` で定義。
   - `embassy-usb-synopsys-otg` が要求する `Instance` / `Registers` 抽象に
     合わせる。合わない場合はクレートを vendoring して ESP32-S3 用の
     小さなアダプタを足す。
3. **クロックとリセット**
   - USB OTG のペリフェラルクロックを有効化。ESP-IDF の
     `periph_module_enable(PERIPH_USB_MODULE)` 相当、または
     `SYSTEM_PERIP_CLK_EN0_REG` の該当ビットを直接設定。
   - リセットを解除し、PHY を初期化。
4. **PHY**
   - 内蔵 Full-Speed PHY、device モード、pull-up 有効。
   - GPIO19/20 を USB 機能に割り当てる。GPIO matrix は使わない。
   - 外付け抵抗や VBUS 検出は無い前提。self-powered ではなく bus powered。
5. **割り込み**
   - `esp_intr_alloc(ETS_USB_INTR_SOURCE, ESP_INTR_FLAG_LEVEL1 | ESP_INTR_FLAG_IRAM, handler, arg, &handle)`。
   - handler は DWC2 の割り込み要因を読み、`embassy-usb` の
     `Driver::on_interrupt()` を呼び、USB タスクへ通知（FreeRTOS の
     task notification または `embassy-sync::Signal`）。
   - ISR ではログを出さない。キューに積むだけ。
6. **時間と実行**
   - `embassy-usb` は `embassy-time` を要求する。`esp_timer` の 1 ms
     コールバックで `embassy-time-driver` を実装するか、`esp-idf-svc` の
     非同期ランタイムに合わせる。
   - USB タスクは FreeRTOS タスク。`embassy-executor` をスレッドモードで
     回すか、`embassy_futures::block_on` で `Device::run()` を回す。
   - タスク優先度 6、core 0。CDC/MSC のコールバックはここで動く。
7. **ESP-IDF との衝突排除**
   - `CONFIG_TINYUSB_ENABLED=n`。
   - `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=n`。コンソールは UART0。
   - USB Serial/JTAG を JTAG 用に使う場合、OTG と同時に使えるかは
     未検証。デバッグは UART0 を基本にする。
   - `usb_serial_jtag` ドライバをリンクしない。
8. **クラス構成**
   - `embassy-usb` の `Builder` で `CdcAcmClass` と `MscClass` を
     登録し、`UsbDevice` を生成。
   - CDC の TX/RX は `embassy-sync::mpsc` でシェル/ログと接続。
   - MSC は `MscClass::new(&mut sd_block_device)`。`BlockDevice` 実装は
     SD の 512-byte 読み書きを storage タスクへ要求する。
9. **ビルドと検証**
   - `cargo build --release`（xtensa target）。
   - `cargo espflash flash --monitor`。
   - 最初は CDC のみ。MSC は次のターン。

### 9.3 移植の境界

| 移植する | 再利用する | 依存しない |
|---|---|---|
| PHY/clock/reset、GPIO19/20、割り込み登録、レジスタ定義、FIFO 設定 | `embassy-usb`、`embassy-usb-synopsys-otg`、`embassy-sync`、`embassy-time` | `esp-hal` クレート本体、TinyUSB、LVGL |

- `esp-hal` のコードをコピーする場合は、関数単位で
  `src/usb/otg_fs/` に置き、元のファイル名とライセンスをコメントに残す。
- `esp-hal` の `Peripheral` シングルトンや `AnyPin` 型には依存しない。
  ESP-IDF の GPIO API でピンを設定する。

### 9.4 既知のリスク

- ESP-IDF が USB PHY を初期化済みで、再初期化に失敗する。
- `esp_intr_alloc` の優先度が DWC2 の要求と合わない。
- `embassy-usb-synopsys-otg` の API が ESP32-S3 のレジスタ配置を
  仮定と違う形で要求する。
- `embassy-time` ドライバの実装が `esp-idf-svc` の時間と競合する。
- DWC2 の FIFO 割り当てが 1 KiB に収まらない。
- USB と WiFi/BLE の同時動作で、割り込みレイテンシが増える。
- Windows の CDC ドライバが `bDeviceClass=0xEF` + IAD を正しく
  解釈しない（通常は問題ないが、実機で確認）。

これらは P5 のゲートで 1 つずつ潰す。潰せないものがあれば、
フォールバックへ移る。

## 10. 2 ターンゲート

P5 の開始から **2 ターン**で判定する。ターンはエージェントの作業
ターンであり、暦日ではない。各ターンの終わりに結果をこの文書へ追記する。

### 10.1 ターン 1: CDC のみ

目標:

- OTG ドライバの移植がビルドできる。
- CDC-ACM として列挙される。
- USB 経由でシェルが動く。
- 1 MiB のループバック（送受信）が成功する。
- 10 分間、panic / watchdog / 切断がない。

合格条件:

- Windows 11 で COM ポートが見える。
- Linux で `/dev/ttyACM0` が見え、`stty` で 115200 に設定できる。
- `help` と `version` の応答が返る。
- 1 MiB のチェックサムが一致する。

不合格なら:

- ターン 2 は CDC の修正に使う。MSC には進まない。
- それでもだめならフォールバック A（C TinyUSB）へ。

### 10.2 ターン 2: MSC + 複合

目標:

- CDC + MSC の複合で列挙される。
- SD の先頭 16 MiB を読める。
- MSC 有効化で FAT がアンマウントされ、無効化で再マウントされる。
- CDC と MSC を同時に 10 分間使える。

合格条件:

- Windows でドライブが見え、`Get-Disk` で容量が一致する。
- Linux で `dd if=/dev/sdX bs=64k count=256 of=/dev/null` が成功し、
  SHA-256 が一致する。
- macOS で `diskutil list` に表示され、`dd` で読める。
- MSC read ≥ 300 KiB/s。
- CDC と MSC の同時使用で panic しない。

不合格なら:

- フォールバック A: C TinyUSB で CDC + MSC。
- フォールバック A も 1 ターンでだめならフォールバック B:
  MSC を落とし、CDC のみ（TinyUSB または USB Serial/JTAG）。

### 10.3 ゲートの記録

| 日付 | ターン | 結果 | 証拠 | 次の行動 |
|---|---|---|---|---|
| — | 1 | 未実施 | — | — |
| — | 2 | 未実施 | — | — |

- 結果は「合格 / 不合格 / 部分」で記録。
- 部分の場合は、何が動いて何が動かないかを列挙。
- ゲートを延長する場合は、ユーザーの明示的な承認を得る。
  自己判断で 3 ターン目に進まない。

## 11. フォールバック

### 11.1 A: C TinyUSB

- ESP-IDF の `tinyusb` コンポーネントを使う。
- `tusb_cdc` + `tusb_msc` のコールバックを Rust から `esp-idf-sys` で呼ぶ。
- 長所: ESP-IDF で実績がある。MSC の実装が早い。
- 短所: C のコールバックと Rust の境界、バッファの所有権、panic 時の
  安全性。Zero-C ではない。
- ゲート: 1 ターンで CDC + MSC が列挙し、16 MiB 読めること。
- 採用した場合、`os.md` の「USB は pure Rust」という記述を
  「CDC/MSC は C TinyUSB、Rust から制御」に変更し、ユーザーに報告する。

### 11.2 B: MSC を落とす

- CDC のみ。TinyUSB の CDC か、ESP32-S3 の USB Serial/JTAG を使う。
- USB Serial/JTAG は固定機能の CDC-ACM で、MSC はできない。
  デバッグコンソールとしては最も安定。
- 長所: USB のリスクを早期に切れる。シェルとログは確保できる。
- 短所: SD を PC から見られない。OTA は SD を物理的に抜いて
  PC でコピーする運用になる。
- 採用した場合、`usb.md` の MSC 章を「将来」に移し、`os.md` の
  受入基準から MSC を外す。ユーザーに明示的に報告する。

### 11.3 判断基準

| 状況 | 判断 |
|---|---|
| ターン 1 で CDC 列挙 | ターン 2 へ |
| ターン 1 で列挙できない | ターン 2 で修正。だめなら A |
| ターン 2 で複合列挙、MSC 読み取り可 | 合格 |
| ターン 2 で複合列挙、MSC が不安定 | A を 1 ターン試す |
| A もだめ | B（MSC 断念） |
| USB 自体が不安定でシェルも取れない | B（USB Serial/JTAG） |

## 12. 列挙・互換性テスト計画

### 12.1 環境

| OS | バージョン | ツール |
|---|---|---|
| Windows | 11 23H2 以降 | Device Manager, `Get-Disk`, `usbview` |
| Linux | Ubuntu 24.04 | `lsusb -v`, `dmesg`, `dd`, `sha256sum` |
| macOS | 15 以降 | `system_profiler SPUSBDataType`, `diskutil`, `dd` |

- 直接接続と USB 2.0 ハブ経由の両方。
- USB 3.x ポートでも 2.0 として列挙されること。
- 給電のみのハブ（バスパワー）で MSC が動くこと。

### 12.2 項目

1. **列挙**
   - デバイス名、VID/PID、シリアル、インタフェース数、EP 配置。
   - `lsusb -v` でディスクリプタが仕様と一致。
   - 列挙時間 < 2 s。
2. **CDC**
   - シェル `help`, `version`, `free`。
   - 1 MiB のパターン送受信、SHA-256 一致。
   - 115200 / 921600 / 任意の line coding で動く（実際の速度は不変）。
   - DTR の on/off で切断されない。
3. **MSC**
   - 容量が SD の CSD と一致。
   - 先頭 16 MiB と末尾 16 MiB の読み取り、SHA-256 一致。
   - ランダム 100 ブロックの読み取り。
   - RW 有効時: 1 MiB の書き込み → 読み戻し → SHA-256 一致。
   - 書き込み禁止時: 書き込みが sense 0x07/0x27 で拒否される。
4. **排他**
   - MSC 有効化で `/sdcard` がアンマウントされる。
   - MSC 無効化で再マウントされ、ファイルが読める。
   - MSC 有効中に `fs ls /sdcard` が失敗する。
   - MSC 有効中に OTA が SD を読もうとして失敗する。
5. **異常系**
   - MSC 読み取り中に SD を抜く → ホストに I/O エラー、OS は panic しない。
   - 書き込み中に USB を抜く → 再列挙後、カードを再初期化。
   - ホストのサスペンド/レジューム。
   - バスリセット 100 回。
   - 100 回の抜き差し。
6. **同時使用**
   - CDC で 1 KiB/s のログを流しながら MSC で 16 MiB 読む。
   - 10 分間、panic / watchdog / 転送エラーなし。
7. **性能**
   - MSC read ≥ 300 KiB/s、write ≥ 200 KiB/s（RW 時）。
   - CDC ≥ 300 KiB/s（双方向）。
   - CPU 使用率 < 30%（USB タスク + storage）。
   - UI は MSC 有効中 10 fps 以上。

### 12.3 証拠の残し方

- `lsusb -v`、`dmesg`、`system_profiler` の出力を
  `docs/research/usb-otg/` に保存し、要約を
  `docs/research/usb-otg.md` に書く（P5 で作成）。
- チェックサム、転送時間、CPU 使用率を表にする。
- 失敗時は、ホスト側のエラーコードと blueberry-os のログを両方残す。

## 13. 受入基準

| 項目 | 基準 | 段階 |
|---|---|---|
| 列挙 | Windows / Linux / macOS で CDC + MSC | P5 |
| CDC | シェル、1 MiB ループバック | P5 |
| MSC | 16 MiB 読み、SHA-256 一致 | P5 |
| 排他 | MSC 有効中に OS が SD を触らない | P5 |
| 再マウント | MSC 無効化後に FAT が戻る | P5 |
| 異常系 | 抜去・バスリセットで panic しない | P5 |
| 同時使用 | CDC + MSC 10 分安定 | P5 |
| 性能 | MSC ≥ 300 KiB/s、CDC ≥ 300 KiB/s | P5 |
| ゲート | 2 ターンで判定、記録を残す | P5 |

## 14. 未検証事項

- **OTG ドライバの移植全体**。`esp-hal` の `otg_fs` が
  `esp-idf-svc` と共存できるかは未確認。本仕様の最大のリスク。
- `embassy-usb-synopsys-otg` を ESP32-S3 のレジスタに直接適合できるか。
- ESP-IDF の USB PHY / クロック初期化との競合。
- DWC2 の FIFO が本構成の EP 予算に収まるか。
- Windows が `bDeviceClass=0xEF` + 2 つの IAD をどう解釈するか。
- `0x303A:0x82A0` の PID が将来も使えるか（保証なし）。
- SD と LCD の SPI 共有で、MSC と 30 fps が両立するか。
  MSC 有効時は 10 fps に落とす前提。
- SD の 20 MHz / 40 MHz の安定性。
- USB 給電 500 mA で SD の書き込みピークに耐えるか。
- macOS の MSC ドライバが read-only の sense をどう扱うか。
- USB Serial/JTAG と OTG の同時使用（デバッグ時）。
- `esp-idf-svc` のバージョンと `embassy-usb` の互換性。

これらは P5 のゲートで検証し、結果をこの文書に追記する。未検証のまま
「動く」と主張しない。
