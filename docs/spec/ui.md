# blueberry-os UI 仕様

- Status: Draft 0.1
- Date: 2026-11-27
- 対象: GC9A01 240x240 丸型 TFT、CHSC6X タッチ
- 実装: `host/crates/blueberry-ui`（ロジック）+ `firmware/blueberry-os/src/ui`（バックエンド）
- 関連: [`os.md`](os.md), [`script.md`](script.md)

> **P0 実装状況:** `host/crates/blueberry-ui` は Label / Button / List / Icon /
> Toast / Progress / Screen と、`FillRect` / `StrokeRect` / `Text` / `Line` /
> `FillCircle` / `RoundClip` の表示リスト、円ヒットテストを実装済み。
> レイアウトは全画面 `layout(bounds)` のみで、Stack/Center/Fill、座標付き
> ウィジェット、フォントメトリクス、フレームループ、実機 SPI 転送は P1。
> 以下の「P1」と書かれた部分は目標契約であり、P0 では未実装。

## 1. 画面と制約

| 項目 | 値 |
|---|---|
| パネル | GC9A01、円形、240x240 |
| 色 | RGB565（65,536 色） |
| インタフェース | SPI、mode 0、目標 80 MHz、DMA |
| ピン | CS=D1, DC=D3, SCK=D8, MOSI=D10, BL=D6 |
| タッチ | CHSC6X、I2C `0x2E`、INT=D7、100 Hz |
| 表示向き | 固定。回転 API は v0.1 では無い |
| 座標 | 左上 (0,0)、x 右、y 下、0..239 |

- 物理的な表示領域は円。四隅は見えない、またはベゼルで隠れる。
- 画面の外側に 2〜4 px のベゼルがある。端の 2 px は描画しない。
- タッチの有効領域も円。四隅のタップは届かない前提で設計する。
- バックライトは LEDC PWM。0 = 消灯、100 = 最大。起動時は 0 から
  200 ms でフェードインする。
- ティアリング防止用の TE ピンは配線されていない（未検証）。v0.1 は
  単一フレームバッファで、描画完了後に DMA 転送する。転送中の書き換えはしない。

## 2. 円形セーフエリア

### 2.1 定義

- 中心: `C = (120, 120)`
- レイアウト用半径: `R_LAYOUT = 112`（ベゼル 8 px を確保）
- タッチ用半径: `R_TOUCH = 118`
- P0 の `Screen` は `clip_radius = min(w,h)/2 = 120` でヒットテストする。
  セーフエリアとタッチ半径を分けるのは P1 の目標。
- すべての**操作要素**（Button, List, Progress のつまみ等）は
  `R_LAYOUT` の円内に完全に収まること。
- 装飾（背景、区切り線）はこの限りではないが、円外に見えてはいけない。

### 2.2 幅の計算

高さ `y` における円の弦の幅:

```
dy = y - 120
half = sqrt(R_LAYOUT^2 - dy^2)
safe_width(y) = floor(2 * half)
safe_left(y)  = 120 - half
safe_right(y) = 120 + half
```

代表値:

| y | 幅 | 用途 |
|---:|---:|---|
| 8 | 0 | 使わない |
| 16 | 80 | ステータス 1 行（短い） |
| 32 | 128 | タイトル |
| 60 | 186 | 本文 |
| 120 | 224 | 最大幅 |
| 180 | 186 | 本文 |
| 208 | 128 | フッター |
| 224 | 80 | 使わない |

- テキストは「その行の y における弦の幅」を超えないように折る/省略する。
- リストやカードの矩形は、上端と下端の両方で弦の内側にあること。
  矩形の四隅が円外なら、幅を狭めるか、角を丸める。
- 画面全体を使う背景は描いてよい（ベゼルが隠す）が、その上に
  置く文字はセーフエリア内に限る。
- 円の外側をタップしても、ヒットテストは `R_TOUCH` で弾く。

### 2.3 レイアウトの原則

- ヘッダ（ステータス）は y=24〜40 の範囲に 1 行。幅は 112 px 以下。
- 本文は y=56〜156。中央寄せ。行ごとに弦の幅を使う。
- アクション（ボタン）は y=160〜200。幅は 150 px 以下、高さ 40 px。
- 下側 40 px は円が細くなるため、操作要素を置かない。
- 画面端に 16 px のインセットを取り、その内側で円制約を適用する。
- どうしても収まらない場合は、フォントを 1 段落とすか、スクロールさせる。
  はみ出したまま描画しない。

