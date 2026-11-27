# Berry-Sub v0.1 言語仕様

- Status: Draft 0.1
- Date: 2026-11-27
- 実装: `host/crates/berry-sub`（Rust、クリーンルーム）
- 参照: Berry 1.1 の公開言語仕様。**Berry の C ソースは使わない。**

Berry-Sub は Berry の**サブセット**である。v0.1 の正は
`host/crates/berry-sub` の実装と `tests/language.rs` であり、この文書は
その振る舞いを固定する。P0 で未実装の機能は「P1」と明記する。
受け付けない構文は、黙って無視せず `E002` で拒否する。

## 1. 設計方針

- 小さく、決定的で、資源上限が明確なこと。
- パースと実行がホストでテストできること。
- UI とファイルのネイティブ API を、権限チェック付きで公開すること。
- クラス、例外、動的 import を持たない。これらは v0.2 以降の検討対象。
- 1 app = 1 スクリプトインスタンス。v0.1 で同時に走るスクリプトは 1 本だけ。

### 1.1 P0 実装状況

| 領域 | P0 で動く | P1 で追加 |
|---|---|---|
| 字句 | `#` / `#- -#` コメント、10 進 int/real、`"..."` 文字列 | `\xNN` / `\uXXXX`、シングルクォート |
| 文 | `var`, 代入, `if/elif/else`, `while`, `for`, `break`, `continue`, `return`, `def` | `;` 区切り、`do`、`class` |
| 式 | `+ - * / %`, 比較, `&& \|\| !`, 添字, メンバ, 呼び出し | `..`, ビット演算, `?:`, スライス |
| コレクション | list、string キーの map、`for` 反復 | map の非文字列キー、挿入順反復 |
| 関数 | トップレベル/ネスト `def`、クロージャ、再帰 | 無名関数、デフォルト引数 |
| ネイティブ | `ui`（7 関数）、`sys`（3）、`fs`（4）、`time.now` | `json`、`time.format`、`ui.set_*` |
| 制限 | 命令数、呼び出し深さ、文字列長、コレクション長、出力行数 | 実時間 watchdog、ヒープ上限 |

この表の「P0 で動く」が v0.1 の実装済み範囲。以下の本文で
「P1」と書かれたものは、P0 では `E002` または `E009` になる。

## 2. 字句

### 2.1 ソース

- UTF-8。改行は LF / CRLF の両方。
- 1 ファイル最大 32 KiB（ファームウェア側のロード上限）。
- BOM は**許可しない**（P0）。BOM は `E001`。
- NUL (`0x00`) を含むソースは `E001`。
- 識別子は ASCII のみ。文字列リテラルには UTF-8 を書ける。

### 2.2 コメント

```berry
# 行コメント
var x = 1  # 行末まで

#- ブロックコメント
   複数行。ネストしない。
-#
```

- `#` から行末まで。
- `#-` から `-#` まで。ネストは禁止。終端がない場合は `E001`。

### 2.3 識別子と予約語

- 識別子: `[A-Za-z_][A-Za-z0-9_]*`、大文字小文字を区別する。
- P0 は長さ上限を設けない（ソース上限で制限される）。P1 で 64 bytes に制限する。
- 予約語（予約であり、変数名に使えない）:

```
as  break  class  continue  def  do  elif  else  end  except
false  for  if  import  nil  raise  return  static  true  try
var  while
```

- P0 が**構文として実装する**のは
  `break continue def elif else end false for if nil return true var while`。
- `as class do except import raise static try` は予約だけして `E002`
  （"reserved but not supported in Berry-Sub v0.1"）を返す。P0 の
  パーサはこれらを汎用の構文エラーにするが、意味は同じ。
- `self`, `super` は予約しない（クラスが無いため）。v0.1 のスクリプトでは
  使わないことを推奨する。

### 2.4 リテラル

#### 整数

```
0
42
-7
9223372036854775807
```

- 10 進のみ。`0x` 16 進、`0b`、`0o`、アンダースコア区切りは**未対応**（`E001`）。
- 値は **64-bit signed**（`i64`）。範囲外は `E001`。
- 演算のオーバーフローは `E006`（ラップしない）。

#### 実数

