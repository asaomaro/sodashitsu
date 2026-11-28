# 調査 · 独立 TUI で端末内の画像を読み、作業を続ける

Rust の基準は `1b011edd`。主担当が固定 TypeScript と外側端末の一次資料を確認し、隔離した Linux X11 で外側端末へ直接画像を送って画素と応答を観測した。この段階の観測は外側端末の実現性を示す。製品 TUI を通した確認は実装後に行う。 [要件](requirements.md) [対象を決めた記録](decisions.md)

## 調査の問い

- Q1 · 現行サーバーはどの範囲の画像をどの単位で送り、既存 TUI の文字取引と予算をどこで使えるか。（AC1、AC5、AC7）
- Q2 · 単一ペインと分割タブで、画像の位置、接続と run の所有、描画後の ACK、入力と終了をどこで結び付けられるか。（AC1〜AC4、AC7）
- Q3 · 画像の描画・消去・外側端末の寸法取得を、どの端末の実画面で確認できるか。（AC1、AC3〜AC6）
- Q4 · 固定 TypeScript の実装から参照できる点と、現行 Rust の所有・予算を守るため別途判断する点は何か。（AC3〜AC6）

## 判明した事実

### 画像配送と文字の確定（Q1）

- F1 · サーバーの `pane_subscribe` は既定 false の `inline_images` を受け取る。指定を有効にすると、`terminal_commit.graphics` は通常画面の履歴を含む通常・代替両バッファの、その取引時点の画像資産と行スパンを送る。画像資産は 10 進文字列 ID、セル単位の `cols/rows`、標準 Base64 の完成 PNG。スパンは行キーと画像 ID、配置先の列と長さ、画像内のセル `x/y` を持つ。文字行は差分だが画像は毎回その時点の内容を送る。画像が無い場合や残り予算に収まらない場合は文字だけの commit になる。描画対象の ID は内側端末ごとに採番される。根拠は A1、A2、A3。
- F2 · TUI は `graphics` を `IgnoredAny` で受け取り、単一・タブの両方とも画像指定を送っていない。既存 `Projection` はフレーム 1 MiB、取引 16 MiB、投影ごとの同時保持 64 MiB。owner、単調な sequence、base、必要行と列幅を確認し、前の行を `Arc` で必要分だけ共有してから `current` を差し替える。失敗した取引は pending を破棄する。既存保持の会計はヘッダーと文字行を計上し、画像 payload と復号費用は対象に入っていない。根拠は A2、A4、A5。
- F3 · 現行の生産側は資産最大 8 件、PNG 48000 バイト・辺 1024 ピクセル・合計 64000 ピクセル、1 資産の配置最大 1024 セル。観測時の画像行予算は文字行と別の 8 MiB。現行 Web クライアントの検証から、同じ wire の資産参照、重複 ID と行、スパンの長さ・重複、画像内セルと行所属・幅の確認箇所をたどれる。TUI は `base64` 0.22.1 を使用し、PNG 0.18.1 はロック済みで vendor の非公開処理に API 使用例がある。根拠は A1、A3、A11。

### 既存の描画、入力、外側端末の所有（Q2）