## 3. レンダリングモデル

### 3.1 パイプライン

```
WidgetTree (retained)
   -> layout (dirty なとき)
   -> display list (Vec<Command>, 最大 512)
   -> rasterizer (embedded-graphics DrawTarget)
   -> framebuffer (RGB565, 240x240)
   -> SPI DMA -> GC9A01
```

- ウィジェットツリーは UI タスクが所有する。
- スクリプトからの `ui.*` はコマンドキュー経由。UI タスクがフレーム先頭で
  適用する。直接ツリーを触らない。
- レイアウトは `dirty_layout` のときだけ再計算する。
- 表示リストは毎フレーム作り直す。最大 512 コマンド。超えたら
  装飾コマンドから落とし、`E007` をログ。操作要素は落とさない。
- ラスタライズは `embedded-graphics` の `DrawTarget<Color = Rgb565>`。
- フォントは `MonoFont`。アンチエイリアスは無い。
- アルファ合成は無い。半透明が必要な場合は、テーマ側で事前に混色した
  不透明色を使う。
- 角丸は `RoundedRectangle`。半径は 8 px 固定（ボタン/カード）。P1。
- 円弧は `Arc`。Progress のリングに使う。P1（P0 は横バーのみ）。

### 3.2 フレームバッファ

- 形式: RGB565、リトルエンディアン（GC9A01 の RAM 順）。
- サイズ: `240 * 240 * 2 = 115,200 bytes`。
- 配置: 内部 SRAM の DMA 可能領域。PSRAM は使わない（v0.1）。
- 1 枚のみ。ダブルバッファは 230.4 KiB となり、WiFi/BLE と共存しにくい。
- 確保に失敗した場合のフォールバック:
  - 16 ラインのストライプバッファ x2（`240 * 16 * 2 = 7,680 bytes` x2）。
  - 表示リストを 15 回再生して 16 ラインずつ描く。
  - 目標 fps は 20 に落とす。起動ログに `ui.fallback=stripe` を出す。
- フレームバッファのクリアは `fill(Rgb565::BLACK)` ではなく、
  テーマの背景色で塗る。全面塗りは 57,600 ピクセル。

### 3.3 表示リスト

P0 の `blueberry-ui::display_list::DrawCommand`:

```rust
pub enum DrawCommand {
    FillRect { rect: Rect, color: Color },
    StrokeRect { rect: Rect, color: Color, width: u32 },
    Text { pos: Point, text: String, color: Color, size: u8 },
    Line { from: Point, to: Point, color: Color },
    FillCircle { center: Point, radius: u32, color: Color },
    RoundClip { rect: Rect, radius: u32 },
}
```

- `Text` の `size` はスケール倍率（1, 2, ...）。フォントデータと
  メトリクスはバックエンドが持つ。P0 は `embedded-graphics` の
  `MonoFont` を倍率で選ぶ想定で、厳密な測定は P1。
- `RoundClip` はリストの先頭に 1 回だけ出し、リスト全体に適用する。
- P1 で `RoundRect`、`Arc`、`Image` を追加する。P0 の Progress は
  横バーのみで、リングは P1。
- P0 は `Vec<DrawCommand>`。固定容量化（512 コマンド）と
  `size_of` の上限は P1。1 フレーム中のヒープ確保を避ける。
- 画像は v0.1 では扱わない。アイコンは P0 では `Text` のグリフ
  （`<`, `>`, `!` など）で代替し、P1 で 1bpp ビットマップにする。

以下は P1 の目標形:

```rust
pub enum Command {
    FillRect { rect: Rect, color: Rgb565 },
    RoundRect { rect: Rect, radius: u8, fill: Rgb565, stroke: Rgb565 },
    Line { from: Point, to: Point, color: Rgb565, width: u8 },
    Text { pos: Point, text: TextId, font: FontId, color: Rgb565, align: Align },
    Circle { center: Point, radius: u8, fill: Rgb565, stroke: Rgb565 },
    Arc { center: Point, radius: u8, start: i16, end: i16, color: Rgb565, width: u8 },
    Icon { pos: Point, icon: IconId, size: u8, color: Rgb565 },
}
```