```
3.14
0.5
1e3
2.5e-2
```

- `f64`。小数点の後ろに数字が必要（`1.` は `E001`）。
- `.5` は許可しない（`0.5` と書く）。
- `NaN` / `Inf` のリテラルは無い。0 除算は `E006` で、`Inf` を返さない。
- 16 進浮動小数点は未対応。

#### 文字列

```berry
"hello"
"line\n"
"quote: \""
```

- **ダブルクォートのみ**。シングルクォートは P1（P0 では `E001`）。
- エスケープ: `\n \t \r \0 \\ \" \'`。
  - それ以外（`\x`, `\u`, `\a`, `\b`, `\f`, `\v`, 8 進）は `E001`。
- 文字列は UTF-8 の **char 列**として扱う。インデックスと `size()` は
  Unicode スカラ単位。バイト単位ではない。
- 最大 64 KiB（実行時）。リテラル自体はソース 32 KiB で制限される。
- 隣接する文字列リテラルの自動連結は**未対応**（`E002`）。
- 三重クォート、raw 文字列、補間は無い。
- 文字列は不変。`s[i] = ...` は `E003`。

#### リスト

```berry
[]
[1, 2, 3]
[1, "two", nil, [3]]
```

- 要素は任意の値。最大 4096 要素（リテラル時点）。
- 末尾カンマ可。
- リストは可変。`l[0] = 1` は許可。
- `+` はリスト連結。`[1] + [2] == [1, 2]`（P0 実装済み）。
- `*` による繰り返しは**未対応**（`E003`）。

#### マップ

```berry
{}
{"a": 1, "b": 2}
{count: 0, name: "demo"}
```

- キーは **string のみ**。リテラルでは `"key"` または識別子 `key`
  （`"key"` の糖衣）を書ける。int キーは `E002`。
- 値は任意。最大 4096 エントリ。
- 末尾カンマ可。
- キーの重複は後勝ち。
- マップは可変。`m["k"] = v`、`m.k = v`（string キーの糖衣）。
- 反復順は **キーの昇順**（`BTreeMap`）。挿入順ではない。
- 無いキーの読み取りは `E005`（`nil` を返さない）。
- `m["k"] = nil` はキーを削除せず、値 `nil` を挿入する。

#### 真偽値と nil

```
true
false
nil
```

### 2.5 区切り

- 文の区切りは改行のみ。セミコロン `;` は**未対応**（`E001`）。
- 括弧 `()`, `[]`, `{}` の内側の改行は自由。
- カンマの後の改行は自由。

## 3. 型

| 型名（`type()` の戻り） | 説明 | 可変 |
|---|---|---|
| `"nil"` | 値が無い。`nil` だけ。 | — |
| `"bool"` | `true` / `false`。 | — |
| `"int"` | 64-bit signed（`i64`）。 | — |
| `"real"` | IEEE-754 `f64`。 | — |
| `"string"` | 不変の UTF-8 文字列。 | 不変 |
| `"list"` | 順序付きの異種リスト。 | 可変 |
| `"map"` | string キーの辞書。 | 可変 |
| `"function"` | ユーザー関数（クロージャ）。 | — |
| `"native"` | ネイティブ関数。 | — |

- ネイティブモジュール（`ui`, `sys`, `fs`, `time`）は **map** として
  実装されている。`type(ui) == "map"`。専用の `"module"` 型は無い。
- クラス、インスタンス型は無い。
- 真偽値化: `false` と `nil` だけが偽。`0`、`0.0`、`""`、`[]`、`{}` は真。

### 3.1 整数

- 64-bit signed、two's complement。
- 加減乗と単項マイナスは**チェック付き**。オーバーフローは `E006`。
- 除算は 0 方向へ切り捨て。`-7 / 2 == -3`。
- `%` は Rust の `%` と同じ（被除数の符号に従う）。`-7 % 2 == -1`。
- 0 除算は `E006`。
- シフト、ビット演算は**未対応**（`E002`）。
- 比較は数学的な順序。int と real の混在は real に昇格して比較。

### 3.2 実数

