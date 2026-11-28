# 検証結果

## 最終候補の検証集計

固定 v5 の TUI153件、未変更部分の固定 v3 の端末11件・server3件、実端末・TTY16ケース、既存TUI7スクリプトが成功した。異なる粒度の内訳を保持し、同じケースの再確認は重複加算しない。正例は合計190、意図した負対照は別に2条件。過去のコンパイル・整形・試験・負対照の失敗と修正過程は下に残す。

- AC1: pass — 実 Kitty と明示 Xterm Sixel の通常・単一・分割で対応する nonce と画像色・座標を確認。
- AC2: pass — 実 PTY の同 run への入力、切替と各復帰後の受付、閲覧専用の無入力を確認。
- AC3: pass — 左右の画像、片側の更新、穴・上書き、zoom、内側が静止した外側 resize 後の画像復帰を確認。
- AC4: pass — 同 run の再購読・再接続、交代・終了と画像の退避、呼び出し元への復元を確認。Xterm の長い明示 Sixel の画像保持は D12 の端末側制限として観測値を記録。
- AC5: pass — 既定 Xterm・off・tmux の画像なし購読と操作、不正・欠落・予算後の文字継続、故障した TTY の ACK 抑止を確認。
- AC6: pass — 関連試験・コミット済み外部起動が成功し、cross と別コンテキストの独立最終レビューの残指摘0。
- AC7: pass — 既存端末描画と投影の関連試験で履歴・削除・通常/代替のセルを確認し、実端末の可視範囲と画面復帰を確認。

## 起動確認（コミット済みの別 worktree）

候補コミット `3548449d` の `/workspaces/sodashiitsu-rust-tui-images-smoke-3548449d` から、同じ固定 v5 を使う。全実端末スイートの再実行を避け、通常の新規 smoke 入口の実 TTY 画像・ACK の起動ケースに絞った。`SODA_TEST_TUI_IMAGES_ACK_ONLY=1` を明示しており、外部 worktree で全15実端末ケースまで行ったとは主張しない。root の一時 smoke 設定は元バイト列へ戻し cmp0 と SHA を保存した。

```text
smoke: 20261128-native-tui-inline-images
$ cd /workspaces/sodashiitsu-rust-tui-images-smoke-3548449d && ./scripts/smoke --tui-inline-images
inline image evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-images-verification/outside-3548449d/gui/run-e00728ff8876f79b61ec74c8
ok TTY image ACK fault case
smoke: pass (exit 0)
```

## 未検証の穴と既知の制限

- 既存の追加キーの実 Xterm 検証は xdotool 不足で未実施。製品ケースへ到達する前の2回の環境停止を記録。今回の実端末の通常キーと既存7本・単体の成功を、追加キー全数の成功とは扱わない。
- 対象は Linux と実測した Kitty0.32.2 / Xterm390 の構成。他OS・他端末・全画像命令、SSH選択、TUI本文履歴操作、正式な資源比較は対象外。既定 Xterm の Unix 接続の購読を直接捕捉しておらず、明示接続の購読と通常起動の実画面・入力を分けて記録した。
- 明示 Sixel の反復描画は Xterm390 の共有保持枠から通常画面の画像を失わせる場合がある。既定 Xterm を文字表示にし、この制限を利用文書へ記載した。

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

### 関連試験の環境不足

Xvfb を設定した再実行は、次の必要物 `xdotool` が環境に無いため製品のキー検証より前に停止した。`related-v5-after-input` の元出力と終了を保持する。extended_keys の実 Xterm による追加キー検証は未検証として明示し、未変更の入力実装に対して新たな依存の導入や広い再実行を増やさず、残る cycle/tab/input/reconnect を続ける。今回追加した実端末15ケースと TUI153件の成功を、この未検証の代わりに全数合格と呼ばない。

```text
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_extended_keys.py", line 67, in xterm
    assert binary and xdotool, "xterm and xdotool are required"
AssertionError: xterm and xdotool are required
```

## D12 後の固定候補 v5

- 整形 exit 0、TUI **153 passed / 0 failed / 0 ignored**、製品 `cargo build --release --locked -p sodashitsu-server --bin soda` exit 0。
- 正例 `soda` の SHA-256 は `cdaccdd6e99449d64992c4eaf4412f773361bb42094b4b0c6c70b65df178a7f0`。TUI の正例バイナリも保存した。全ソースの SHA と各コマンド・終了・元出力は candidate-v5 にある。
- D12 は TTY の初期候補の条件を変え、Projection・端末・サーバーの画像処理は変えていない。未変更の端末描画11件と server inline_png 3件は固定 v3 の成功を使い、同じ全体試験を重ねない。欠落画像の負対照も既存結果を保持する。

### ACK 負対照 R1 の対象取り違え