- `TextId` はテキストアリーナのインデックス。1 フレーム内で最大 64 個、
  合計 8 KiB。
- `Rect` は `i16` 座標。画面外はクリップする。
- `Command` は 32 bytes 以下に抑える（`size_of` をテストする）。
- 表示リストは固定容量 `heapless::Vec<Command, 512>`。ヒープ確保しない。
- クリップは矩形のみ。円クリップはレイアウト段階で保証する。
  どうしても必要なら、円の内外を 1 px 単位で判定するのではなく、
  ウィジェット側で角丸と内側パディングを使う。
- 画像は v0.1 では扱わない。アイコンは 1bpp の埋め込みビットマップ。

## 4. ウィジェット

### 4.1 共通

以下は P1 の目標モデル。P0 は `Widget` trait と各構造体で、`id` / `owner` /
`z` を持たない。P0 の `Screen` は追加順に描画し、ヒットテストは逆順。

```rust
pub struct Widget {
    pub id: WidgetId,          // 1..=64
    pub kind: WidgetKind,
    pub rect: Rect,
    pub visible: bool,
    pub enabled: bool,
    pub z: u8,
    pub style: Style,
    pub owner: Owner,          // System | App(app_hash)
}
```

- `WidgetId` は 1〜64。0 は無効。
- `z` は同親内の描画順。大きいほど手前。v0.1 は 0〜15。
- `visible=false` は描画もヒットテストもしない。
- `enabled=false` は描画するが、ヒットテストでイベントを消費する
  （親へ抜けない）。淡色で表示する。
- すべてのウィジェットは `R_LAYOUT` の円内に収まること。レイアウト時に
  はみ出す場合は幅を縮める。縮められない場合は作らない（`E005`）。
- 1 スクリプトあたり 64 個。システム UI（ステータス、トースト）は別枠で
  最大 16 個。

### 4.2 Label

> **P0:** 1 行、`size` スケールのみ。`align`、2 行、`font` 名は P1。

| 項目 | 仕様 |
|---|---|
| テキスト | 最大 256 bytes、最大 2 行 |
| フォント | `small` / `body` / `title` |
| 整列 | left / center / right |
| 色 | 前景色。背景は透明（親の背景） |
| 省略 | 幅を超える場合は末尾を `...` |
| 改行 | `\n` のみ。自動折り返しは v0.1 ではしない |

- 2 行目は `\n` で明示したときだけ。行間はフォントの line height。
- ベースラインは `embedded-graphics` の `Text` に任せる。
- テキストに非 ASCII が来た場合は `?` に置換し、1 回だけ警告ログ。

### 4.3 Button

| 項目 | 仕様 |
|---|---|
| 最小サイズ | 64x40（タッチ目標 44x44 を満たす） |
| 最大サイズ | 200x80（円制約を満たす範囲で） |
| 表示 | 角丸 8 px、背景 `surface`、枠 `border`、中央ラベル |
| 状態 | Normal / Pressed / Disabled |
| 押下 | 背景を `accent_dim` に、枠を `accent` に |
| コールバック | `on_tap(id)`、`on_long_press(id)` |
| 長押し | 600 ms |
| 連打 | 300 ms のデバウンス |

- 押下中に指がボタン外へ 8 px 以上出たらキャンセル。
- 押下から離すまでが 250 ms 未満、移動 8 px 未満ならタップ。
- タップは「離した位置」がボタン内にあること。
- ラベルは 1 行、幅に収まらなければ `...`。

### 4.4 List

| 項目 | 仕様 |
|---|---|
| 項目数 | 最大 32 |
| 項目高 | 34 px |
| 表示行 | 高さから計算（例: 140 px で 4 行） |
| 選択 | タップで `on_select(index, item)` |
| スクロール | 上下ドラッグ。1 px 単位、慣性なし |
| 端 | オーバースクロールしない（クランプ） |
| 選択表示 | 左に 3 px のアクセントバー、背景 `selected` |
| フォント | `body` |

- リストの矩形は円内。角丸 8 px。
- 項目は文字列のみ。アイコン付きリストは v0.2。
- ドラッグ開始から 8 px 未満はタップとして扱う。
- スクロールバーは表示しない（丸画面では邪魔）。必要なら右端に
  2 px のインジケータを出す（任意）。