- `f64`。`int` と混在した算術は `real` に昇格する。
- `int / int` は int（切り捨て）。`int / real`、`real / int` は real。
- 0.0 除算は `E006`。
- `NaN` は比較で順序が付かず `E006`（"comparison is not ordered"）。
- `str(real)` は整数値なら `"1.0"` のように小数点以下 1 桁を付ける。
  それ以外は Rust の `Display`（最短表現）。
- `NaN` / `Inf` は `json` では扱わない（P1）。

### 3.3 文字列

- インデックスは 0 始まり、負は末尾から。`s[0]` は先頭 1 文字。
- `s[i]` は 1 文字の string を返す。範囲外は `E005`。
- スライス（`s[1..3]`）は**未対応**（`E002`）。
- `+` は文字列連結。`"a" + "b"`。
- `*` による繰り返しは**未対応**（`E003`）。
- 比較 `< <= > >=` は char 列の辞書順。
- `==` は内容の一致。
- `size(s)` は char 数。`s[0]` と `size(s)` は同じ単位。

### 3.4 リスト

- 0 始まり、負は末尾から。`l[-1]` は末尾。
- 範囲外の読み書きは `E005`。
- スライスは**未対応**（`E002`）。
- `+` はリスト連結（新しいリスト）。要素数上限を超えると `E007`。
- `*` は**未対応**（`E003`）。
- 比較 `< <= > >=` は未対応（`E003`）。
- `==` / `!=` は **同一オブジェクト**（`Rc::ptr_eq`）のときだけ true。
  内容比較はしない。
- リストの内容を比較したい場合は、要素ごとに比較する。

### 3.5 マップ

- キーは string のみ。それ以外をキーにすると `E003`。
- `m[k]` は無いキーなら `E005`。`m.k` も同じ。
- `m[k] = v` は挿入/更新。`m.k = v` も同じ。
- キーの列挙順は**昇順**。`for k : m` はキーを昇順で返す。
- `==` / `!=` は同一オブジェクトのときだけ true。内容比較はしない。
- `size(m)` はエントリ数。

### 3.6 関数

- 第一級。変数に入れ、引数に渡し、戻り値にできる。
- ユーザー関数はクロージャ。定義時の環境を `Rc<RefCell<Env>>` で捕まえる。
- ネイティブ関数も値。`type()` は `"native"`。
- 関数同士の `==` は同一オブジェクトのときだけ true。
- 引数の数が合わないと `E010`。

## 4. 文

### 4.1 文法（EBNF）

```
program      := statement* EOF
statement    := var_stmt | assign_stmt | if_stmt | while_stmt | for_stmt
              | break_stmt | continue_stmt | return_stmt | def_stmt
              | expr_stmt

var_stmt     := 'var' IDENT '=' expression
assign_stmt  := lvalue assign_op expression
assign_op    := '=' | '+=' | '-=' | '*=' | '/=' | '%='
lvalue       := IDENT | postfix '[' expression ']' | postfix '.' IDENT

if_stmt      := 'if' expression block ('elif' expression block)* ('else' block)? 'end'
while_stmt   := 'while' expression block 'end'
for_stmt     := 'for' IDENT ':' expression block 'end'
block        := statement*
break_stmt   := 'break'
continue_stmt:= 'continue'
return_stmt  := 'return' expression?
def_stmt     := 'def' IDENT '(' param_list? ')' block 'end'
param_list   := IDENT (',' IDENT)*

expr_stmt    := expression
```

- `var` の初期化子は**必須**。`var x` は `E002`。
- `def` の引数は可変長。P1 で 8 個に制限する。
- `return` の式は省略可（`nil` を返す）。
- `break` / `continue` は最も内側のループに作用する。ループ外は `E005`。
- `def` は実行されたときに現在のスコープへ束縛する。ホイスティングは無い。
  - ただし関数自身の名前は、本体の実行中に見える（再帰用）。
- トップレベルの `return` はスクリプトを正常終了する。戻り値は
  `Runtime::run` の `RunReport.value` に入る。
- 式文は評価して結果を捨てる。
- `do ... end`、`class`、`try`、`import` は `E002`。

### 4.1.1 `for` の反復対象

| 値 | 反復するもの |
|---|---|
| list | 各要素（先頭から） |
| map | キー（昇順） |
| string | 各 char（1 文字の string） |
| それ以外 | `E003`（"cannot iterate over ..."） |

