# 検証結果（実行中）

## Coding 中の初回凍結候補 v1

主担当の一次資料・固定実装・依存の直接照合、T1/T2 のソース独立点検後、全実装・試験ソースを凍結して既存 release target で検証した。まだ test 工程の承認・製品受け入れではない。

- `cargo fmt -- --check`: exit 0。
- `cargo test --release --locked -p sodashitsu-tui --message-format=json`: compile exit 101。テスト本体は未実行。他の関連試験と製品 build は実行せず停止。
- 生ログ・終了コード・コマンド・凍結ソース SHA は `.git/aidev-notification-fixtures/tui-images-verification/candidate-v1/` に保存。CLI 起動・完了の tool 応答 JSON も保存した。

初回コンパイル失敗の原出力（lib と lib test の重複診断は生ログに残す）:

```text
error[E0061]: this function takes 2 arguments but 1 argument was supplied
   --> crates/tui/src/view/tab/history.rs:952:25
    |
952 |         let mut panes = super::projections(&next);
    |                         ^^^^^^^^^^^^^^^^^^------- argument #2 of type `&tty::Terminal` is missing

error[E0283]: type annotations needed
   --> crates/tui/src/tty.rs:244:53
    |
244 |             owners.iter().map(|(_, ids)| ids.len()).sum()
    |                                                     ^^^ cannot infer type of the type parameter `S` declared on the method `sum`

error: could not compile `sodashitsu-tui` (lib test) due to 3 previous errors; 1 warning emitted
```

projections の既存履歴復帰 caller への Terminal 引数、sum の usize 型、変更で未使用となった import を実装担当へ修正依頼した。既存 vendor の STANDARD 未使用 warning は今回変更せず記録する。

## Coding 中の凍結候補 v2

v1 のコンパイル修正後に新しいソースハッシュを保存して再検証した。整形チェック exit 0、TUI はコンパイルを通過し、148 成功・4 失敗で exit 101。失敗は追加 TTY 試験 fixture が必要な O_NONBLOCK を設定せず ReadyFd を作ったことによる。関連 server／terminal と製品 build は未実行。生ログ・終了と tool 応答は candidate-v2 に保存した。

```text
---- tty::tests::pane_image_candidates_respect_other_panes_ownership stdout ----
thread 'tty::tests::pane_image_candidates_respect_other_panes_ownership' (3229961) panicked at crates/tui/src/tty.rs:1143:59:
called `Result::unwrap()` on an `Err` value: Kind(InvalidInput)

---- tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup stdout ----
thread 'tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup' (3229956) panicked at crates/tui/src/tty.rs:1102:41:
called `Result::unwrap()` on an `Err` value: Kind(InvalidInput)

---- tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored stdout ----
thread 'tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored' (3229963) panicked at crates/tui/src/tty.rs:1223:59:
called `Result::unwrap()` on an `Err` value: Kind(InvalidInput)

---- tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final stdout ----
thread 'tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final' (3229962) panicked at crates/tui/src/tty.rs:1177:59:
called `Result::unwrap()` on an `Err` value: Kind(InvalidInput)

test result: FAILED. 148 passed; 4 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.42s
```

コンパイラの未使用 Result warning から、suspend_for_switch の cleanup 失敗を履歴・fork の既存 caller が扱わない点も確認した。fixture 修正とともに、実装担当へ全 caller の伝播を依頼した。VisibleBody の不要な保存フィールドと、置換済みの TTY 終了判定の未使用関数も整理する。これらはまだ修正・検証中である。

## 凍結候補 v3 の関連単体と製品 build

修正した source/test を再凍結して、同じ既存 release target と locked 依存で検証した。すべて exit 0。正例のテストバイナリ・製品を上書きされない保存先へコピーし、実行コマンド・ソースとバイナリの SHA を manifest に保存した。

```text
TUI:
test result: ok. 152 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.42s
terminal-render:
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
server-inline-png:
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1447 filtered out; finished in 3.24s
DONE soda-build 0
FIXED_CANDIDATE /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-images-verification/candidate-v3 4272d9e31c2428c56b09dcc8cfdb628ecd5790c54c5e3d9ffcfe0e3ca6bf76bd
```

成功は関連単体166件。全 Rust workspace／全OS の一括検証ではない。既存 vendor と今回未変更の server の warning は生ログに残す。