- 項目の文字は幅で省略。2 行にはしない。
- `on_select` はタップ時のみ。ドラッグでは発火しない。

### 4.5 Icon

| 項目 | 仕様 |
|---|---|
| サイズ | 16 / 24 / 32 px |
| 形式 | 1bpp ビットマップ、埋め込み |
| 色 | 前景色で塗る（モノクロ） |
| 一覧 | battery, wifi, sd, clock, settings, back, play, stop, warning |
| 配置 | 左上基準。`size` は正方形 |

- アイコンの追加はビルド時に `ui/icons.rs` へ。実行時ロードは無い。
- 16 px アイコンは線を 1 px、24/32 は 2 px を基本とする。
- 不明な名前は `E009`。

### 4.6 Toast

| 項目 | 仕様 |
|---|---|
| 最大同時 | 3 |
| 幅 | 最大 152 px、テキストに合わせて縮む（最小 112） |
| 高さ | 32 px（1 行）/ 48 px（2 行） |
| 位置 | 下辺を y=200 に合わせ、中央。複数は上に 36 px ずつ積む |
| 表示時間 | 500〜5000 ms、既定 2000 ms |
| アニメーション | 無し（即時表示、即時消滅） |
| 入力 | P0 はタップを消費。P1 で下へ透過する |

- P0 の Toast は最前面のウィジェットとしてヒットテストに参加し、タップを
  消費する（下へ抜けない）。P1 で入力透過にする。
- トーストはシステム所有。スクリプトの `ui.toast` はキューに入れる。
- 同じテキストが 1 秒以内に再来したら、時間だけ延長する。
- 画面の円内に収まること。長いテキストは 2 行まで、それ以上は `...`。

### 4.7 Progress

| 項目 | 仕様 |
|---|---|
| 値 | 0〜100、クランプ |
| スタイル | `bar`（横棒）または `ring`（円弧）。P0 は `bar` のみ |
| バー高 | 8 px、幅は指定 |
| リング | 半径 90、太さ 10、開始 -90°、時計回り |
| 色 | `accent`、背景 `track` |
| ラベル | 無し。必要なら別の Label |

- リングは `Arc` を 1 コマンドで描く。0% と 100% の特別扱いに注意
  （0% は何も描かない、100% は `Circle` の stroke）。
- 値の変更は `ui.set_value(id, value)`。再レイアウトは不要。

## 5. レイアウト

### 5.1 モデル

以下は P1 の目標。P0 の `Screen::layout()` は全ウィジェットに同じ
`bounds` を渡すだけで、Stack/Center/Fill は無い。

```rust
pub enum Layout {
    Absolute,
    Stack { dir: Dir, gap: i16, padding: Insets },
    Center,
    Fill,
}
```

- `Absolute`: `rect` をそのまま使う。スクリプト API の既定。
- `Stack`: 子を縦（`Dir::Vertical`）または横に並べる。v0.1 は縦のみ。
- `Center`: 親の中央に置く。サイズは preferred size。
- `Fill`: 親いっぱい。`Insets` を引く。
- Flex、Grid、wrap、制約ソルバは無い。
- 親の `rect` は円制約を満たすこと。子は親の内側。
- `padding` は `top/right/bottom/left` の `i16`。
- `gap` は 0〜24。

### 5.2 測定

- Label / Button の幅はフォントの `text_width` で測る。
- List の高さは `min(items, 表示行) * 34`。
- Progress のバーは幅指定、リングは直径 180。
- 測定結果は `Size { w: i16, h: i16 }`。
- テキスト測定は `embedded-graphics` の `TextMetrics` を使う。
  フォントごとに 1 回だけ計算し、キャッシュする（最大 128 エントリ）。

### 5.3 円制約の適用

1. 親の `rect` を求める。
2. 子の希望サイズを求める。
3. 子の矩形が `R_LAYOUT` の円外に出るなら、幅を弦の長さまで縮める。
4. それでも高さが収まらないなら、子を置かない（`E005`）。
5. 縮めた結果、最小サイズを下回るなら配置エラー。

- 円判定は「矩形の四隅が円内」で行う。実際の描画は角丸でごまかさない。
- 画面全体の背景だけは円外も塗ってよい。

## 6. タッチ

### 6.1 ドライバ