```berry
for x : [1, 2, 3]
  print(x)
end

for k : {"b": 2, "a": 1}
  print(k)          # a, b の順
end

for i : range(3)
  print(i)          # 0, 1, 2
end
```

- `range(n)` は `[0, ..., n-1]` の list を返す。`..` 演算子は無い。
- 反復回数の上限はコレクション長の上限（4096）で決まる。
- `break` / `continue` は最も内側の `for` / `while` に作用する。

### 4.2 スコープ

- グローバルスコープ（スクリプト全体）とブロックスコープ。
- `if` / `elif` / `else` / `while` / `for` の本体はブロック。
- `var` は現在のブロックに束縛する。
- 同じブロック内での同名 `var` の再宣言は P0 では許容（後の定義が勝つ）。
  P1 で `E011` にする。
- 内側のブロックでは外側の変数をシャドーイングできる。
- 未定義名への代入は `E004`（暗黙のグローバルを作らない）。
- `for` の反復変数はループ本体のスコープ。ループを抜けると見えない。
- P0 のクロージャはループ変数のセルを共有する。P1 で反復ごとの
  新しいセルにする（Berry との差分として記録）。

### 4.3 クロージャ

```berry
def make_counter()
  var n = 0
  def inc()
    n += 1
    return n
  end
  return inc
end

var c = make_counter()
print(c())   # 1
print(c())   # 2
```

- 外側のローカル変数を参照で捕まえる（upvalue）。
- 捕まえた変数は、外側の関数が戻った後も `Rc` で生存する。
- 同じ変数を複数のクロージャが共有する。変更は互いに見える。
- 循環参照は P0 では回収されない（`Rc` のみ）。P1 で GC を入れる。
  スクリプトの停止時に VM ごと破棄して回収する。

## 5. 式

### 5.1 優先順位（低い → 高い）

| レベル | 演算子 | 結合 | 備考 |
|---:|---|---|---|
| 1 | `\|\|` | 左 | 短絡。最後に評価した値を返す |
| 2 | `&&` | 左 | 短絡。最後に評価した値を返す |
| 3 | `== !=` | 左 | |
| 4 | `< <= > >=` | 左 | |
| 5 | `+ -` | 左 | 加算、文字列/リスト連結、減算 |
| 6 | `* / %` | 左 | 乗算、除算、剰余 |
| 7 | 単項 `- !` | 右 | 符号反転、論理 NOT |
| 8 | `()` `[]` `.` | 左 | 呼び出し、添字、メンバ |

- `&&` と `||` は bool を返さない。最後に評価した値を返す。
  ```berry
  var x = 0 || "fallback"   # 0 は真なので 0
  var y = nil || "fallback" # "fallback"
  var z = "ok" && 42        # 42
  ```
- `!` は真偽値化して bool を返す。
- `-` は int/real のみ。
- `?:`、`..`、ビット演算、`~`、`++` / `--` は**未対応**（`E002`）。
- `&&` / `||` は短絡する。右辺は必要になるまで評価しない。

### 5.2 呼び出し

```berry
f()
f(1)
f(1, "two", [3])
```

- 関数でない値を呼ぶと `E003`。
- 引数の数が合わないと `E010`。
- ネイティブ関数の引数型が違うと `E003`。エラーメッセージに
  関数名と期待型を含める。
- メソッド呼び出し（`obj.method()`）は、モジュール（`ui.label(...)`）と
  map の関数値（`m.fn()`）だけ許可する。クラスは無い。

### 5.3 添字とメンバ

```berry
var a = [10, 20, 30]
a[0]        # 10
a[-1]       # 30

var s = "hello"
s[1]        # "e"
s[-1]       # "o"

var m = {"x": 1}
m["x"]      # 1
m.x         # 1
```

- 添字は int のみ。real は `E003`。
- スライスは無い。`a[0:2]` も `a[0..2]` も `E002`。
- 範囲外は `E005`。
- map の無いキーは `E005`。
- 文字列の添字は 1 文字の string。

### 5.4 代入

```berry
x = 1
x += 2
a[0] = 3
m["k"] = 4
m.k = 5
```

