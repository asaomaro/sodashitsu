# 仕様設計: Kitty・Sixel の追加画像命令と端末上限の正式受入（T13.01.extra-protocols）

## 設計方針
1. **新規外部依存ゼロ**: `third_party/alacritty_terminal` の既存依存（`base64 = "0.22.0"`, `png = "=0.18.1"`）のみを使用し、`Cargo.lock` を変更しない（`--release --locked`）。
2. **共有上限と安全境界の不変維持**:
   - 完成 PNG `48,000` バイト、1 辺 `1,024` 画素、合計 `64,000` 画素、配置 `1,024` セル、1 ペイン `8` 資産（表示スロット）＋最大 `8` 保存画像（ID ストア、FIFO 退避）、Sixel 本文 `64 KiB`・走査 `524,288` 画素候補、未完転送 `10` 秒期限、最大 `1,024` 分割コマンドをすべて維持。
   - `t=f` / `t=t` / `t=s` / `o=z` / アニメーション / Unicode placeholder / `#256` 以上は安全拒否し、拒否後も文字端末と後続画像が継続する。

## モジュール別設計

### 1. `third_party/alacritty_terminal/src/term/inline_image.rs` と `cell.rs`
- `inline_image.rs` に `pub(super) fn validate_and_strip_png(bytes: &[u8]) -> Option<(Vec<u8>, usize, usize)>` を公開:
  - `bytes.len() <= MAX_PNG_BYTES`（48,000）を検査し、既存 `valid_png` と同等のデコード検査（`MAX_PNG_SIDE=1024`, `MAX_PNG_PIXELS=64_000`, `MAX_PNG_OUTPUT`, APNG 拒否, trailing bytes 禁止）を行い、`strip_metadata(bytes)` 後の清潔な PNG バイト列と `(width, height)` を返す。
  - `InlineImage` に `pub kitty_id: Option<u32>` フィールドを追加（iTerm2/Sixel および `i` 未指定 Kitty は `None`、`i=<id>` 指定 Kitty は `Some(id)`）。`insert_png_with_id(&mut self, png: &[u8], cols: usize, rows: usize, kitty_id: Option<u32>) -> Option<Arc<InlineImage>>` を追加し、既存 `insert_png` は `kitty_id: None` へ委譲する。
- `cell.rs` に `pub(super) fn clear_inline_image(&mut self)` を追加:
  - `CellExtra` 内の `inline_image` を `None` にし、他の補助フィールドもすべて空なら `self.extra = None` へ戻す。

### 2. `third_party/alacritty_terminal/src/term/kitty_graphics.rs`
- 既存 `pub(super) struct CompletedImage { pub png: Vec<u8>, pub cols: usize, pub rows: usize }` は `sixel_graphics.rs` との互換のため不変に保ち、Kitty 表示用に `pub(super) struct KittyDisplay { pub image: CompletedImage, pub move_cursor: bool, pub kitty_id: Option<u32> }` を定義する。
- ヘッダ解析:
  - 既知キー: `a`, `t`, `f`, `s`, `v`, `c`, `r`, `m`, `q`, `i`, `C`, `z`, `d`（重複キーは拒否）。未知キー（`o` を含む）は直ちに `return None` せず `has_unsupported_key = true` として記録し、`a=q` 判定後に評価する。
  - `i`: 正の 32-bit 整数（`1..=u32::MAX`）。
  - `C`: `0`（既定: カーソル移動あり）または `1`（カーソル非移動）。
  - `z`: 符号付き 32-bit 整数（パース検証のみ）。
  - `d`: `a` / `A` / `i` / `I`（`a=d` 時のみ有効）。
- クエリ `a=q`（最優先で処理し、進行中の `self.transfer` を消さない）:
  - `action == Some(b"q")` の場合、進行中の `self.transfer` には一切触れず、`KittyOutcome::Response(String)` または `KittyOutcome::Noop` を返す（`end()` が `self.transfer` をクリアするのは転送コマンド自身のエラー時のみ）。
  - `!has_unsupported_key` かつ `t` が `None | Some(b"d")` かつ `f` が `None | Some(b"32") | Some(b"24") | Some(b"100")` なら正常クエリとして `q` が `0`/省略時のみ `\x1b_Gi=<id>;OK\x1b\\`（`i` 省略時は `\x1b_G;OK\x1b\\`）を返す（`q=1`/`q=2` 時は `Noop`）。
  - それ以外（`t=f`/`t=t`/`t=s`、`o=z` 等の未知キー、未対応 `f` 等）はファイル・共有メモリを開かず、`q != 2` なら `\x1b_Gi=<id>;ENOTSUP\x1b\\`（`i` 省略時は `\x1b_G;ENOTSUP\x1b\\`）を返す（`q=2` 時は `Noop`）。