- CHSC6X、I2C 400 kHz、7bit `0x2E`。
- INT は D7、active low。プルアップ。
- 読み取りは 6 bytes。v0.1 の想定:
  - `b[0] == 0x01` でタッチ中、`0x00` で離す。
  - `x = b[1]`、`y = b[2]`（0..239）。
  - `b[3..6]` は予約。
- **この形式は未検証**。実機でキャプチャし、違えばドライバを修正する。
  FT6236 の可能性もあるため、I2C スキャンで `0x2E` と `0x51` を確認する。
- ポーリングは 100 Hz（10 ms）。INT が来たら即時読み、加えて
  10 ms ごとに保険で読む。
- 同一座標の連続レポートは 1 つに間引く。
- 座標が 0..239 の外なら捨てる。

### 6.2 ジェスチャ

| ジェスチャ | 条件 |
|---|---|
| Tap | Down から Up まで < 250 ms、移動 < 8 px |
| Long press | Down から 600 ms 経過、移動 < 8 px |
| Drag | 移動 ≥ 8 px、Down から Up まで |
| Cancel | 画面外、I2C エラー、スクリプト停止 |

- マルチタッチは無い。2 本目の指は無視する。
- 長押しは 1 回だけ発火。離してもタップは発火しない。
- ドラッグ中は 30 Hz に間引いて `Drag` を送る。
- タッチのキャリブレーションは v0.1 では固定。P4 で 5 点校正を検討。

### 6.3 ヒットテスト

1. 点が `R_TOUCH` の円内か。外なら捨てる。
2. ウィジェットを `z` の降順（手前から）で走査する。
3. `visible` でないものは飛ばす。
4. `rect` を 4 px 拡張した領域に点が入るか（hit slop）。
5. 入ったらそのウィジェットをターゲットにする。
6. `enabled=false` ならイベントを消費し、親へは渡さない。
7. どのウィジェットにも当たらなければ、ルート（背景）へ。

- 押下時にターゲットを捕捉し、Up まで同じターゲットへ送る。
  指が外に出ても捕捉は維持する（ボタン側でキャンセル判定）。
- リストのドラッグはリストが捕捉する。項目のタップは Up 時に判定。
- P0 のトーストは最前面でヒットテストに参加し、タップを消費する。
  P1 で透過にする。
- ヒットテストは純粋関数としてホストでテストする。

## 7. イベントモデル

### 7.1 入力イベント

```rust
pub enum InputEvent {
    Down { x: i16, y: i16, t_ms: u32 },
    Move { x: i16, y: i16, t_ms: u32 },
    Up   { x: i16, y: i16, t_ms: u32 },
    Cancel,
}
```

### 7.2 UI イベント

```rust
pub enum UiEvent {
    Tap { id: WidgetId },
    LongPress { id: WidgetId },
    DragStart { id: WidgetId, x: i16, y: i16 },
    Drag { id: WidgetId, dx: i16, dy: i16 },
    DragEnd { id: WidgetId },
    Select { id: WidgetId, index: u16, item: String },
}
```

- UI タスクはウィジェットのコールバックを直接呼ばない。
  `script` タスクのイベントキュー（深さ 8）へ送る。
- スクリプトは `ui.on_tap` / `ui.on_long_press` で関数を登録する。
  未登録ならイベントは捨てる。
- リストの `on_select` は `Select` のみ。
- キューがあふれた場合、Tap は古いものを捨てる。LongPress と Select は
  捨てない（最大 8 件なので、あふれたらログ）。
- コールバックは再入しない。実行中に来たイベントは次に回す。
- スクリプト停止時は、その owner のイベントをすべて捨てる。

### 7.3 スクリプトからの UI 操作

- `ui.label` などの作成系は、UI タスクへコマンドを送り、ID の応答を
  最大 20 ms 待つ。タイムアウトは `E009`。
- `ui.set_*`、`ui.remove`、`ui.toast` は fire-and-forget。順序は保証する。
- `ui.clear` は作成系と同じ同期。以降の作成は clear の後。
- コマンドキューは深さ 32。あふれたら `E007`。
- UI タスクはフレーム先頭で最大 32 コマンドを適用する。1 フレームで
  処理しきれない場合は次フレームへ。スクリプトの同期呼び出しは
  最大 20 ms でタイムアウトする。

## 8. テーマと色

### 8.1 色の変換