- 代入は式ではなく文。`var y = (x = 1)` は `E002`。
- 複合代入は `+= -= *= /= %=` のみ。`&=`、`|=`、`^=`、`<<=`、`>>=` は無い。
- 複合代入は読み → 演算 → 書きの順。`a[i()] += 1` の `i()` は 1 回だけ。
- `++` / `--`、`:=` は無い。

## 6. 組み込み関数

以下はグローバル。すべて P0 実装済み。

| 関数 | シグネチャ | 説明 |
|---|---|---|
| `print` | `print(...any) -> nil` | 引数を空白区切りで出力バッファへ |
| `str` | `str(v: any) -> string` | 文字列化 |
| `int` | `int(v: any) -> int` | real は 0 方向切り捨て、bool は 0/1、string は 10 進パース |
| `real` | `real(v: any) -> real` | int/bool/string から変換 |
| `bool` | `bool(v: any) -> bool` | 真偽値化 |
| `type` | `type(v: any) -> string` | 型名 |
| `size` | `size(v: string\|list\|map) -> int` | string は char 数、list/map は要素数 |
| `range` | `range(n: int) -> list` | `[0, 1, ..., n-1]`。`n < 0` は `E003` |
| `assert` | `assert(cond: any, msg: string?) -> nil` | 偽なら `E005` |

- `print` は出力バッファに 1 行積む。ファームウェアではログへ流す。
- `str(list)` は `[a, b]`、`str(map)` は `{k: v}`。ネストは再帰。
- `str(real)` は整数値なら `"1.0"`、それ以外は最短表現。
- `int("0x10")` は **失敗**（`E003`）。10 進のみ。
- `size` は P0 の名前。`len` は**未対応**（`E004`）。
- `range(n)` は list を返す。`for i : range(5)` は 0..4 の 5 回。
- `assert` はテスト用。失敗は `E005`。

## 7. ネイティブモジュール

モジュールは読み取り専用のグローバル。再代入は P0 では可能だが、
P1 で `E011` にする。関数はすべて同期呼び出しで、失敗は例外ではなく
`E00x` の実行時エラー。

### 7.1 P0 で実装済みの関数

| モジュール | 関数 | 備考 |
|---|---|---|
| `ui` | `title(text)`, `label(text)`, `button(label, callback)`, `list(items)`, `toast(message, ttl_seconds)`, `progress(0..100)`, `clear()` | 座標・ID は P1 |
| `sys` | `log(...)`, `millis()`, `version()` | |
| `fs` | `read(path)`, `write(path, data)`, `exists(path)`, `list(path)` | 絶対パス、権限 `fs:app` / `fs:shared` |
| `time` | `now()` | UTC epoch 秒 |
| `json` | なし | P1 |

- `ui.progress` は 0..100 にクランプ。
- `ui.toast` の TTL は 0..3600 秒にクランプ。既定 3 秒。
- `fs` のパスは `/apps/<id>/...` の絶対パス。`..` と `\` は `E008`。
  P0 の runtime は絶対パスと `..` / `\` を検査し、実ストレージの
  `FsBridge` が app ルートを強制する。P0 は `tmp + rename` やクォータを
  実装していない。P1。

### 7.2 目標 API（P1）

以下は v0.1 の目標契約。P0 では未実装の関数を呼ぶと、モジュールの
メンバーが無いため `E005`（"key not found"）になる。P1 で
`E009 not implemented` を返すようにする。
座標は画面左上原点、x 右、y 下、単位はピクセル。画面は 240x240。

```berry
ui.clear() -> nil
ui.label(text: string, x: int, y: int, opts: map?) -> int
ui.button(text: string, x: int, y: int, w: int, h: int, on_tap: function, opts: map?) -> int
ui.list(items: list, x: int, y: int, w: int, h: int, on_select: function, opts: map?) -> int
ui.icon(name: string, x: int, y: int, size: int) -> int
ui.progress(value: int, x: int, y: int, w: int, opts: map?) -> int
ui.toast(text: string, duration_ms: int?) -> nil
ui.set_text(id: int, text: string) -> nil
ui.set_value(id: int, value: int) -> nil
ui.set_visible(id: int, visible: bool) -> nil
ui.set_enabled(id: int, enabled: bool) -> nil
ui.remove(id: int) -> nil
ui.on_tap(id: int, fn: function) -> nil
ui.on_long_press(id: int, fn: function) -> nil
ui.request_frame() -> nil
ui.theme(name: string) -> nil
ui.set_status(text: string) -> nil
ui.width() -> int
ui.height() -> int