- F4 · ローカル通常起動、明示単一ペイン、明示タブは `run_target` を通る。単一ペインは外側の `Terminal::enter` より先に `Endpoint::open` で購読し、タブは enter 後の event loop で配信用の購読を順に送る。タブは最大 64 件の同一接続内の各 run を管理する。両経路とも外側 TTY への書き込みが完了してから既存の pane/run/sequence で ACK を送る。通常キーは ACK 済みの対象に対して既存の操作用入口から送る。選択替え後の単一とタブの初回は既存の confirm も通る。サーバーの in-flight は接続ごとに 1 件で、送信後の ACK 期限は 3 秒。根拠は A2、A5、A6、A7。
- F5 · `Snapshot::buffer` は内側の現在画面を選び、`screen::viewport` は履歴を除いたうえでカーソルが見える本文の開始行を求める。単一は全体の第 1 行、分割はさらに各枠の第 1 行を見出しに使う。両方とも同じ行キーと本文幅で投影する。タブは全体再描画、対象ペインのみ更新、見出しのみ更新を持つ。SIGWINCH は外側の矩形を再計算し、拡大・復帰や分割は検証した置換接続で購読し直す。履歴行の投影と利用者向けの本文スクロール操作は別で、現行 TUI の通常入口には後者がない。根拠は A4、A7、A8。 [対象範囲の判断](decisions.md#d2--現在使えるtui入口と未実装の導線を分ける)
- F6 · 単一とタブは、既存の条件を満たす切断時に TTY へ再接続表示を書き、同じ run に結び付けた新しい投影を確定する。タブの質問・Git・予約などは `pane_unsubscribe_all` と再購読を通る。ワークスペース選択は別経路で有界キューと既存 snapshot を使う。外側への画像を新たに所有する場合はこれらの置換と、`run_target` から合流する `Terminal::restore` の範囲が接点になる。根拠は A6、A7、A9、A10。
- F7 · 外側 `Terminal` は同じ前面 TTY の非ブロッキング FD を開く。既存の問い合わせはカーソル、代替画面、ペーストのモードで、入出力と復元に期限がある。`Terminal::size` はセル数のみを返し、寸法が欠ける場合の 80×24 は既存の文字用。内側 Sixel 入力に必要な `QueryContext.cell_pixels` は既存の別経路で、run と権限付きの `Resize` から更新する。独立 TUI の外側リサイズは内側 PTY のピクセル寸法を更新しない。根拠は A8、A10、A12。 [内側 Sixel の確認](../20261128-native-sixel-cli-images/test-result.md)

### 外側端末での直接観測（Q3）

抽出した Kitty `0.32.2-1ubuntu0.4` と Xterm `390-1ubuntu3` を、隔離した Xvfb とユーザー・マウント・ネットワーク名前空間で実行した。パッケージの出所、版、サイズ、SHA256 は証跡索引にある。実端末は確認用の外部環境として扱う。

| 環境・操作 | 実際の観測 | 証跡のファイル |
| --- | --- | --- |
| Kitty 0.32.2 の PNG と問い合わせ | `a=q` は ID 8191 に `OK`。DA と `CSI 16 t` が応答し、セル高 18・幅 9。前後の文字と青 1156 画素を確認。 | `kitty-probe.json/png`、`kitty-query-reply.bin`、`kitty-wire.bin` |
| Kitty 0.32.2 の通常・代替画面と ID | 呼び出し元の赤と代替画面の青に同じ ID 8192 を与えた。代替画面は青 1020・赤 0。代替画面で ID を指定して消去し呼び出し元へ戻ると赤 1156・青 0。 | `kitty-alt-pixel-counts.json`、`kitty-alt-sixel-probe.png`、`kitty-alt-cleared.png`、`kitty-alt-wire.bin` |
| Xterm 390 の初回 Sixel | `#1` で青を定義しただけの初回送信では、選択済みの既定緑で 144 画素を描いた。既定の window operation 設定では `CSI 16 t` も応答しなかった。色選択を省いた試験入力の問題。 | `xterm-probe.json`、`xterm-sixel-probe.png`、`xterm-wire.bin` |
| Xterm 390 の Sixel R2 | 色定義のあとに `#1` を明示選択すると青 144 画素、同じ画面で `CSI 2 J` のあと青 0。DA は能力コード 4 を含む。fixture の `allowWindowOps:true` で `CSI 16 t` の応答はセル高 13・幅 6。`TIOCGWINSZ` は 24 行・80 列、幅 484・高さ 316 ピクセル。 | `xterm-r2-probe.json`、`xterm-r2-sixel-probe.png`、`xterm-r2-cleared.png`、`xterm-r2-query-reply.bin`、`xterm-r2-winsize.json`、`xterm-r2-wire.bin` |
| Xterm 390 の通常・代替画面 R3 | 既定の private color registers で同じ色レジスタを使い、代替画面で青 144 画素を観測。`CSI 2 J` と復帰後は青 0・赤 72。赤の面積にはカーソルによる遮蔽がある。呼び出し元の赤が残ることを確認した。 | `xterm-r3-pixel-counts.json`、`xterm-r3-sixel-probe.png`、`xterm-r3-cleared.png`、`xterm-r3-wire.bin` |
| インストール済み GTK VTE 0.76.0 | `set_enable_sixel(True)` 後の値は false。前後の文字が見え、青は 0 画素。この VTE ビルドは Sixel 実画面の確認先に使えない。 | `vte-sixel-probe.json/png` |
| iTerm2 | 公式文書に inline、幅・高さと縦横比の指定がある。この調査環境に実 iTerm2 は無く、実画面検証は後続候補。 | 公式文書 |

- F8 · Kitty 固定版の仕様に直接 PNG、最大 4096 バイトの Base64 チャンク、問い合わせ、ソース矩形、セル位置、カーソル移動を抑える `C=1`、対象指定消去、新規 ID を要求できる image number がある。固定版の描画コードは現在の graphics manager を使う。通常・代替の manager は別で、代替画面へ入るとそこをクリアする。外側 TUI も既に使用中の代替画面を拒み、自分の代替画面に入る。観測範囲はこの版と実行条件。 [Kitty 0.32.2 の仕様](https://raw.githubusercontent.com/kovidgoyal/kitty/v0.32.2/docs/graphics-protocol.rst) [Kitty の画面切り替え](https://github.com/kovidgoyal/kitty/blob/v0.32.2/kitty/screen.c#L910-L961) [Kitty の画像操作](https://github.com/kovidgoyal/kitty/blob/v0.32.2/kitty/screen.c#L1826-L1848) [既存 TTY の入口](../../../crates/tui/src/tty.rs#L75)
- F9 · Xterm 390 の実装では `#index;…` による色定義と `#index` による色の選択は別処理。R2 は選択を明示して実画面を再確認した。VTE の文書はプロパティの設定方法を示し、利用可否は実際のビルドで観測した。iTerm2 の文書は API の根拠として参照した。 [Xterm 390 の色処理](https://raw.githubusercontent.com/ThomasDickey/xterm-snapshots/xterm-390/graphics_sixel.c#L539-L636) [DEC の Sixel 仕様](https://vt100.net/docs/vt3xx-gp/chapter14.html) [VTE の Sixel プロパティ](https://gnome.pages.gitlab.gnome.org/vte/gtk3/method.Terminal.set_enable_sixel.html) [iTerm2 の画像仕様](https://iterm2.com/documentation-images.html)

VTE の試行には、X11 用名前空間を使わずマウントに失敗した実行と、隔離 HOME により Python の依存が見えなかった実行がある。既存 fixture に Python パスを渡した後の観測を表に使った。失敗した起動の記録も索引の場所に残した。

### Xterm 390 の画像保持枠の追加確認（Q3）

- F11 · 主担当が確認した固定版の `graphics.h` では `MAX_GRAPHICS` は 16。`graphics.c` の `get_new_graphic`（763 行付近）は通常・代替バッファで共有する枠の未使用枠を優先し、満杯なら `charrow` が最小の有効画像の枠を再利用する。`erase_graphic`（1215 行付近）と `pixelarea_clear_displayed_graphics`（1800 行付近）は画素を消去しても画像を無効にせず、枠を解放しない。private color registers は色の定義を分離する。保持枠には再利用されうる通常画面の画像も含まれる。 [Xterm 390 の `graphics.h`](https://raw.githubusercontent.com/ThomasDickey/xterm-snapshots/xterm-390/graphics.h) [Xterm 390 の `graphics.c`](https://raw.githubusercontent.com/ThomasDickey/xterm-snapshots/xterm-390/graphics.c)
- F12 · 実製品 R4 は Kitty の 6 シナリオと Xterm の明示ペイン入力・閲覧・分割タブを通過した。Xterm の通常起動では長い操作の終了後に呼び出し元の赤画像が失われ、試験は失敗した。別の隔離 Xterm 390 で Sodashitsu を起動せず、通常画面の赤画像 144 画素と代替画面の青画像 144 画素を作り、描画と消去を反復した。通常画面へ戻ったとき、代替画面での送信 1 回では赤 144・青 0・緑の文字 226 画素、20 回では赤 0・青 0・緑の文字 226 画素だった。短い試行での画像保持と、反復描画での枠の再利用を確認した。 [R4 と端末単独対照](test-result.md#実端末-r4-と-xterm-の保持枠固定-v3) [判断 D12](decisions.md#d12--xterm390-の-sixel-は既定で有効にせず制約を明示して選ぶ)

### 固定 TypeScript の参照結果（Q4）

- F10 · SHA `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/image/terminalImages.ts` と `kittyOutput.ts` は、環境・明示設定での形式選択、tmux 下での無効化、Kitty PNG の分割転送と絶対位置による描画を行う。旧実装は画面上の全配置・全画像に対する消去を使う。`packages/tui/src/app/TuiApp.ts`（960–1015、1790–1875、1950–2035、2076–2105 行）は overlay での非表示と再描画を扱い、画像が全体で収まる場合だけ描く。Sixel/iTerm2 では文字側の再描画も行う。`packages/client-core/src/imageCodec.ts:175–224` の Sixel 出力は固定パレット、最大 640×480、最近傍の再サンプリングを使い、旧アプリは寸法の既定値 9×17 を持つ。出所とハッシュは証跡索引を参照。外側端末の所有・実寸・部分表示に関する今回の要件は、新しい TUI の実装で満たす。

## 影響範囲

- 主な変更箇所は TUI の購読指定、commit の任意画像部分と保持会計、既存本文座標からの画像表示、外側端末の能力・寸法・所有と後片付け。現行サーバーは必要な画像配送を持つ。画像の追加配送、Web の表示方式や内側 PTY の resize を変える必要性は現時点で確認されていない。根拠は F1〜F7。
- 描画する画面の寿命は、通常描画、ペインやタブの置換、overlay からの復帰、再接続と終了に及ぶ。既存のキー経路、文字投影と ACK の順、run の照合が回帰検証の対象になる。根拠は F4〜F7。

## 実現性 / リスク

- Kitty PNG と Xterm Sixel は Linux X11 の実画面で検証可能な候補。Xterm の `allowWindowOps` は fixture の観測条件であり、利用者の端末の既定を保証しない。名称や環境変数だけで互換端末の描画・消去を一般化すると、画像や呼び出し元の内容を壊すおそれがある。根拠は F7〜F10。
- Xterm 390 の通常画面の画像は、必要な Sixel モードを満たす場合でも代替画面の反復描画で失われうる。既定では Xterm を文字表示とし、利用者が Sixel を明示した場合は端末の保持枠の制限を示す。実端末では非枯渇時の画像保持と、長い操作後の文字復元・代替画面の画像消去を観測する。根拠は F11・F12 と D12。
- 画像は最大 64 ペインに保持されうる。圧縮資産、復号済み画素、一時バッファ、書き込み量の積はワイヤサイズだけで抑えられない。画像の位置にはペイン境界で切れた部分や上書きで欠けたスパンがある。端末の全画像配置や縦横比調整だけでは、現在の可視セルに対応する描画を保証できない。根拠は F1、F3、F5、F8〜F10。
- TTY の timeout、停止や選択の途中でも、画像コマンドの一部が既に外側端末に届きうる。単純に文字画面を再描画しても外側の画像資産や配置が残る場合がある。画面の所有、書き込み結果、消去と復元が必要な箇所を選定形式ごとに確かめる。根拠は F4、F6〜F10。

## 実装アンカー

| ID | ファイルとシンボル | 参照箇所 |
| --- | --- | --- |
| A1 | `crates/terminal/src/render.rs:46,66,410,439,625` `RenderBudget`、`RenderCache::capture`／`row`。`crates/terminal/src/render/images.rs:38,79–145` `GraphicsRow::capture`、`RenderSnapshot::graphics` | 通常・代替の画像行、スパンと資産の全量、観測の予算。 |
| A2 | `crates/server/src/runtime/ws.rs:66–68,519,875,989,1016,1041,1748,2223,2275` `Subscribe`、`display`、`finish_display`、`transmit`、`changed`、`PaneAck`／`PaneConfirm` | 既存オプトイン、フレームと取引の上限、文字のみの commit、接続上の送信と ACK。 |
| A3 | `third_party/alacritty_terminal/src/term/inline_image.rs:7–12,38,47,142–177` `InlineImages`、`valid_png`。`web/src/protocol.ts:159–205,306` `inlineGraphics`、`Projection::apply` | 生産側 PNG 予算、ID の範囲、同じワイヤを読む現行クライアント。 |
| A4 | `crates/tui/src/projection.rs:18–21,117,134,224,293,385,423,434,458,498,515,538,604,616,641` `Commit`、`Pending`、`Snapshot`、`Projection` | 共通の検証、現在無視している任意画像、文字の確定と保持。同じ commit で画像だけを検査する入口はここから設計する。 |
| A5 | `crates/tui/src/connection.rs:291,295,314,345,378,536,590,597,615` `Endpoint::open`、`Reader::next_frame`、`Writer::{confirm,input,ack}`。`crates/tui/src/view.rs:175–250` `run_target` | 単一購読の開始順。初回、再接続、方向移動、選択失敗からの復帰で同じ購読指定を引き継ぐ箇所。 |
| A6 | `crates/tui/src/view.rs:291,392,401,643,696–763,812,859,914,971` `TerminalSession`、単一 `Viewer`、`Controls` | 単一本文の描画、同 run の復帰、TTY 書き込みの完了と ACK・入力、リサイズの再描画。 |
| A7 | `crates/tui/src/connection/tab.rs:203,231,392,666,751,759,831,875,924,975,1080,1122,1164` `TabConnection`。`crates/tui/src/view/tab.rs:134,416,456,766,812,1639,1690,1716,1831,2104,2140` タブ `Viewer` | 分割タブの購読と失効、確認済み stamp、再描画・拡大・接続替え、書き込みと ACK。 |
| A8 | `crates/tui/src/screen.rs:8,26,46,111,147,160,219,225` `pane_body`、`pane_cursor`、`paint`、`viewport`、`position`。`crates/tui/src/tab_layout.rs:9,17,28` `Area`、`arrange` | 文字と画像が共有できる現在の可視行・列・絶対位置。 |
| A9 | `crates/tui/src/view/tab.rs:1062,1082,1147,1164,1219,1387,1492,1517,1573,1581` `pause_for_overlay`、`resume_paused_tab`、`pick_workspace`。`crates/tui/src/view/tab/{git.rs:456,history.rs:636,agent_fork.rs:165}` | 購読を止めて戻す overlay と、受信を続けるワークスペース選択。 |
| A10 | `crates/tui/src/tty.rs:18–24,44,75,123,138,212,225,231,245,263,295` `Terminal`。`crates/tui/src/view.rs:1011` `keyboard`。`crates/tui/src/input.rs:267,725,731,761` `Decoder` | 能力確認、非ブロッキング write、部分書き込み時の所有と restore、同じ FD の入力と応答の境界。 |
| A11 | `crates/tui/Cargo.toml:8–28`、`Cargo.lock:2254,3287`、A3 の `valid_png` | ロック済み PNG と既存の復号 API の用例。TUI には PNG の直接依存も既存の公開復号 API もない。 |
| A12 | `crates/server/src/runtime/http.rs:882–911` `Operation::Resize`。`crates/server/src/runtime/panes/owner.rs:1268,2171` `geometry_context`。`crates/terminal/src/context.rs:28,117` `CellPixels`、`QueryContext` | 内側 Sixel の入力解析に必要な寸法。外側描画の寸法とは異なる境界。 |
| A13 | `crates/tui/src/projection/tests.rs:185,208,262,323,360,474`、`crates/tui/src/view/tab.rs:2172`、`scripts/smoke:59–172` | 既存の文字投影、部分失敗、代替バッファ、予算、write→ACK、ローカル起動と入力・拡大・再接続の確認入口。 |

## 実装時の注意

- 文字の commit は既存の枠の厳密さ、owner・sequence・必要行・幅・エラー値の検証を守る。画像サブツリーの形・値・参照だけが不正、または画像が欠落・予算超過の場合に、正しい文字 commit を確定できる境界を設ける。正しい文字 commit に画像がないときは旧画像を消し、後続の正常な画像を表示可能にする。フレーム全体の不正 JSON や上限超過には既存の取引検証が適用される。根拠は F1〜F3 と AC5。
- ACK と入力再開は、採用した描画計画の実際の TTY 書き込みが完了したあとに行う。書き込みを画面状態に反映する時点と、途中まで送信した場合に終了・復帰で回収する状態を定義する。見出しだけの更新、再接続の直接出力、二種類の overlay 経路も描画の寿命を追う。根拠は F4〜F7。
- Kitty の固定版で確認した代替画面の境界を検討し、旧 TypeScript の全配置・全画像消去は引き写さない。Sixel を採用する場合は色の明示選択と実寸の根拠を使う。`CSI 16 t` に応答がない場合を含め、実寸が必要な形式を仮寸法で描かない。根拠は F7〜F10。

## design への申し送り

- 外側出力形式と受け入れ環境を確定する。実候補は隔離した Kitty 0.32.2 の PNG と Xterm 390 の Sixel。インストール済み VTE は別の検証先に置き換える必要がある。iTerm2、他端末・他 OS の実画面は後続候補。製品のランタイム依存は既存の外側端末の利用を前提にする。内側の検証入力には、既存のセル指定 iTerm2 PNG または Kitty 画像を使える。これにより、独立 TUI に内側 Sixel 用の pixel resize や入力形式の拡張を足さず、外側出力を検証できる。
- 能力検出と無効化の条件、問い合わせの時点、応答とキーの分離、tmux 等での文字継続、実セル寸法の取得・更新・欠落時の扱いを決める。単一の購読が端末の enter より先行する現状を踏まえる。
- 各形式の配置・部分表示・上書き穴・透明画素、レイアウト変化時の消去と復元、TTY 中断時の回収を設計する。既存の行キーと本文矩形を座標の根拠にし、内側の資産 ID を複数ペイン・run で共有する必要があるかと外側の配置 ID の所有を確認する。
- 既存のワイヤ・取引・保持予算に沿って、圧縮画像、復号済み画素、キャッシュ、部分描画と書き込みに使える上限を決める。PNG の検証・復号を担当するモジュールとロック済み依存の利用、形式ごとの処理量も設計で決める。

### 証跡索引

実画面表のファイル名は証跡アーカイブのルートからの相対パス。調査時の元記録は `.git/aidev-notification-fixtures/tui-images-primary/` にある。`fixed-source-hashes.json` は参照した TypeScript の固定 revision とハッシュ、`external-source-index.json` は Kitty 仕様・Xterm 実装の URL とハッシュ、`kitty-buffers-source-index.json` は Kitty の画面・画像実装の URL とハッシュ、`package-index.json` は抽出パッケージの出所・サイズ・SHA256。`root-internal-preflight.md`、`root-external-findings.md`、`internal-anchors.md` に直接確認した箇所と試行の経緯を記録した。 [証跡の説明](evidence/research-observations.README.md) [調査記録一式](evidence/research-observations.tar.gz)

F11・F12 の追加確認は、一次ソースの URL と SHA-256、端末単独対照の実行条件・画素数・画面を証跡にまとめた。製品 R4 の元記録は `.git/aidev-notification-fixtures/tui-images-verification/gui-v3-r4/` にある。 [保持枠の証跡](evidence/xterm-slot-observations.README.md)
