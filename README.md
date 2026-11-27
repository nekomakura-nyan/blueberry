# blueberry-os

Repository: <https://repos.nekomakura.space/lunalabs/blueberry>

XIAO ESP32-S3 + Round Display 上に構築する小さなアプリOS。

- カーネル: Rust (`esp-idf-svc`, std)
- UI: `embedded-graphics` + 自作最小ウィジェット (LVGLは使わない)
- パッケージ: Berry互換サブセットをRustで再実装 (`berry-sub`)
- USB: `embassy-usb` + `esp-hal` のS3 OTGドライバ移植 (P3で判定)
- 無線: WiFi/BLEはESP-IDF C (零Cは不可)

## UIプレビュー

![launcher demo](docs/images/launcher_demo.png)

`cargo run -p blueberry-render --example launcher_demo` で再生成できます。

## ディレクトリ

```
host/                   # ホストでテストできるRustクレート群
  crates/berry-sub/     # Berry互換サブセットVM
  crates/blueberry-os-core/  # イベントバス・サービス・スーパーバイザ・シェル
  crates/blueberry-ui/       # ウィジェット・レイアウト・ヒットテスト
  crates/blueberry-drivers/  # GC9A01 / CHSC6X / 電池 / バックライト
  crates/blueberry-runtime/  # BerryネイティブAPI (`ui`, `fs`) と権限
  crates/blueberry-manifest/ # JSONパーサと manifest 検証
  crates/blueberry-pkg/      # パッケージスキャンと権限マッピング
  crates/blueberry-render/   # embedded-graphics レンダラとRGB565フレームバッファ
firmware/               # ESP32-S3バイナリ (esp-idf-svc)
docs/spec/              # OS/スクリプト/UI/USBの仕様
docs/research/          # ツールチェーン・USB OTGの調査
apps/                   # サンプルパッケージ (Berry)
scripts/                # ビルド・書き込み・テスト
```

## ホストテスト

```powershell
cd host
cargo test
```

現状のテスト数と実装範囲は [docs/STATUS.md](docs/STATUS.md) を参照。

## Berryスクリプトを単体実行

```powershell
cd host
cargo run -p berry-sub --example run -- ..\apps\hello\main.be
```

## ランチャーUIのプレビュー

```powershell
cd host
cargo run -p blueberry-render --example launcher_demo
```

`host/target/launcher_demo.ppm` に240x240のプレビューを出力します。

## ファームウェア

```powershell
.\scripts\setup.cmd        # 初回のみ: espup / cargo-espflash / Xtensa Rust
.\scripts\build.cmd        # CARGO_TARGET_DIR=C:\t でビルド
.\scripts\flash.cmd COM5
```

`esp-idf-sys` はWindowsで出力ディレクトリが88文字を超えると失敗する
(`Too long output directory`)。`build.ps1` / `flash.ps1` は
`CARGO_TARGET_DIR=C:\t` を自動設定する（`BLUEBERRY_TARGET_DIR`で変更可）。
`subst` は効かない。`build-short.cmd` はさらに `C:\xo` へミラーする予備手段。
ESP-IDFのsubmodule取得がWindows Gitの`fork`エラーで失敗する場合は
`scripts\fix-idf-submodules.cmd` を実行する（WSLのgitを使用）。

ツールチェーン（`espup` / `cargo-espflash` / `ldproxy` / Xtensa Rust 1.98.1.0）は導入済み。
ESP-IDF v5.5のビルドとCOM6への書き込みに成功し、実機で起動を確認（1秒ごとのheartbeatとGPIO21のLED点滅）。詳細は
`docs/STATUS.md` と `docs/research/rust-esp32s3.md` を参照。

## 状態

- P0: 仕様・OSスケルトン・BerryサブセットVM・UI最小セット・ドライバ・パッケージ基盤
- P1以降: [docs/spec/os.md](docs/spec/os.md) のロードマップを参照

## 設計資料

- [docs/architecture/kernel-and-trust.md](docs/architecture/kernel-and-trust.md):
  FreeRTOS/ESP-IDFを維持するか、`esp-hal`で自作カーネルへ移るかの比較
  （C/FreeRTOSが必要な理由、閉源blobの信頼境界、2チップ構成、移行計画）

## 既知の制約

- 実機ビルド・書き込みは未検証（ツールチェーン未導入）。
- `ui` はP0簡易API。座標・ウィジェットID・`opts`はP1。
- Berry VMは `Rc<RefCell<...>>` ベース。アプリ終了時にVMごと破棄する。
- WiFi/BLEはESP-IDF Cのまま。零Cはこのハードウェアでは不可能。