sys.print(...any) -> nil
sys.log(level: string, msg: string) -> nil
sys.millis() -> int
sys.uptime() -> int
sys.epoch() -> int
sys.battery() -> map
sys.version() -> string
sys.lang_version() -> string
sys.app_id() -> string
sys.free_heap() -> int
sys.free_psram() -> int
sys.yield() -> nil
sys.reset() -> nil
sys.safe_mode() -> nil
sys.set_timer(ms: int, fn: function) -> int
sys.cancel_timer(id: int) -> bool

fs.read(path: string) -> string
fs.write(path: string, data: string) -> nil
fs.append(path: string, data: string) -> nil
fs.exists(path: string) -> bool
fs.list(path: string) -> list
fs.remove(path: string) -> nil
fs.mkdir(path: string) -> nil
fs.rename(from: string, to: string) -> nil
fs.size(path: string) -> int
fs.df() -> map

time.now() -> int
time.millis() -> int
time.uptime() -> int
time.format(epoch: int, fmt: string) -> string
time.parse(text: string, fmt: string) -> int
time.weekday(epoch: int) -> int
time.set(epoch: int) -> nil
time.after(ms: int, fn: function) -> int
time.cancel(id: int) -> bool

json.encode(value: any) -> string
json.decode(text: string) -> any
```

- P1 の `ui` の `id` は 1〜64。スクリプトごとに最大 64 ウィジェット。
- P1 の `opts` キー: `align`, `color`, `bg`, `font`, `style`, `max_lines`。
  未知のキーは `E003`。
- P1 の `fs` は app のデータディレクトリからの相対パスに変更する。
  P0 の絶対パス `/apps/<id>/...` は移行期間として受理する。
- P1 の `json` はネスト深さ 16、入出力 16 KiB。map のキーは string のみ。
- P1 の `sys.reset` / `sys.safe_mode` は権限 `power`（または
  `sys:control` を追加）を要求する。

### 7.3 コールバック

- P1 の `on_tap(widget_id: int)`、`on_long_press(widget_id: int)`、
  `on_select(index: int, item: string)`、タイマー `fn()`。
- コールバックは再入しない。実行中に届いたイベントは最大 8 件キューし、
  あふれたタップは捨てる。
- コールバックのエラーは app を停止し、ランチャーへ戻す。

## 8. 資源制限

P0 のデフォルト値（`Vm::new()`）:

| 資源 | P0 既定 | 変更 API | 超過時 |
|---|---:|---|---|
| VM 命令 / `eval_source` | 1,000,000 | `set_max_operations` | `E007` |
| 呼び出し深さ | 64 | `set_max_call_depth` | `E007` |
| 文字列 1 個 | 64 KiB | `set_max_string_len` | `E007` |
| リスト/マップ 1 個 | 4096 | `set_max_collection_len` | `E007` |
| 出力行 | 256 | `set_max_output_lines` | 古い行を捨てる |
| ソース | 32 KiB | ファームウェア側 | ロード失敗 `E007` |

P1 のファームウェア目標:

| 資源 | 目標 | 備考 |
|---|---:|---|
| VM 命令 / コールバック | 100,000 | UI の 1 フレームを守る |
| VM 命令 / ロード | 2,000,000 | |
| 実行時ヒープ | 128 KiB | PSRAM |
| コンパイル済みコード | 128 KiB | PSRAM |
| ウィジェット | 64 | |
| タイマー | 8 | |
| 実時間 / コールバック | 50 ms 目標、100 ms 強制 | |
| ログ出力 / コールバック | 4 KiB | |

- P0 はホスト実行なので実時間 watchdog を持たない。P1 で VM の
  命令境界に `check_budget()` を入れる。
- P0 は `Rc` のみで循環 GC を持たない。app 停止時に VM を破棄する。
- 制限値は `system.json` の `script` で変更できるが、ハード上限
  （ヒープ 512 KiB、命令 1,000,000）を超えない。

## 9. エラー

### 9.1 形式

P0 の `Error` は `message`, `line`, `column` を持つ。

```
clock.be:12:5: runtime error: type mismatch: expected int, got string
```

- ファイル名は `Runtime::run_file` のときだけ付く。`run(source)` では
  行・列のみ。
- 行（1 始まり）、列（1 始まり、Unicode スカラ単位、タブは 1）。
- コードは `E00x` を仕様上の分類として付ける。P0 の文字列は
  `lex error:` / `parse error:` / `runtime error:` / `limit exceeded:` で始まる。
- スタックトレースは P0 では持たない。P1 で最大 8 フレーム。
- UI には短いメッセージ（コード + 1 行）をトーストし、詳細はログへ。

### 9.2 コード

| コード | 意味 | P0 の例 |
|---|---|---|
| `E001` | 字句エラー | 未終端文字列、不正エスケープ、不正数値 |
| `E002` | 構文エラー / 未対応構文 | `class`, `..`, 式としての代入 |
| `E003` | 型エラー | int に string を加算、map の非 string キー |
| `E004` | 未定義名 | 未宣言変数、`len` |
| `E005` | 添字 / キー / ループ外制御 | 範囲外、無いキー、ループ外 `break` |
| `E006` | 算術エラー | 0 除算、整数オーバーフロー、NaN 比較 |
| `E007` | 資源制限 | 無限ループ、文字列/コレクション超過 |
| `E008` | 権限 / パス違反 | `fs` の `..`、権限なし `fs` |
| `E009` | ネイティブ / I/O エラー | ファイル無し、未実装の P1 関数 |
| `E010` | 引数数エラー | `f(1, 2)` に 1 引数関数 |
| `E011` | 不変 / 再宣言 | モジュール再代入（P1） |
| `E012` | 内部エラー | VM のバグ |

### 9.3 失敗時の扱い

- ロード時のエラー: app を起動しない。ランチャーに戻し、トーストとログ。
- コールバック中のエラー: そのコールバックを中断し、app を停止する。
  crash counter を加算。3 回/60 秒で自動起動を止める。
- タイマー中のエラー: タイマーを解除し、app を停止する。
- `sys.reset` / `sys.safe_mode` は P1。エラーではなく正常終了として扱う。
- VM の内部エラー `E012` は app を停止し、ログにスタックと命令位置を残す。

## 10. v0.1 の非目標

以下は**明示的に実装しない**。構文として出てきたら `E002`、API として
呼ばれたら P0 では `E005`（未定義メンバー）、P1 では `E009` で拒否する。

- クラス、継承、メソッド、`self`、`super`、演算子オーバーロード。
- 例外 `try` / `except` / `raise`。
- ユーザー `import`、動的ロード、`eval`、`compile`。
- 無名関数、ラムダ、関数リテラル。
- デフォルト引数、可変長引数、キーワード引数。
- ジェネレータ、async/await、コルーチン、スレッド。
- リスト/マップ/文字列の組み込みメソッド（`l.push`, `m.keys`, `s.split` など）。
- bytecode ファイルの読み書き、コンパイル済みキャッシュ。
- `do ... end` ブロック、`:=`、`++` / `--`。
- range 型、スライス、`..`、ビット演算、三項演算子。
- ユーザー定義のネイティブモジュール。

## 11. 例

### 11.1 Hello（P0）

```berry
ui.title("Hello, XIAO")
ui.label("Berry-Sub v0.1")
```

### 11.2 カウンタ（P1 目標 API）

```berry
var count = 0
var label = 0