- フォーマット `f` と `KittyTransfer`:
  - `enum KittyFormat { Rgba, Rgb, Png }`（`32`/省略=`Rgba`、`24`=`Rgb`、`100`=`Png`）。
  - `KittyTransfer` は `format: KittyFormat`, `display: bool`, `id: Option<u32>`, `width: Option<usize>`, `height: Option<usize>`, `cols: Option<usize>`, `rows: Option<usize>`, `move_cursor: bool`, `raw: Vec<u8>`, `commands: usize`, `deadline: Instant` を持つ。
  - `Rgba`/`Rgb` は開始時に `s`/`v` 必須（`width <= 1024`, `height <= 1024`, `width * height <= 64_000`）、受信バッファ上限は `width * height * bpp`（`bpp = 4` または `3`）。完了時に `Rgb` は RGBA（`alpha = 255`）へ展開し `encode_rgba_png`（最大 `48,000` バイト）。
  - `Png`（`f=100`）は開始時の `s`/`v` を任意とし、分割蓄積中の `raw` 上限を `MAX_PNG_BYTES`（`48,000`）に制限する。`m=0` 完了時に `inline_image::validate_and_strip_png(&t.raw)` を実行して清潔な PNG と `(width, height)` を取得し、`s`/`v` が明示されていた場合は一致を検証する。
- 自動寸法算出（配置時 `a=T` / `a=p` のみ適用）:
  - `a=t`（保存のみ）は `c`/`r` 省略かつ `cell == None` でも受理し、`default_cols: Option<usize>, default_rows: Option<usize>` のまま保存する（後続 `a=p,c=...,r=...` を可能にする）。
  - 配置時（`a=T` 完了時および `a=p` 実行時）に `cols` または `rows` が省略されている場合のみ、`cell = Some((cw, ch))`（`cw > 0 && ch > 0`）を用いて `cols = width.div_ceil(cw as usize)` / `rows = height.div_ceil(ch as usize)` を算出し（`cell == None` なら配置を拒否）、`cols * rows <= 1024` を検証する。
- 保存・再配置・削除（`MAX_STORED_IMAGES = 8`）:
  - `stored: VecDeque<StoredImage>`（`id: u32, png: Vec<u8>, width: usize, height: usize, default_cols: Option<usize>, default_rows: Option<usize>`）。
  - `a=t`: 完了後に `id` があれば `stored` へ保存（同 ID は置換、上限 8 超過時は先頭 FIFO 退避）。`KittyOutcome::Noop` を返す。
  - `a=T`: 完了後に `id` があれば `stored` へ保存し、配置寸法を解決して `KittyOutcome::Display(KittyDisplay { ... })` を返す。
  - `a=p`: 必須 `i=<id>` で `stored` を検索し、明示 `c`/`r` → 保存済み `default_cols`/`default_rows` → `cell` 自動算出の順で寸法解決し `KittyOutcome::Display(...)` を返す（未登録 ID は `Noop`）。
  - `a=d`:
    - `d` 省略 / `d=a`: `KittyOutcome::Delete(KittyDelete::All)`（グリッド配置除去のみ、保存は保持）
    - `d=A`: `stored.clear()` し `KittyOutcome::Delete(KittyDelete::All)`
    - `d=i`（`i=<id>` 必須）: `KittyOutcome::Delete(KittyDelete::ById(id))`（グリッド配置除去のみ、保存は保持）
    - `d=I`（`i=<id>` 必須）: `stored` から `id` を除去し `KittyOutcome::Delete(KittyDelete::ById(id))`
- `reset_stored(&mut self)`: 端末 `reset_state` 時に `stored` もクリアする（通常の転送取消 `cancel()` では `stored` を消さない）。

### 3. `third_party/alacritty_terminal/src/term/mod.rs`
- `place_inline_image(&mut self, image: Arc<InlineImage>, advance: bool, preserve_cursor: bool)`:
  - `preserve_cursor == true`（Kitty `C=1`）のとき、配置前の `(saved_line, saved_col)` を保存し、配置ループ中の `linefeed()` でスクロールが発生した回数を数え、`Line((saved_line.0 - scrolled as i32).max(0))` へクランプ復元し、`advance` をスキップし、`self.damage_cursor()` を呼ぶ（複数行 `r > 1` でもカーソル不変、負の `Line` にならない）。
- `clear_inline_images(&mut self, kitty_id: Option<u32>)`:
  - `self.grid` と `self.inactive_grid` の全行・全列（履歴含む）を走査し、対象（`kitty_id == None` なら全画像、`Some(id)` なら `tile.image.kitty_id == Some(id)`）のセルで `cell.clear_inline_image()` を呼び、可視行には `self.damage.damage_line(...)` を立て、最後に `self.grid.discard_cached_rows(); self.inactive_grid.discard_cached_rows();` を呼んで `Arc<InlineImage>` 強参照を即時解放する。