```rust
pub const fn rgb565(r: u8, g: u8, b: u8) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}
```

- スクリプトの `0xRRGGBB` は同じ式で変換する。
- アルファは無い。`0xAARRGGBB` は `E003`。

### 8.2 デフォルト（dark）

| トークン | 値 | 用途 |
|---|---|---|
| `bg` | `#101216` | 画面背景 |
| `surface` | `#1C2027` | カード、ボタン |
| `surface_alt` | `#252B34` | 押下、選択 |
| `text` | `#F2F5F9` | 本文 |
| `muted` | `#8A93A3` | 補助、無効 |
| `accent` | `#4CC2FF` | 主アクセント |
| `accent_dim` | `#1E5A78` | 押下背景 |
| `success` | `#46D39A` | 成功、充電（将来） |
| `warning` | `#FFB020` | 警告 |
| `danger` | `#FF5C5C` | エラー、低電池 |
| `border` | `#2A303A` | 枠 |
| `track` | `#2A303A` | Progress の背景 |
| `selected` | `#20384A` | リスト選択 |

### 8.3 light

| トークン | 値 |
|---|---|
| `bg` | `#F5F7FA` |
| `surface` | `#FFFFFF` |
| `surface_alt` | `#E8EDF3` |
| `text` | `#12161C` |
| `muted` | `#5B6472` |
| `accent` | `#0067C0` |
| `accent_dim` | `#B9D9F5` |
| `success` | `#0E8A5F` |
| `warning` | `#A85B00` |
| `danger` | `#C62828` |
| `border` | `#D3DAE3` |
| `track` | `#D3DAE3` |
| `selected` | `#DCEBFA` |

### 8.4 コントラスト

- 本文 `text` on `bg` / `surface` は 4.5:1 以上。
- 補助 `muted` は 3:1 以上。本文には使わない。
- 色だけで意味を伝えない。エラーはアイコン + テキストも付ける。
- 赤緑の組み合わせを必須にしない。成功/失敗は形でも区別する。

## 9. フォント

### 9.1 方針

- **英語のみ**。ASCII `0x20..0x7E` を表示する。
- 日本語、中国語、韓国語、絵文字、結合文字はサポートしない。
- 非 ASCII は描画時に `?`（`0x3F`）へ置換し、警告を 1 回ログする。
  スクリプト側で弾かない（クラッシュより置換を優先）。
- フォントはコンパイル時に埋め込む。実行時ロードは無い。
- アンチエイリアス、サブピクセル、カーニングは無い。

### 9.2 フォントセット

> **P0 status:** `DrawCommand::Text` carries only a `size` scale factor.
> Font selection, `MonoFont`, metrics and line height below are P1.

| 名前 | 元 | サイズ | 行高 | 用途 |
|---|---|---|---:|---:|---|
| `small` | `FONT_6X10` | 6x10 | 12 | ステータス、補助 |
| `body` | `FONT_9X15` | 9x15 | 18 | 本文、リスト、ボタン |
| `title` | `FONT_10X20` | 10x20 | 24 | タイトル、大きな数値 |

- `embedded-graphics` の `MonoFont` を使う。フォントデータは
  `&'static MonoFont<'static>`。
- 数値は等幅。時計表示に向く。
- 1 行の最大文字数（`body`、幅 224）: 24 文字。
- テキストの最大幅は 224 px。それを超える行は `...` で省略する。
- 行間は `line_height`。2 行ラベルの高さは `2 * line_height`。
- フォントの追加はビルド時に固定。`docs/spec/ui.md` の表を更新する。

### 9.3 文字列の制約

- Label: 256 bytes、2 行。
- Button: 64 bytes、1 行。
- List item: 64 bytes、1 行。
- Toast: 128 bytes、2 行。
- ステータス: 32 bytes、1 行。
- 文字列は UTF-8 として検証しない。ASCII 以外は置換。

## 10. フレームループ

### 10.1 疑似コード