def on_plus(id)
  count += 1
  ui.set_text(label, str(count))
end

def on_reset(id)
  count = 0
  ui.set_text(label, "0")
end

ui.clear()
label = ui.label("0", 90, 80, {"font": "title", "align": "center"})
ui.button("+1", 40, 140, 70, 48, on_plus)
ui.button("Reset", 130, 140, 70, 48, on_reset)
```

### 11.3 リスト選択（P1 目標 API）

```berry
var items = ["Clock", "Notes", "Settings", "About"]

def on_select(index, item)
  ui.toast("Selected: " + item, 1500)
end

ui.clear()
ui.list(items, 40, 56, 160, 136, on_select)
```

### 11.4 時計（P1 目標 API）

```berry
var clock_label = 0

def tick()
  var t = time.now()
  if t == 0
    ui.set_text(clock_label, "--:--")
    return
  end
  ui.set_text(clock_label, time.format(t, "%H:%M:%S"))
  time.after(1000, tick)
end

ui.clear()
clock_label = ui.label("--:--", 60, 90, {"font": "title", "align": "center"})
time.after(1000, tick)
```

### 11.5 ループと range（P0）

```berry
var sum = 0
for i : range(5)
  sum += i
end
print("sum =", sum)   # sum = 10
```

### 11.6 マップと size（P0）

```berry
var cfg = {"count": 0, name: "demo"}
cfg["count"] += 1
print(cfg.name, size(cfg))   # demo 2
```

### 11.7 エラーになる例（P0）

```berry
# E002: class は未対応
class Foo
end