- `kitty_apc_end(&mut self)`:
  - `self.kitty_graphics.end(self.sixel_cell)` の `KittyOutcome`（`Display` / `Delete` / `Response` / `Noop`）を処理。`Response(resp)` は `self.event_proxy.send_event(Event::PtyWrite(resp))` で PTY へ返す。
- `reset_state`: `self.kitty_graphics.reset_stored()` を呼ぶ。

### 4. `third_party/alacritty_terminal/src/term/sixel_graphics.rs`
- デフォルト VT340 16 色パレット定数 `VT340_DEFAULT_PALETTE: [[u8; 3]; 16]` を定義し、`scan` 開始時に `palette[0..16]` を初期化する（`#16`〜`#255` は `None` のまま、明示定義なしで描画しようとした場合は拒否、`#256` 以上は拒否）。
- ラスタ属性パースを拡張:
  - 先頭が `b'"'` でない場合: ラスタ属性省略として `(width, height) = (0, 0)` から開始する。
  - 先頭が `b'"'` の場合: `Pan;Pad` を必須として読み（`1 <= pan <= 10 && 1 <= pad <= 10`）、続けて `;Ph;Pv` があれば 4 引数（`1 <= Ph,Pv <= 1024`）、なければ 2 引数（`(0, 0)` から本文走査で確定）として受理する。
  - 本文走査完了後、**無条件で** `if width == 0 || height == 0 { return None; }` を検査し、ラスタ省略・2 引数ラスタ双方で空／`?` のみ本文による 0 寸法を拒否する。
- 既存の全予算（`pw <= 1024`, `ph <= 1024`, `pw * ph <= 64_000`, `cols * rows <= 1024`, `work <= 524_288`, `frame.bytes <= 65_536`, `deadline = 10s`, `PNG <= 48_000`）は不変。

### 5. 検証・E2E スモーク・文書・台帳同期
- `third_party/alacritty_terminal/src/term/{kitty_graphics.rs, sixel_graphics.rs}` の単体試験を更新・拡充し、`cargo test --release --locked --manifest-path third_party/alacritty_terminal/Cargo.toml --lib` と `cargo test --release --locked -p sodashitsu-terminal`、`sodashitsu-server` 関連試験を実行。
- `scripts/smoke_extra_image_protocols.mjs`:
  - 隔離 `0700` / `umask 077` / `SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去で再ビルド済み `target/release/soda` を起動。
  - 1) 未認証 `POST /api/v1/workspaces` → `401`。
  - 2) 認証済み WS（`inline_images: true`, `cell_width: 8, cell_height: 16`）で実 PTY へ Kitty `f=100`（分割・自動寸法）、`f=24`＋`C=1`（複数行カーソル非移動）、`a=t`/`a=p`/`a=d`（`d=i` 後再配置可、`d=I` 後再配置不可）、`a=q`（`OK` と `t=f` の `ENOTSUP`）、`t=f` 拒否後回復、Sixel ラスタ省略＋既定 VT340 色、Sixel `"2;1` 2 引数ラスタ、`#256` 拒否後回復を順次投入し、`terminal_commit` `graphics` の PNG・タイル数・カーソル位置・PTY 応答を検証。
  - 3) 採用済み Vue 実 Chromium でログインし、実 PTY へ Sixel（ラスタ省略＋既定 VT340 `#1`）を出力して `@xterm/addon-image` 描画キャンバスに非空画素が描かれること（またはブラウザー WS インライン画像受信）を確認し、通常コマンドの実 PTY エコー（WS `framereceived`＋実行証拠ファイル）、`pageErrors === 0`、`legacy === 0` を確認（条件待機のみ）。
- `.aidev/config.yml` `smokeCommands` 登録（計 17 本）、`docs/web.md` 更新、`docs/migration/progress.{json,md}`・親 `tasks.md` 同期。

## AC 対応
- AC1: §1〜§4 の実装および `alacritty_terminal` / `sodashitsu-terminal` 単体試験
- AC2: 既存 `alacritty_terminal` / `sodashitsu-terminal` / `sodashitsu-server` (`inline_png`/`kitty`/`sixel`) 回帰試験
- AC3: §5 の `scripts/smoke_extra_image_protocols.mjs`（隔離 release `soda`＋実 PTY＋WS `inline_images: true`＋実 Chromium）
- AC4: `.aidev/config.yml` `smokeCommands` 登録（17 本）および `./scripts/aidev smoke`
- AC5: `docs/web.md`・`docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `migration-progress.py --check --previous`