```rust
loop {
    let frame_start = now_us();

    // 1. 入力（10 ms 周期 + INT）
    let events = input.poll();
    for ev in events { dispatch(ev); }          // <= 1 ms

    // 2. スクリプトからの UI コマンド
    apply_ui_commands(MAX_CMDS_PER_FRAME);      // <= 1 ms

    // 3. レイアウト（dirty のとき）
    if dirty_layout { layout(); }               // <= 2 ms

    // 4. 表示リスト
    let list = build_display_list();            // <= 2 ms

    // 5. ラスタライズ
    rasterize(&list, &mut fb);                  // <= 8 ms

    // 6. 転送
    display.transfer_dma(&fb)?;                 // <= 12 ms

    // 7. 統計
    publish_frame_stats(now_us() - frame_start);
    sleep_until(frame_start + 33_333);
}
```

- 目標 30 fps（33.333 ms）。
- 描画と DMA は同じフレームバッファを共有するため、並行できない。
  ラスタライズ完了後に DMA を開始し、完了を待ってから次フレームへ。
- フレームを落とした場合、途中まで描いたフレームは転送しない。
  最後に正常転送したフレームを保持する。
- 3 フレーム連続で 33.3 ms を超えたら、目標を 20 fps に落とし、
  ログに `ui.fps=20 reason=overrun` を出す。復帰は手動（`ui fps 30`）。
- `ui.request_frame()` は dirty フラグを立てる。連続呼び出しは 1 回に
  まとめる。スクリプトのタイマーで毎秒更新するだけでよい。

### 10.2 タスク間

- `ui` タスクは core 1、優先度 5。SPI DMA の完了を待つ間は
  FreeRTOS の通知でブロックする（ビジーループしない）。
- `script` タスクは core 0。UI コマンドの応答待ちで 20 ms 以上
  ブロックしない。タイムアウトしたら `E009`。
- `input` タスクは core 1、優先度 7。I2C 読み取りは 1 回 < 2 ms。
- `usb` タスクが MSC で SD を使っている間、LCD と SD の SPI バスは
  ロックで直列化する。UI のフレーム転送は 12 ms バスを占有するため、
  MSC のレイテンシが増える。MSC 有効時は UI を 10 fps に落とす
  （[`usb.md`](usb.md)）。

## 11. 性能予算

### 11.1 フレーム（30 fps、80 MHz SPI）

| 工程 | 予算 | 備考 |
|---|---:|---|
| 入力 + イベント配送 | 1 ms | I2C 込み |
| UI コマンド適用 | 1 ms | 最大 32 件 |
| レイアウト | 2 ms | dirty 時のみ |
| 表示リスト構築 | 2 ms | 512 コマンド |
| ラスタライズ | 8 ms | 57,600 px、単純図形 |
| SPI DMA 転送 | 12 ms | 115,200 bytes @ 80 MHz |
| 合計 | 26 ms | 33.3 ms に対して 7.3 ms 余裕 |

- 実測は `ui stats` で p50 / p95 / max を出す。
- 受入は p95 ≤ 28 ms、max ≤ 33 ms。超過時は 20 fps に落とす。
- ラスタライズが 8 ms を超える場合:
  - 背景の全面塗りを減らす（前フレームと同じなら省略）。
  - テキストの再描画をキャッシュする（v0.2）。
  - それでも駄目なら 20 fps。
- SPI が 80 MHz で不安定な場合:
  - 40 MHz に落とす。転送は 23 ms、合計 ~37 ms で 20 fps。
  - 受入基準を 20 fps に変更し、理由を記録する。
- 12 ms は「純粋なバイト転送」の時間。CS/DC の切り替え、コマンド送信、
  DMA セットアップで +0.5 ms を見込む。

### 11.2 起動

| 工程 | 予算 |
|---|---:|
| パネル初期化シーケンス | 80 ms |
| 最初の全面描画 | 20 ms |
| バックライトフェードイン | 200 ms |
| ランチャー表示まで | 2.5 s |

### 11.3 CPU

- 240 MHz、core 1 を UI に専念。
- ラスタライズは 1 px あたり ~30 ns を目標（8 ms / 57,600 px = 139 ns/px）。
  単純な fill はもっと速い。テキストと角丸が重い。
- `embedded-graphics` の `fill_solid` は領域ごとに呼ぶ。1 px ずつ
  `draw_pixel` しない。
- 表示リストの command ごとにクリップを設定し、画面外を早期に捨てる。

## 12. メモリ予算