# E002: 式としての代入
var x = (y = 1)

# E002: スライス / range
var a = [1, 2, 3][0..1]

# E006: 整数オーバーフロー
var n = 9223372036854775807 + 1

# E007: 無限ループ（1,000,000 命令で停止）
while true
end
```

## 12. 互換性ポリシー

### 12.1 目標

- Berry-Sub v0.1 が受け付けるプログラムは、**Berry 1.1 の公開仕様に照らして
  有効な Berry プログラム**であること。
- その意味は Berry と同じであること。ただし以下の差分を除く。
- Berry の C ソースは参照しない。構文と意味は公開ドキュメントと
  ブラックボックステストから決める。

### 12.2 既知の差分

| 差分 | Berry-Sub | Berry | 理由 |
|---|---|---|---|
| クラス / 例外 / import / 無名関数 | 無し | 有り | 実装規模と安全性 |
| コンテナの組み込みメソッド | 無し | 有り | API 面を小さく保つ |
| 整数 | `i64` | 32-bit が一般的 | ホスト実装に合わせる |
| map のキー | string のみ | 任意 | 実装を単純化 |
| map の反復順 | キー昇順 | 未規定 | 決定的にする |
| 文字列 | char 単位 | byte 単位が一般的 | UTF-8 の扱いを簡潔にする |
| `size()` | 組み込み | `len` など | 実装名 |
| `..` / スライス / ビット演算 / `?:` | 無し | 有り | 実装規模 |
| 文字列リテラル | ダブルクォートのみ | 両方 | 字句の単純化 |
| 文字列の `\x` / `\u` | 無し | 有り | P1 |
| 資源制限 | あり | 基本なし | OS を守る |
| native modules | `ui/sys/fs/time` | 無し | プラットフォーム固有 |

### 12.3 拒否の原則

- 未対応の構文は、部分解釈せず `E002` で拒否する。
- 未対応のネイティブ関数は P0 では `E005`、P1 で `E009`。
- 未知の `opts` キーは無視せず `E003`（P1）。
- 予約語は将来の拡張のために予約したままにする。

### 12.4 テスト

- 字句: 正例 20、負例 20。
- 構文: 正例 30、負例 30（未対応構文を含む）。
- 評価: 演算子、スコープ、クロージャ、リスト/マップ、文字列。
- ネイティブ: 各モジュールの正常系・型エラー・権限エラー。
- 資源: 無限ループ、深い再帰、文字列長、コレクション長。
- ホストで `cargo test`。ファームウェアでは同じコーパスを起動時に
  実行しない（フラッシュと時間の無駄）。CI のみ。

### 12.5 バージョニング

- 言語バージョンは `0.1`。`sys.version()` はクレートのバージョンを返す。
- 追加のみの変更は `0.2`。既存プログラムの意味を変える変更は `1.0`。
- 非対応構文を将来サポートする場合も、既存の `E002` メッセージを
  変えるだけで、既存プログラムの意味は変えない。
- bytecode 形式は v0.1 では保存しない。保存を始める場合は
  マジックナンバーとバージョンを付ける。