最初の ACK 負対照はタブ側の `write_then_ack` を変更したが、実 TTY の故障ケースは `--pane` の単一 viewer を起動していた。そのため変異した関数を通らず成功した。主担当が双方の実装と起動引数を直接確認し、単一 viewer の実 `write_snapshot` をその ACK の後へ移す変異へ修正する。試験の失敗条件を緩める修正は行わない。R1の生ログ・終了・バイナリ・ソース復元 cmp0 は negative-ack-v5 に保存した。

```text
negative 0
ok TTY image ACK fault case
    assert observed.returncode != 0, 'early ACK mutation escaped the actual TTY test'
AssertionError: early ACK mutation escaped the actual TTY test
```

このR1を意図した欠陥の検出成功には数えない。正例バイナリは保全し、共有 target の製品バイナリとソースを正例へ戻した。

### ACK 負対照 R2 と既存関連試験の完了

単一 viewer の実 `write_snapshot` を ACK の後へ移した変異では、同じ TTY の出力停止試験が次の意図した条件で exit1となった。ソースを保存物と cmp0で復元し、同じ保存済み正例 v5 で同ケースが exit0。共有 target の `soda` も正例 SHA へ復元した。negative-ack-v5-r2 に全コマンド・元出力・終了・変異バイナリ SHA・復元結果を保存した。

```text
negative 1
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_inline_images.py", line 139, in tty_ack_fault
    assert len(trace.data) == stopped_at and not tap.acked(gate), 'image ACK preceded TTY write'
AssertionError: image ACK preceded TTY write
positive 0
ok TTY image ACK fault case
OK negative ACK before actual TTY write; positive source/binary restored
```

viewer のケース別購読確認へ修正後の正例、および input・cycle・tab・tab_input・reconnect・tab_reconnect の **既存7スクリプトはすべて exit0**。viewer の実測は D13 に記録し、旧総数の失敗は保持した。製品を変えない試験修正のため、この7本と固定 v5 で判定し、同じ全単体・製品 build は追加しない。
- 実端末と既存 TUI の関連起動は、この同じ固定 v5 で実行中。まだ T3・全体受け入れの完了とはしない。

既存の viewer 検証は各操作・復元の検査を進み、最後の総購読回数で exit 1。生ログと終了は related-v5 に保存した。製品不具合か、接続前に端末準備を行う今回の順序変更で検査の前提が変わったかはまだ確定していない。新しい Terra コンテキストで原因を点検し、実回数を記録する診断を準備する。

```text
$ /usr/bin/python3 scripts/smoke_terminal_viewer.py candidate-v5/soda
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 684, in main
    assert methods.count("pane_subscribe") == 11 and methods.count("pane_ack") >= 4
AssertionError
```

## 固定 v5 の実端末結果

通常 `./scripts/smoke --tui-inline-images` は exit 0。実 Kitty 6ケース、実 Xterm 9ケースと、実 TTY の描画停止による ACK 順序1ケースを完了した。ログ・実画面・nonce・入力記録・購読コマンドは gui-v5-r1/run-806e54c6cfdba3657b6b4149 に保存した。

- Kitty の通常起動・明示入力・閲覧・分割・off・tmux を確認した。Xterm は明示 Sixel の通常起動・入力・閲覧・分割・短い1 commit、既定文字表示の通常起動と明示ペイン、off・tmux を確認した。
- Xterm の短い独立ケースは画像付き commit の ACK が1件だけで、終了後も呼び出し元の赤画像と緑文字が残った。長い明示 Sixel の通常起動は赤0画素となり、緑文字が復元され TUI の青は消えた。D12で明記した外側端末の制限と一致する。主担当は実際の両終了画面を確認した。
- 既定 Xterm の通常起動で本文と同じ run への入力、終了後の赤画像・緑文字を確認した。Unix 接続のためそのケースの購読と出力バイトは直接観測していない。別の既定 Xterm の明示接続で画像フラグなしを確認し、通常起動の画素と合わせて判定した。
- 主担当は Kitty の通常起動の左右の青・赤と対応する nonce、Xterm の既定文字画面も直接確認した。画素の合格だけで入力可能と扱わず、段階ごとの実 PTY 受信記録を使用した。

既存関連検証の input は exit0。次の extended_keys は製品の条件より前に、root の実行ラッパーへ隔離 Xvfb パスを設定し忘れたため exit1 となった。出力は related-v5-after-viewer に保存し、環境を設定した新しい出力先から残りの関連試験を実行する。成功した input は繰り返さない。

```text
$ /usr/bin/python3 scripts/smoke_terminal_extended_keys.py candidate-v5/soda
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 46, in x11
    assert binary, "Xvfb is required (or set SODA_TEST_XVFB)"
AssertionError: Xvfb is required (or set SODA_TEST_XVFB)
```
