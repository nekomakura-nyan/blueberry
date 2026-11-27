# カーネル選択と信頼境界

- 作成: 2026/11/27 (UTC+9)
- 状態: Draft 0.1
- 対象: XIAO ESP32-S3 + Round Display 上の blueberry-os
- 目的: FreeRTOS/ESP-IDF を維持するか、`esp-hal` で自作カーネルへ移るかを、技術・コスト・セキュリティの3軸で整理する。

---

## 0. 結論

1. **FreeRTOS と C が必要な直接理由は「閉源の WiFi/BLE blob が ESP-IDF/FreeRTOS の ABI に依存しているから」**であり、「閉源だから危険だから」ではない。
2. **FreeRTOS 自体は MIT のオープンソース**。C も言語であり、それ自体が危険なわけではない。
3. **危険の本体は、WiFi/BLE の閉源 blob と、MMU がないためプロセス隔離できないこと**。
4. **WiFi/BLE を捨てれば**、FreeRTOS/ESP-IDF/C なしの bare-metal Rust OS は可能。
5. **WiFi/BLE を残す限り**、C blob は不可避。ゼロ C は不可能。
6. セキュリティ最優先なら、**2チップ構成（Rust OS + 無線コプロセッサ）**が現実解。

---

## 1. 現在のスタックと信頼境界

```
┌──────────────────────────────────────────────┐
│ Berry packages (アプリ)                       │  ← 権限で制限。ただしMMU隔離なし
├──────────────────────────────────────────────┤
│ blueberry-os 自作層 (Rust)                         │  ← 自コード。監査可能
│  service / supervisor / event bus             │
│  Berry-Sub / UI / package manager             │
├──────────────────────────────────────────────┤
│ ESP-IDF (主に Apache-2.0)                     │  ← 大規模。監査は現実的でない
│  drivers / NVS / HTTP / OTA                   │
├──────────────────────────────────────────────┤
│ FreeRTOS (MIT)                                │  ← オープンソース
├──────────────────────────────────────────────┤
│ WiFi/BLE controller + PHY (閉源blob)          │  ← 特権で動作。監査不可
├──────────────────────────────────────────────┤
│ ROM bootloader (不変) / Xtensa CPU            │  ← 変更不可
└──────────────────────────────────────────────┘
```

信頼境界は「アプリ ↔ OS」「OS ↔ ESP-IDF」「ESP-IDF ↔ blob」「blob ↔ ハードウェア」の4段。MMUがないため、境界は**論理的な権限制御だけ**で、メモリ保護はない。

---

## 2. 何がオープンで、何がクローズドか

| 構成要素 | ライセンス/状態 | 監査 | 備考 |
|---|---|---|---|
| FreeRTOS | MIT | 可能 | ESP-IDFに同梱 |
| ESP-IDF本体 | Apache-2.0 | 可能（大規模） | ドライバ、NVS、HTTP、OTAなど |
| WiFi/BLEコントローラ | 閉源バイナリ | 不可 | `libnet80211.a`, `libpp.a`, `libbt.a` など |
| RF PHY / キャリブレーション | 閉源バイナリ | 不可 | `libphy.a`、`phy_init`データ |
| ROMブートローダ | マスクROM | 不可 | 仕様は公開。変更不可 |
| Xtensa CPU ISA |  proprietary | 不可 | GCC/binutilsは対応 |
| blueberry-os自作層 | 本リポジトリ | 可能 | Rust |
| Berry-Sub / UI / パッケージ管理 | 本リポジトリ | 可能 | Rust |
| C言語 | 言語仕様 | — | 危険性の原因ではない |

---

## 3. なぜ C / FreeRTOS が必要なのか

### 3.1 blobの依存関係

WiFi/BLE blob は、ESP-IDF が提供するOS抽象化（タスク、キュー、セマフォ、イベント、メモリ）に依存している。FreeRTOS を別のスケジューラに置き換えると、この抽象化層を互換実装する必要がある。仕様は非公開で、blobの内部期待も不明なため、**現実的な互換実装は難しい**。

### 3.2 帰結

- WiFi/BLEを残す → ESP-IDF + FreeRTOS + C blob を残す
- WiFi/BLEを捨てる → `esp-hal` no_std + 自作カーネル + Rust で完結可能
- 「FreeRTOSだけ抜く」は、blobのOSアダプテーションを自作する必要があり、費用対効果が悪い

