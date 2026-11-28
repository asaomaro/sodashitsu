# 調査 · 実 CLI の Sixel と Rust 端末の入力・表示経路

## 調査の問いと出所

- 実 Chafa の要求する Sixel 文法・色・寸法・終端を確認し、DEC と既存実装で解釈が異なる箇所を特定する。
- 現行 DCS、画像資源、セル寸法、run の所有から再利用できるものと、設計で決める境界を確認する。
- 外部原典・固定 TypeScript・実 Chafa PTY 収録は主担当が直接確認した。固定ソースと取得物の hash、CLI の引数・終了結果・出力 bytes は `.git/aidev-notification-fixtures/sixel-cli-primary/` の `root-primary-notes.md`、`source-index.json`、観測 JSON、収録データにある。

## 判明した事実

**F1 · DEC の構文とラスタ。** VT330/VT340 は `DCS P1;P2;P3 q` と `ST` の間に Sixel 本文を置く。`?`–`~` の6ビットは最下位ビットから帯の上段→下段を表し、`!` が反復、`#` が色選択・定義（RGB/HLS）、`"` がラスタ属性、`$` が画像内の行頭復帰、`-` が次の帯への移動。P2=1 は既存の色を保持し、0/2 は背景を使う。ラスタ `Pan/Pad` は画素の縦横比。`Ph/Pv` は背景領域の最小幅・高さの指定で、描画の上限ではない。 [DEC VT330/VT340 Programmer Reference 第14章](https://vt100.net/docs/vt3xx-gp/chapter14.html)

**F2 · スクロールとカーソル。** DEC の同章は DECSDM を set するとスクロールと記述する。XTerm の公式資料は DEC 文書間の不一致を説明し、現行表では `CSI ? 80 l` でスクロール有効。`8452` は描画後の右側カーソル位置に関わる。80 の意味は一冊の記述だけで決めず、実 Chafa の前置制御と現行端末の配置に照らして対象の振る舞いを設計する。 [DEC VT330/VT340 Programmer Reference 第14章](https://vt100.net/docs/vt3xx-gp/chapter14.html) [XTerm Control Sequences の Graphics/Sixel と Further reading](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)

**F3 · Chafa 1.14.0 の現物。** 前作業で配布 SHA を照合した抽出バイナリを使い、子のライブラリパスだけを設定した。実 PTY 80×25文字、720×450画素、`-f sixels -s 4x2 --view-size 80x25 --animate off`、不透明な1×1 PNG で採取した。両入力とも `CSI ? 25 l`、`CSI ? 80 l`、`CSI ? 8452 l` に続く `DCS 0;0;0 q` で始まり、`ESC` `0x5c` の完全 ST と `CSI ? 25 h` で終わる。Chafa の公式実装は色を整数0–100に量子化し、`1;1;幅;高さ` のラスタと、6の倍数へ揃えた帯、反復・復帰・帯区切りを出す。 [Chafa 1.14.0 のエンコーダー421–519行](https://raw.githubusercontent.com/hpjansson/chafa/1.14.0/chafa/internal/chafa-sixel-canvas.c) [CLI のオプション定義](https://github.com/hpjansson/chafa/blob/master/docs/chafa.xml)

| 実 PTY 採取 | 観測と証跡 |
| --- | --- |
| 通常 | 終了0、1,877バイト、ラスタ9×18。多数のパレット定義と一部の画素。`chafa-sixel-observation.json`、`chafa-sixel-pty.bin`。 |
| `--stretch` 追加 | 終了0、182バイト、ラスタ36×36。RGB `100;20;6`、反復36、6帯と末尾の帯区切り。`chafa-sixel-stretch-observation.json`、`chafa-sixel-stretch-pty.bin`。 |

**F4 · 固定版のデコードは2経路。** 主担当が固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/client-core/src/imageCodec.ts::decodeSixel` 224–344行を直読した。反復・色・RGB/HLS・ラスタ・`$`・`-` を走査し、入力8 MiB、処理量8,388,608、固定1024×1024 RGBA 領域（4 MiB）を制限に使う。宣言高さで最終画像を `min` で切り、同 `imageCodec.test.ts` は17/1024の最終帯 crop を検査する。DEC のラスタ最小領域の意味とは異なる。主担当の固定デコーダー観測では、`"1;1;1;1#1;2;100;0;0~-~` が赤を12行描く入力でも返却は1×1。これは実際に描いた画素の切り捨てであり、最終帯の空ビットとは分けて設計する。この入力の実 Web デコード結果は未確認。 `fixed-ts-raster-minimum.tool.json`。通常採取をこの固定デコーダーで比較した結果は9×18で、RGBA `(255,51,15,255)` が1画素、残り161画素は不透明な黒。元 PNG の値との差には Chafa の RGB 量子化がある。旧出力との byte 一致は受け入れ基準にしない。 `fixed-ts-observation.json`、`source-index.json`。

**F5 · 固定版の実 Web。** 主担当が確認した `packages/web/src/term/imageAddon.ts` は `sixelSupport: true` の `@xterm/addon-image` 0.9.0 を使う。`SixelHandler.ts` は WASM で復号し、P2=1 は透明、それ以外は現在の描画背景（色・反転・テーマ）を使う。`ImageStorage.ts::addImage` 238–300行は実セル寸法で配置行列を切り上げ、スクロール有効時は最初の列を保ち、配置高から1を引いた行数を送る。無効時は画面原点に置き、カーソルを復元する。固定 `packages/e2e/src/specs/csp-wasm-images.spec.ts` 75–87行は手製の赤帯で画素を確認する。Rust へのアルゴリズム参照に使える情報で、WASM や Node の実行時採用を前提にしない。 `root-primary-notes.md`、`source-index.json`。

## 現行 Rust への接続と影響範囲

- **A1 · DCS の開始・完了・取消。** `change_state` は完全な `ESC` `0x5c` で `unhook`、途中の `ESC` が別の列を始めると `cancel` の後に `unhook`。`advance_dcs_passthrough` は CAN/SUB で `cancel`・`unhook`・`execute` の順で Ground に戻り、生 `0x9c` でも `unhook` する。`ansi.rs::Performer::{hook,put,cancel,unhook}` は現在 `$q`（DECRQSS）の16 ASCII バイト状態だけを扱う。Sixel 用 `q` と既存 status、OSC、Kitty の識別と終端所有が接点となる。 [VTE `lib.rs` 179、356行](../../../third_party/vte/src/lib.rs) [ANSI `Performer` 1355行](../../../third_party/vte/src/ansi.rs)
- **A2 · 完成画像・セル・配送。** `InlineImages` の既存共有上限は PNG 48,000バイト、各辺1,024、64,000画素、配置1,024セル、8資産。`insert_png` は検査済み PNG を受ける内部 API。`place_inline_image` は右端でクリップし、元列から配置高−1行を既存 linefeed で進む。OSC 1337 は水平移動を指定せず、Kitty は指定する。共通 `RenderSnapshot::graphics`、`finish_display` と Web の `TerminalImages::paint` が、現在の行キー・ペイン・run の画像を扱う。現行 Web は画像を配置セル全体に伸ばすため、原画像寸法がセル寸法の整数倍でないときに必要な余白・拡縮の扱いは設計事項。 [画像資産](../../../third_party/alacritty_terminal/src/term/inline_image.rs) [セル配置 1112行](../../../third_party/alacritty_terminal/src/term/mod.rs) [投影](../../../crates/terminal/src/render/images.rs) [配送](../../../crates/server/src/runtime/ws.rs) [Web 描画59行](../../../web/src/terminal-images.ts)
- **A3 · 期限・同期・EOF。** Kitty の保留は10秒。現在の `Term::{graphics_deadline,expire_graphics,cancel_graphics}` と `LiveSession` は画像の期限を同期更新と分け、owner は両方を待機候補に入れる。`finish_input` は健康な同期の再生を試みた後、健康状態を問わず画像保留を取り消す。Sixel に使う期限・保持の所有はこの経路と整合させる必要がある。 [Kitty 状態](../../../third_party/alacritty_terminal/src/term/kitty_graphics.rs) [LiveSession 60、73、100行](../../../crates/terminal/src/live.rs) [owner 2047行](../../../crates/server/src/runtime/panes/owner.rs)
- **A4 · 実セル寸法。** `owner::geometry_context` 1268行は非ゼロの PTY pixel 幅・高さを列・行で割り、`QueryContext::cell_pixels` に反映する。両寸法0は `None`。`Session::{new_with_context_and_role,apply_context}` は context をイベント側に渡し、現行 `Term` に直接セル寸法を渡す入口はない。通常・専用窓共用の `TerminalPane::fit` は DOM で実寸を測るが、列・行とも現行 snapshot と同じなら pixel 寸法だけの変更を emit しない。初回同寸法・フォント変更時の metric 更新は未実測。`ResizeScheduler` は同一 pane を直列化し、受理時の run と最新の未送信 resize を扱う。 [owner](../../../crates/server/src/runtime/panes/owner.rs) [Session 260、335行](../../../crates/terminal/src/lib.rs) [fit 143行](../../../web/src/components/TerminalPane.vue) [resize](../../../web/src/resize.ts) [専用窓](../../../web/src/components/AgentTerminalWindow.vue)

## 実現性 / 設計への申し送り

- 固定版の文法走査は移植の有力な材料。Rust の既存64,000画素と軽量な保留に、固定の4 MiB scratch や上限値の流用は適合を確認していない。現行 root lock に Sixel 専用 crate はない。移植か既存ライブラリ活用か、新依存の有無を設計で決め、候補ライブラリの割当上限・API の一次確認は主担当が行う。 [固定版の確認記録](#判明した事実) [root lock](../../../Cargo.lock)
- `P1` と縦横比、`P2` の背景色、ラスタ最小領域と実描画の端、カーソル・スクロール、metric 未提示や途中変更時の扱い、DCS 取消・期限・完了の扱いを決める。入力・処理・一時画素・保持・PNG の各予算は別々に定める。実 CLI の採取・固定デコーダー比較まで確認済みで、Rust での製品デコード・実表示・E2E は未実施。

主担当の観測と再現scriptは [調査証跡](evidence/README.md) に収録した。外部原典の全文はscratchに保持し、同梱せず上記の原典URLとhashを参照する。