| 項目 | サイズ | 配置 |
|---|---:|---|
| フレームバッファ | 115,200 B | 内部 SRAM（DMA） |
| 表示リスト（512 x 32 B） | 16,384 B | 内部 SRAM |
| ウィジェットプール（64 x 128 B） | 8,192 B | 内部 SRAM |
| テキストアリーナ | 8,192 B | 内部 SRAM |
| フォント + テーマ + アイコン | ~8,000 B | flash（実行時は参照） |
| レイアウト作業領域 | 4,096 B | スタック/内部 |
| UI 合計 | ~160 KiB | 内部 SRAM |
| スクリプトヒープ | 128 KiB | PSRAM |
| スクリプトコード | 128 KiB | PSRAM |

- ESP32-S3 の内部 SRAM は 512 KiB。ESP-IDF、WiFi/BLE、USB、ログで
  250 KiB 程度を使う想定。UI 160 KiB + 余裕 64 KiB でぎりぎり。
- WiFi/BLE 有効時にフレームバッファが確保できない場合は、ストライプ
  フォールバック（15 KiB）に切り替える。起動時に
  `heap_caps_get_largest_free_block(MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL)`
  を確認する。
- スクリプトのコードとヒープは PSRAM。PSRAM アクセスは遅いが、
  スクリプトは 30 fps の描画パスにいない。
- 1 フレーム中のヒープ確保は禁止。表示リスト、テキスト、コマンドは
  固定容量。`Vec` の再確保を検出するテストをホストで置く。

## 13. テストと受入

### 13.1 ホストテスト

- `geometry`: 円判定、弦の幅、矩形のクリップ。
- `layout`: Absolute / Stack / Center / Fill のゴールデン。
- `display_list`: 6 ウィジェットのコマンド列ゴールデン。
- `hit_test`: 重なり、hit slop、無効ウィジェット、円外。
- `theme`: コントラスト比の計算（テスト用に sRGB 輝度を実装）。
- ラスタライザはモック `DrawTarget` に描き、ピクセルハッシュを比較。
  実フォントのビットマップはホストでも同じ `embedded-graphics` を使う。

### 13.2 実機テスト

- 30 fps が 10 分間維持される（`ui stats` の p95）。
- タップ 1,000 回で取りこぼし < 0.5%、位置誤差 ≤ 4 px。
- 円の縁 8 px 以内をタップしても、意図しないウィジェットが反応しない。
- 画面の四隅に文字が描かれない（スクリーンショット検査）。
- バックライト 0/30/80/100 でちらつきがない。
- 1 時間の連続描画でメモリが増えない。
- 低温/高温（0℃ / 40℃）でタッチが固まらない（可能なら）。

### 13.3 受入基準

| 項目 | 基準 |
|---|---|
| fps | 30 fps、p95 frame ≤ 28 ms |
| タッチ | 誤差 ≤ 4 px、取りこぼし < 0.5% |
| セーフエリア | 操作要素が `R_LAYOUT` 内 |
| フォント | ASCII のみ。非 ASCII は `?` |
| メモリ | フレーム中にヒープ確保 0 |
| フォールバック | フレームバッファ確保失敗で 20 fps 動作 |

## 14. 非目標と未検証

### 14.1 非目標（v0.1）

- 画像、動画、アイコン以外のビットマップ。
- フォントの動的ロード、日本語、絵文字。
- アンチエイリアス、アルファ合成、ぼかし、影。
- 60 fps、可変リフレッシュレート。
- マルチタッチ、ピンチ、スワイプ（リストのドラッグ以外）。
- ウィジェットのアニメーション（押下色の即時変更を除く）。
- 画面回転、複数画面サイズ。
- テキスト入力（ソフトキーボード）。v0.1 の設定は選択式のみ。

### 14.2 未検証

- 80 MHz SPI の安定性（基板、配線、DMA）。
- CHSC6X のレポート形式と座標範囲。
- 内部 SRAM に 115 KiB の DMA バッファを確保できるか（WiFi 有効時）。
- `embedded-graphics` のラスタライズが 8 ms に収まるか。
- 丸画面の端でのタッチ精度。
- バックライト PWM の周波数とちらつき（目標 5 kHz 以上）。
- GC9A01 の色反転/オフセットの個体差。

これらは P1/P2 で実測し、結果をこの文書に追記する。目標を満たさない場合は、
数値を下げるのではなく、フォールバック（40 MHz、20 fps、ストライプ）を
明記した上で受入基準を更新する。