### 3.3 Cは「危険」ではない

Cはメモリ安全でない言語だが、危険の本体は「監査できない特権blob」と「MMU不在」である。自作層をRustにしても、blobのバグは防げない。

---

## 4. 「危険」の正体

| リスク | 内容 | 影響 |
|---|---|---|
| blobの脆弱性 | WiFi/BLEのフレーム処理、認証、暗号 | 遠隔攻撃、OS全体の侵害 |
| 監査不能 | バイナリのみ。バックドアの有無を確認できない | サプライチェーン信頼 |
| MMU不在 | プロセス/タスク間のメモリ保護がない | 1つのバグが全体を壊す |
| Cのメモリ安全 | ESP-IDF/ドライバのバッファオーバーフロー等 | 特権昇格 |
| 物理アクセス | フラッシュ読出し、JTAG | 鍵・トークン漏洩 |
| パッケージ | Berryスクリプトの暴走 | VM制限で緩和。ネイティブ隔離なし |
| OTA | 署名なし更新 | 改ざん |

---

## 5. 選択肢

### A. 現行維持（ESP-IDF + FreeRTOS）

- カーネル: FreeRTOS
- WiFi/BLE: ESP-IDF C
- OS層: 自作Rust
- 長所: 安定、WiFi/BLE/OTA/NVS/USBが使える、開発が速い
- 短所: 閉源blob、MMU不在、ESP-IDF依存
- 工数: 現行の延長
- リスク: 低（機能面）

### B. `esp-hal` no_std + 自作カーネル

- カーネル: 自作（協調イベントループ or プリエンプティブ）
- WiFi/BLE: `esp-wifi`（C blob、unstable）
- 長所: FreeRTOS/ESP-IDFを排除。OS全体を自作・監査可能
- 短所: WiFi/BLE/USB/PSRAMがunstable。ドライバを自作
- 工数: PoC 3〜6ヶ月、実用6〜12ヶ月
- リスク: 高

### C. 2チップ構成（Rust OS + 無線コプロセッサ）

- メインMCU: RP2350 / STM32U5 / nRF5340 など（Rust-native、WiFi blobなし）
- 無線: ESP32-C6/ESP32-S3 をATコマンド/独自プロトコルのコプロセッサとして使う
- 長所: 閉源blobをメインOSから隔離。UART/SPIの狭い境界だけ信頼
- 短所: BOM増、電力増、基板大型化、プロトコル設計
- 工数: ハード設計込みで数ヶ月
- リスク: 中（分離により軽減）

### D. 完全ベアメタル自作（無線なし）

- カーネル: 完全自作（ブートローダから）
- WiFi/BLE: なし
- 長所: 完全自作。監査可能
- 短所: 年単位。無線なし
- リスク: 極大

### 比較

| 項目 | A | B | C | D |
|---|---|---|---|---|
| FreeRTOS | 使う | なし | なし | なし |
| C依存 | blob+IDF | blob | コプロセッサ側のみ | なし |
| WiFi/BLE | 安定 | unstable | コプロセッサ経由 | なし |
| 監査性 | 低（blob） | 中（blob残） | 高（境界が狭い） | 高 |
| メモリ隔離 | なし | なし | チップ間で分離 | なし |
| 工数 | 小 | 大 | 中〜大 | 極大 |
| 推奨用途 | 製品 | 研究 | セキュリティ重視 | 学習・無線不要 |

---

## 6. 推奨

### 6.1 製品として進める

**Aを維持**。FreeRTOSはスケジューラに過ぎず、OS層はすでに自作。P1/P2（表示・入力・Berry統合）を完成させる。セキュリティは「blobを信頼する前提」で、後述の強化策を適用する。

### 6.2 研究としてFreeRTOSを抜ける

**Bを別ブランチ `bare/` でPoC**。現行 `main` は製品ブランチとして残す。ゲート:

1. `esp-hal` 起動・ログ・GPIO
2. GC9A01をSPIで描画
3. SDカードを`embedded-sdmmc`でマウント
4. `berry-sub`を`no_std`化してスクリプト実行
5. 協調イベントループでシェル/アプリ切替
6. `esp-wifi`でWiFi接続（C blob許容）

ここまで通れば「FreeRTOSなし自作OS」の土台。通らなければAに戻す。

### 6.3 セキュリティ最優先