## 実端末 R1（固定 v3）

通常の `./scripts/smoke --tui-inline-images` を固定 v3 の製品で実行し、exit 1。先頭の実 TTY 出力停止による ACK 順序試験は完了し、続く実 Kitty 入力用ペインで青画像・前後 nonce 文字・穴の印まで観測した。消去後の印領域の比較で止まり、後続ケースは未実行。

```text
AssertionError: partial image marker has no visible pixels: [19, 57, 52, 90], 0
```

主担当が保存した初回・穴・消去の実画面を直接確認した。穴と消去の2枚はともに `_HOLE` 行と `X*` の同じ画面であり、青画素ゼロという条件が穴の時点で成立して、消去の実描画前に撮ったものだった。fixture を修正し、旧矩形の印に対応する画素差が現れるまで消去画面を再取得する bounded 待機にした。nonce・commit・ACK の対応は維持する。製品ソースとバイナリは変更せず、単体・製品 build は繰り返さずに実端末を再検証する。R1 の生ログ・終了・commands JSON・TTY記録・画像は gui-v3-r1 以下に保存した。

## 実端末 R2（固定 v3）

印の実画面待機修正後、同じ固定製品で再実行した。Kitty 入力用ペインの印の消去、再描画、代替画面と通常画面の切替、再接続を通過し、最後の HTTP stop の `assert status == 200` で exit 1。初稿が応答 body を捨てていたため、この R2 の HTTP ステータス値自体は残っていない。後続のシナリオは未実行。

主担当は一次実装を直読し、setup 用 WebSocket は初期画面を自動 ACK するが、後続の更新を読まなくなると新しい未 ACK 取引が3秒で期限切れになり、接続の権限も終了する点を確認した。専用の隔離 fixture で、初期表示だけを読み終えて待機する対照と、後続出力を発生させたまま読まない対照を調べた。後者でのみ古い接続 ID が失効し、同じ cookie の新しい接続を使うと停止できた。

```text
{"phase": "unread-update-after-3.5s", "status": 401, "body": {"error": {"code": "authentication_required"}}}
{"phase": "fresh-state-authority", "status": 200, "body": {"exit": {"code": null, "group_signal_error": false, "io_drained": true, "leader_reaped": true, "signal": 15, "timed_out": false}, "stopped": true}}
```

fixture は stop 直前に同じ試験用 cookie で新しい WebSocket と state_read を行い、その有効な接続 ID を使うよう修正した。stop の実 status/body を JSON に保存し、匿名 assert も改めた。表示の合否は引き続き実 GUI と対象 viewer の commit/ACK で判定する。製品ソース・固定バイナリは変えていない。補助診断の最初の実行は隔離ネットワークの lo 未起動で setup 失敗し、lo を上げた後に対照を実行した。その失敗・対照とも tool 応答を保存した。

## 画像欠落の負対照

正例 v3 のテストバイナリを保存した上で、graphics 欠落時にだけ以前の画像を持ち越す変更を projection の製品条件へ入れ、関連する一件だけを release/locked で再ビルドして実行した。

```text
running 1 test
test projection::tests::missing_graphics_clears_previously_drawable_image ... FAILED

thread 'projection::tests::missing_graphics_clears_previously_drawable_image' (3285220) panicked at crates/tui/src/projection/tests.rs:895:5:
assertion failed: current.graphics().is_none()

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 151 filtered out; finished in 0.00s
```

Cargo exit 101。前提の表示確認ではなく、欠落後の画像消去条件で期待どおり失敗した。source を finally で復元し、保存した正例 source との cmp exit 0。同じ修正済みの保存テストバイナリでその一件を再確認した。

```text
running 1 test
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 151 filtered out; finished in 0.01s
```

正例 exit 0。再確認の一件は全152件の成功に重複加算しない。製品 soda は変更せず、負対照の全ログ・終了・比較とバイナリ SHA は negative-missing-v3 に保存した。

## 実端末 R3 と通常起動の入力同期診断（固定 v3）

R3 は Kitty の明示入力・閲覧・分割タブを完了し、通常起動の zoom 復帰で次の原出力により exit 1。画像だけでなく右ペインの見出しも無いことを主担当が実画面で確認した。