**Cの2チップ構成**。メインMCUでOS/UI/アプリを動かし、無線はコプロセッサに閉じ込める。閉源blobの影響範囲を「UART/SPIの向こう側」に限定できる。コストは上がるが、監査性と隔離は最も高い。

---

## 7. Bの移行計画（選ぶ場合）

### 7.1 クレートのno_std化

| クレート | 対応 |
|---|---|
| `berry-sub` | `alloc::rc::Rc`, `alloc::collections::BTreeMap`, `hashbrown::HashMap`。`SystemTime`→RTCトレイト、`std::fs`→VFSトレイト |
| `blueberry-ui` | `alloc`。ほぼそのまま |
| `blueberry-drivers` | `core`のみ。そのまま |
| `blueberry-render` | `alloc` + `embedded-graphics`（no_std対応） |
| `blueberry-manifest` | `alloc`。そのまま |
| `blueberry-pkg` | `alloc`。そのまま |
| `blueberry-runtime` | `alloc` + VFSトレイト |
| `blueberry-os-core` | `std::sync::mpsc`/`thread`/`Mutex`を`embassy-sync`/`critical-section`/協調イベントループへ |
| `firmware` | `esp-idf-svc`→`esp-hal` + 自作ランタイム |

### 7.2 カーネル

- 協調イベントループ + `embassy-executor`
- タイマ、入力、ネットワーク、アプリをポーリング
- `berry-sub`の操作数制限で暴走を防ぐ
- プリエンプティブが必要ならXtensaのコンテキストスイッチを自作（後回し）

### 7.3 ドライバ

- SPI: `esp-hal::spi`
- I2C: `esp-hal::i2c`
- GPIO: `esp-hal::gpio`
- PSRAM: `esp-hal`のPSRAM初期化（unstable）
- SD: `embedded-sdmmc` + SPI
- USB: `esp-hal` OTG + `embassy-usb`
- WiFi/BLE: `esp-wifi`（C blob）

### 7.4 ゲート

- 表示が出る（30fps）
- SDが読める
- Berryスクリプトが動く
- WiFiが繋がる
- フラッシュに収まる（3MB）
- 1時間の連続稼働

---

## 8. Cの2チップ構成（セキュリティ重視）

```
┌─────────────────────────┐      UART/SPI      ┌──────────────────────┐
│ メインMCU (Rust OS)      │ ◄───────────────► │ 無線コプロセッサ       │
│  RP2350 / STM32U5 /      │  狭いプロトコル    │  ESP32-C6 / ESP32-S3  │
│  nRF5340                 │                   │  WiFi/BLE blob        │
│  UI / Berry / 保存       │                   │  ATコマンド or 独自FW  │
└─────────────────────────┘                   └──────────────────────┘
```

- メインOSはblobを実行しない
- 無線側の侵害がメインOSへ直接及ばない
- 無線側はファーム更新で対応
- コスト: チップ追加、基板、電力、プロトコル設計
- 向く用途: 監査性・隔離が最優先の製品

---

## 9. セキュリティ強化チェックリスト（A/B共通）

- [ ] Secure Boot v2
- [ ] Flash Encryption
- [ ] 署名付きOTA + ロールバック
- [ ] 本番でJTAG/デバッグ無効化
- [ ] NVSの秘密情報を最小化（トークンは短命）
- [ ] WiFi/BLEの最新ファーム適用とCVE監視
- [ ] 不要サービスの停止（HTTP/BLE/OTAの公開範囲）
- [ ] ネットワーク分離（VLAN/AP分離）
- [ ] パッケージ署名（Ed25519）と権限
- [ ] VMの操作数/メモリ上限
- [ ] WDT、ブラウンアウト、coredump
- [ ] 物理アクセス前提の設計（分解・読出し）

---

## 10. 未決事項

1. WiFi/BLEは必須か。捨てられるならB/Dが最もクリーン。
2. 脅威モデルの優先順位（遠隔攻撃 / 物理 / サプライチェーン）。
3. 2チップ構成のBOM・サイズ・電力の許容度。
4. Bを選ぶ場合、どこまでを自作するか（ブートローダ含むか）。
5. Berryパッケージに署名を入れるか。

---

## 11. WiFi/BLE blobの資料入手先

### 11.1 まず知っておくこと（重要）

ESP-IDF v5.5 の WiFi/BLE/PHY バイナリは「プロプライエタリ」ではなく、
**Apache-2.0 の Object form** として配布されている。ローカルの README と
LICENSE が根拠。