```text
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_inline_images.py", line 653, in default_scenario
    pixels(evidence, label + '-unzoom-red', (255, 0, 0))
AssertionError: private fixture deadline
```

aidev debug の新しいコンテキストの原因点検と別の実装コンテキストの診断 driver を使い、製品を変えずに通常起動の状態・入力・実画素を観測した。zoom 後の入力到達を確認してから unzoom を一度送ると、右の赤画像・見出しと zoomed_pane_id=null を観測した。入力受付と画面表示の区別は D11 に記録した。通常入口 fixture に段階ごとの固有の無害なキーで実入力到達を待つ条件を追加し、遅延した前段階のキーや別 run の入力と取り違えないようにした。R3 と診断の生出力・時系列・画面はそれぞれ gui-v3-r3 と zoom-diagnostic-v3 に保存した。

## 実端末 R4 と Xterm の保持枠（固定 v3）

R4 は Kitty の6シナリオ、Xterm の明示入力・閲覧・分割タブを完了した。Xterm の通常起動でも zoom・復帰・overlay・タブ移動・ワークスペース選択・終了を通過し、終了後に呼び出し元の赤画像が戻らず exit 1。後続の Xterm off/tmux は未実行。

```text
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_inline_images.py", line 721, in default_scenario
    pixels(evidence, label + '-caller-after', (255, 0, 0))
AssertionError: private fixture deadline
```

主担当は Xterm390 の graphics.h の MAX_GRAPHICS=16 と graphics.c の get_new_graphic、erase_graphic、pixelarea_clear_displayed_graphics を直接確認した。消去は画素を消すがスロットを無効にせず、全スロット使用時の再利用は両バッファの最小 charrow の画像を選ぶ。通常画面の画像も候補になる。

Sodashitsu を一切起動しない別の実 Xterm390 で、通常画面の赤画像と、代替画面での青画像の反復描画・消去を比較した。1回では元の赤が残り、20回では赤が無くなった。両方とも通常画面の緑文字は現れ、TUI 相当の青画素は消えている。

```text
transmissions=1: before red=144; alternate blue=144; after red=144, blue=0, green=226
transmissions=20: before red=144; alternate blue=144; after red=0, blue=0, green=226
product_started=false (both cases)
```

source の URL と SHA、端末だけの producer・生出力・画像は coding-xterm-source-index.json と xterm-slots-diagnostic-r2 に保存した。最初の補助 probe はカーソルが画像に重なり青画素の閾値を下回ったため停止し、カーソルを画像外へ移す修正を加えてこの対照を実行した。その失敗記録も保存した。外側端末の枠を上回っても呼び出し元画像を保持できるという設計の前提を、上流で再点検する。製品の画像処理を変更して green にする操作は行っていない。

## D12 再検証の整形停止（候補 v4）

主担当が scoped rustfmt に誤って edition 2021 を指定したため、workspace の edition 2024 によるチェックで停止した。単体試験・製品 build は開始されていない。元出力・終了と source manifest は candidate-v4 に保存した。

```text
$ cargo fmt -- --check
Diff in /workspaces/sodashiitsu-rust/crates/tui/src/tty.rs:5:
 use rustix::{
-    fs::{fstat, open, Mode, OFlags},
+    fs::{Mode, OFlags, fstat, open},
DONE fmt 1
```

正しい edition で同じ一ファイルを整形し、新しい凍結候補 v5 を作る。既存の失敗候補を上書きしない。

## D12 後の固定候補 v5

- 整形 exit 0、TUI **153 passed / 0 failed / 0 ignored**、製品 `cargo build --release --locked -p sodashitsu-server --bin soda` exit 0。
- 正例 `soda` の SHA-256 は `cdaccdd6e99449d64992c4eaf4412f773361bb42094b4b0c6c70b65df178a7f0`。TUI の正例バイナリも保存した。全ソースの SHA と各コマンド・終了・元出力は candidate-v5 にある。
- D12 は TTY の初期候補の条件を変え、Projection・端末・サーバーの画像処理は変えていない。未変更の端末描画11件と server inline_png 3件は固定 v3 の成功を使い、同じ全体試験を重ねない。欠落画像の負対照も既存結果を保持する。
- 実端末と既存 TUI の関連起動は、この同じ固定 v5 で実行中。まだ T3・全体受け入れの完了とはしない。