- `components/esp_wifi/lib/README.rst`
- `components/esp_wifi/lib/LICENSE`（Apache-2.0）
- `components/esp_phy/lib/README.rst`
- `components/esp_phy/lib/LICENSE`（Apache-2.0）
- `components/bt/controller/lib_esp32c3_family/README.md`（ESP32-C3/S3 BLE）
- `components/bt/controller/lib_esp32c3_family/LICENSE`（Apache-2.0）

つまり「ライセンスが閉源」ではなく、**ソースが配布されていないだけ**。
監査性の議論とライセンスの議論は分けて考える。

### 11.2 公開資料

- ESP32-S3 Technical Reference Manual / Datasheet
- ESP-IDF Programming Guide（Wi-Fi / Bluetooth / RF calibration）
- `docs/en/api-guides/RF_calibration.rst`
- `components/esp_phy/esp32s3/phy_init_data.c`
- `components/esp_phy/esp32s3/include/phy_init_data.h`
- `docs/en/api-guides/partition-tables.rst`（`phy_init` パーティション）
- ESP-IDF Security guides（Secure Boot / Flash Encryption）
- Espressif Security Advisories

### 11.3 問い合わせ先（優先順）

1. **Espressif Technical Support / Contact**
   - <https://www.espressif.com/en/contact-us>
   - 商用・NDA・ソース提供可否・統合資料
2. **ESP32 Forum**
   - <https://esp32.com/>
   - 公開Q&A。Espressifエンジニアも回答する
3. **GitHub `espressif/esp-idf` Issues / Discussions**
   - <https://github.com/espressif/esp-idf/issues>
   - バグ、ドキュメント不備、バージョン差分
4. **販売代理店のFAE**（Seeed / Digi-Key / Mouser など）
   - 商用ルートのエスカレーション
5. **Espressif Sales**
   - NDA、ライセンス、ソースアクセス
6. **Espressif PSIRT / Security Advisories**
   - <https://www.espressif.com/en/support/security-advisories>
   - 脆弱性報告・CVE。資料請求はしない

### 11.4 聞くべきこと

- `libnet80211` / `libpp` / `libbt` / `libphy` のバージョン、リリースノート、CVE履歴
- RF calibration の詳細と `phy_init` データ形式
- ESP32-S3 固有の統合制約（PSRAM、Wi-Fi/BLE coexistence、power）
- コントローラ/PHY のソース提供可否（NDA/商用）
- セキュリティレビュー / ペネトレーションレポートの有無
- 既知の脆弱性と修正ポリシー

### 11.5 期待値

- ソース公開は期待できない。Espressifはバイナリ提供が基本。
- NDAでも「統合資料・RF資料」は出る可能性があるが、PHY/コントローラの
  ソースは難しい。
- 監査性が必要なら、2チップ構成でblobを隔離するか、BLEのみ
  Zephyr/nRF52のオープンコントローラを使う。

### 11.6 問い合わせ文テンプレート（English）

```text
Subject: Documentation request: ESP32-S3 Wi-Fi/BLE controller and PHY binary libraries

Hello Espressif Support,

We are integrating the ESP32-S3 (ESP-IDF v5.5) into a product and would like
to clarify the documentation and support options for the Wi-Fi/BLE controller
and PHY binary libraries (libnet80211, libpp, libbt, libphy).

Could you please provide or point us to:
1. The version/release notes and CVE history for these binary libraries.
2. Public or NDA documentation for RF calibration and the phy_init data format.
3. ESP32-S3-specific integration constraints (PSRAM, Wi-Fi/BLE coexistence,
   power management).
4. Whether controller/PHY source code or additional integration documentation
   is available under a commercial or NDA agreement.
5. Any security review, penetration test report, or vulnerability disclosure
   policy for these components.

We understand the libraries are distributed as Apache-2.0 object code. We are
 evaluating whether a commercial agreement can provide additional assurance.

Best regards,
<name / company>
```

---

## 12. 参考

- FreeRTOS license: MIT
- ESP-IDF: Apache-2.0（一部blob）
- `esp-hal`: MIT/Apache-2.0、ESP32-S3対応、WiFi/BLE/USB OTGはunstable
- `esp-wifi`: C blobのRustラッパー
- ESP32-S3 TRM: ブート、MMU、USB、RF
- 本リポジトリ `docs/research/rust-esp32s3.md`
