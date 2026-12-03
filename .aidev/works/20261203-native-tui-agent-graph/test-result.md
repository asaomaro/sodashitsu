# 検証記録：通常TUIの連携グラフ

## 現在の状態

T1・T2の実装とT3の線/追加フォーム・受付済み処理の実装を関連試験で確認した。T1はrootが追加で見つけた縦配置の線を追補するため再開し、T4の通常binary実TTY・Vue/CLI/SSH・負対照・正式smoke、crossと独立最終レビューは未完了。work全体と台帳のグラフ利用経路は未受入。T3の範囲拡張diagnosticにはpreviewの既存失敗1件とlocator不足の8ignoredを明示し、全サーバー試験通過とは扱わない。

## T1 backend中間候補

- author版：1849 inputs、manifest `c7e665c04a01b146c240afb189f71a5e980f1bd6036676b2c0167415b979ab1b`。
- root `cargo fmt`：exit0、5.797秒。 [実行記録](evidence/t1-backend-format-v1.json)。--allは使用していない。
- 整形後：1849 inputs、manifest `ecf3829b2b417f48a84faf2e60971d066fbd8b1fd5225dd1de5709d207b36610`。
- `cargo fmt -- --check`：exit0、20.007秒。[記録](evidence/t1-backend-fmt-check-v1.json)。
- `cargo test --release --locked -p sodashitsu-protocol -p sodashitsu-domain -p sodashitsu-server --features sodashitsu-protocol/json --lib graph`：exit101、520.687秒。domain90/90、protocol3/3、server120/122通過（並列実行）。[記録](evidence/t1-backend-tests-v1.json)・[生ログ](evidence/t1-backend-tests-v1.log)。失敗は既存の `graph_approval_waiting_for_a_working_target_is_cancelled_by_source_resolution`（期待resolvedに対しsource_changed）と `graph_manual_placement_accepts_all_sixty_four_current_panes_on_one_socket`（arrangementがunavailable）。コンパイルは成功した。
- ソース不変更・同じserver試験binaryで上記2件だけを直列で実行：2/2通過、7.694秒。[記録](evidence/t1-backend-failure-isolation-v1.json)・[生ログ](evidence/t1-backend-failure-isolation-v1.log)。関連試験のunique件数は215件で、初回213通過/2失敗→失敗2件の単独通過。初回全体通過とは記録せず、並列時の競合の可能性を最終結合検証に引き継ぐ。旧版負対照の代わりにはしない。
- fmt後の1849 inputsを試験後も再照合し、不変を確認した。TUIの未接続layout/freshness部品はまだmod宣言されず、この試験で検証した扱いにしない。

試験中は全source authorを停止し、product sourceを変更していない。実行終了・source不変確認後、同じT1のTUI結線を再開する。既存のrelease targetを再利用する。コンパイル・setup失敗を負対照にせず、通常binaryの旧実identity失敗と同じ保存済み修正版再通過はT4で行う。

## T1 canvas候補v1

- 全author停止。整形後1850 inputs、manifest `39f537377b28f1def1b8390d937ed6bcf7cbfd6b6ea099f0d4107b11ec62fd14`。試験終了後source不変を再照合した。
- `cargo fmt` exit0、7.302秒。`cargo fmt -- --check` exit0、8.361秒。
- `cargo test --release --locked -p sodashitsu-tui --lib`：exit0、66.334秒、**296/296通過**。 [記録](evidence/t1-canvas-tui-tests-v1.json)・[生ログ](evidence/t1-canvas-tui-tests-v1.log)。通常バイナリ実TTYの受入ではない。
- 独立T1点検R1で、左側宛先への線がノード内部を横断し矢印が切り離される問題を指摘。修正後は影響する描画試験と未実行のserver送出検査を確認する。

## T1修正候補v2

- author停止、root整形後1850 inputs、manifest `9886960ccff83ec6e636d82732b99c62f789572b60b20e937f3a0f3397cd34c6`。
- `cargo fmt` exit0、5.040秒。`cargo fmt -- --check` exit0、10.949秒。
- `cargo test --release --locked -p sodashitsu-tui --lib graph`：exit0、49.617秒、26/26通過。[記録](evidence/t1-canvas-tui-tests-v2.json)・[生ログ](evidence/t1-canvas-tui-tests-v2.log)。左右の接続端・ノード描画後のfork/線、child0/256+、App、拡張キーの入口とタグを含む。全体296件通過から新規3件が加わり、TUIのunique通過は299件。
- 独立T1再点検R2は指摘0。サーバー送出検査変更後の `--lib graph_screen -- --test-threads=1` は実行中。T1完了check/commitはまだ行わない。通常binaryによる実TTY受入はT4で行う。

### T1確定結果

- server `--lib graph_screen -- --test-threads=1`：exit0、427.890秒（リリースビルドを含む）、2/2通過。[記録](evidence/t1-canvas-server-tests-v2.json)・[生ログ](evidence/t1-canvas-server-tests-v2.log)。閉じた送出型・parameterなし・knownzeroと物理grant失効後の公開停止を確認。
- 実行後の1850 inputsを再照合し、上記v2 manifestから不変。
- T1はTUI299件＋backend215件＝514のunique関連ケースを確認した。backend初回2失敗と同一binary単独通過の履歴は上記の通り残す。新しい送出検査を通る2件は修正後も再通過した。単一の514件連続実行が通ったという意味にはしない。
- 独立T1点検R1の1件を修正し、R2は0件。元タブ消失・窓の実入力先などの通常binary受入はT4へ引き継ぐ。

## T2ライブ窓候補v1

- author停止、root整形後1851 inputs、manifest `f55b0880b0237f22897e2f6500b1e85fccea471a6351803a547b1a9d72c1944c`。全実行終了後にsourceの不変を確認。
- `cargo fmt` exit0、5.480秒。`cargo fmt -- --check` exit0、5.947秒。
- `cargo test --release --locked -p sodashitsu-tui --lib`：exit0、56.759秒、303/303通過。[記録](evidence/t2-window-tui-tests-v1.json)・[生ログ](evidence/t2-window-tui-tests-v1.log)。通常CRと修飾窓操作、legacy代替、同一batch・分割paste、window領域のhistory座標、描画世代/target/buffer/寸法の遅延所有と送信済み押下の照合を含む。
- server差分なしのためbackend試験を繰り返さない。T2 taskcheckR1実施中。実TTY・画像/clipboard・同PIDはT4で確認し、この単体試験だけで受入にしない。

### T2修正候補v2・確定結果

- 窓戻り直後にlayout/epochを失効させ、外側loopの最新size取得へ戻す。全author停止、1851 inputs、manifest `cd20e60c965e143b9e2b52ea8d6b57ddb55ad4816dca615904e567b842ce3e5e`。実行後source不変を確認。
- `cargo fmt` exit0、5.286秒、`cargo fmt -- --check` exit0、5.924秒。
- `cargo test --release --locked -p sodashitsu-tui --lib graph`：exit0、48.281秒、30/30通過。[記録](evidence/t2-window-tui-tests-v2.json)・[生ログ](evidence/t2-window-tui-tests-v2.log)。v1全体303件から新規なし、TUI uniqueは303件。
- 独立T2点検R1の1件を修正、R2指摘0。窓resize→close直後の最新graph描画・mouse hitを含む実TTY操作はT4で観測する。描画中リサイズ・資格/transport・画像/clipboardは単体試験だけで受入にしない。

## T3候補v1

- 両作者STOP後、root整形。1854 inputs、manifest `d082b8cd89555f44e37ec9e16d1dda4a7033c2987896065db14c32ee7795aaa1`。実行終了後source不変を確認。
- fmt exit0 6.407秒、fmt check exit0 8.806秒。
- `cargo test --release --locked -p sodashitsu-protocol -p sodashitsu-domain -p sodashitsu-tui --lib`：exit0 73.862秒、domain93/93、protocol170/170、TUI315/315、合計578/578通過。[記録](evidence/t3-libraries-tests-v1.json)・[生ログ](evidence/t3-libraries-tests-v1.log)。
- 独立T3R1で同sessionの未使用options更新不能を指摘。サーバーgraph試験は実行前のreleaseコンパイル中だったため、自分が起動したhelperのCargo/rustc子だけを検証してSIGTERMで停止した（100.187秒、exit -15）。[停止理由と対象](evidence/t3-server-graph-tests-v1-cancel.json)・[実行記録](evidence/t3-server-graph-tests-v1.json)・[生ログ](evidence/t3-server-graph-tests-v1.log)。**試験失敗、負対照、server検証済みとは扱わない**。後続storage/operator/caller試験はこの実行では開始していない。

### T3サーバー候補v2

- 未受付optionsの同owner置換を修正。両作者停止、root整形後1854 inputs、manifest `154584848ba35ff96d4c676e02d7d13cd4bae9d662fe61cca7f9b8ce216b8095`。全実行後source不変を確認。fmt exit0 6.729秒、fmt check exit0 6.771秒。
- graph：137/137通過、826.811秒（リリースビルド430秒＋試験394.90秒）。storage：53/53通過、37.475秒。operator：129通過/8 ignored、264.196秒。caller：21通過/1失敗、実行記録と失敗証跡は下記。フィルター間の重複を除くserverは **319通過・1失敗・8 ignored**。[集計とcase名](evidence/t3-server-results-v2.json)。
- ignored 8件はNode/SDK example/CLI実行file locatorを要する既存の別surface。通過や今回のgraph受入に含めない。
- callerの1失敗は既存remote-previewのcaller終了/close競合試験。今回の固定bin単独でも同じ3秒fixture待機で再現し、**今回より前の保存済みserver試験bin**でも同じ失敗を再現した。保存binのSHA/mode、当時manifestと今回のpreview実装・試験の両file SHAが一致することを確認。[control出所の照合](evidence/t3-caller-prior-binary-audit-v2.json)。現在mainの再ビルド結果と取り違えない。新graphの退行とは分けた範囲外の既知失敗として残し、全サーバー試験通過とは書かない。
- T3独立R1のnonce1件を修正、R2は0件。rootの追加一次照合では、pending Add中のEscでform.operationを消し既知の後着receiptを不明扱いにするUI境界を確認したため、T3完了check/commit前に局所修正とTUI再検証を行う。

## 失敗の証跡（coding中の範囲拡張診断）

現在candidateのcallerフィルターの生出力は [full log](evidence/t3-server-caller-tests-v2.log)。同じ保存binで1件だけ再実行したコマンドと生出力：

```text
target/release/build/sodashitsu-server/aa233ad3e935e66a/out/sodashitsu_server-aa233ad3e935e66a runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper --exact --test-threads=1 --nocapture

running 1 test
test runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper ... 
thread 'tokio-rt-worker' (2412636) panicked at crates/server/src/runtime/panes/preview/preparations/offers_state.rs:89:18:
called `Result::unwrap()` on an `Err` value: Timeout
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper' (2412634) panicked at crates/server/src/runtime/panes/tests/preview_offers_ws.rs:1036:27:
called `Result::unwrap()` on an `Err` value: SendError { .. }
FAILED

failures:

failures:
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1518 filtered out; finished in 3.07s

```

```text
.git/aidev-notification-fixtures/desktop-actions-primary/t1-integrated-v3-screen-reset-server-tests runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper --exact --test-threads=1 --nocapture

running 1 test
test runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper ... 
thread 'tokio-rt-worker' (2413376) panicked at crates/server/src/runtime/panes/preview/preparations/offers_state.rs:89:18:
called `Result::unwrap()` on an `Err` value: Timeout
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper' (2413373) panicked at crates/server/src/runtime/panes/tests/preview_offers_ws.rs:1036:27:
called `Result::unwrap()` on an `Err` value: SendError { .. }
FAILED

failures:

failures:
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1492 filtered out; finished in 3.03s

```

### T3 UI境界修正v3・確定結果

- pending mutation中のEscは画面を閉じ、不変の操作を保持する。phase/reasonは利用者向けの表示へ変更。1854 inputs、manifest `e89319730bf94480ab061173593ddf1e07eef25420e7575a2af441588dec46e9`。server候補v2からのsource差分はforms.rsだけと照合し、backendの関連結果を再利用した。
- fmt exit0 5.166秒、fmt check exit0 15.987秒、TUI `--lib graph` 43/43通過 55.424秒。[記録](evidence/t3-tui-tests-v3.json)。新規1件が加わりTUI uniqueは316件。domain93/protocol170/TUI316/server319のunique成功ケースは898件。範囲外既存失敗1件/ignored8件と、実TTY未実施の境界は別記のまま。
- 回帰の負対照: 元候補v1の**実際のForm.key関数だけ**を一時復元し、新しい試験を残してreleaseで再ビルド。`escape_during_add_closes_without_losing_payload_or_late_receipt` が実際に1件のアサーション失敗となった（45.646秒）。コンパイル・setup失敗ではない。[生ログ](evidence/t3-ui-negative-old-key-v3.log)・[関数/復元照合](evidence/t3-ui-negative-old-key-v3-audit.json)。
- 固定済みtest実行file SHA `f47246a1b5343fca37e62b5fa27806931b9020b7a094e06610893d93d0c64018`、mode0755を再実行の前後で確認。[出所](evidence/t3-ui-fixed-test-binary-v3.json)。ソースをbyte/modeとも復元しfull manifest不変確認後、**同じ保存済み修正test実行file**で対象1件通過0.003秒、関連43件通過0.204秒。[対象再通過](evidence/t3-ui-fixed-replay-exact-v3.json)・[関連再通過](evidence/t3-ui-fixed-replay-graph-v3.json)。再buildした別fixed実行fileへすり替えていない。
- T3 taskcheck R1のnonce更新不能1件は修正、R2は0件。root追加のEsc・表示差分はD10に従いcross/独立最終reviewで点検。実TTYでのフォーム閉鎖後job継続・同run・部分成功・通常入口はT4で観測する。

負対照の実コマンドと失敗末尾（全出力は上記log）：
```text
/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib escape_during_add_closes_without_losing_payload_or_late_receipt -- --nocapture

running 1 test

thread 'view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt' (2416530) panicked at crates/tui/src/view/tab/graph/forms.rs:1325:9:
assertion failed: close && command.is_none() && fence
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... FAILED

failures:

failures:
    view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 315 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T1 縦配置の追加回帰検証

- 最終セルで上下・部分重なり・端だけの重なりを検証。関連44/44通過、fmt check通過。full source 1854 inputs SHA `2d3b47cfad76b86fb8bd8aec87c5dab0e03e5b123d7694f4571c6a835e4d1978` を前後照合。TUI unique317件、既存の範囲限定結果を含めunique成功899件。実TTY受入はT4で実施する。
- 実際の旧 `connection_ports` 関数だけを復元し、新試験のアサーション失敗を確認。コンパイル・setup失敗ではない。修正版sourceのbytes/modeを完全復元した。[負対照と復元](evidence/t1-vertical-negative-old-ports-v1-audit.json)
- 保存済みの同一修正test実行file SHA `3ebd2f62670b07b2384e9cf440809c8b9c8b7b18e41efb5660f8cb17c105904d` / mode0755を前後検証。対象1件と関連44件を再実行し通過。[対象](evidence/t1-vertical-fixed-replay-exact-v1.json)・[関連](evidence/t1-vertical-fixed-replay-graph-v1.json)。再ビルドした別の修正版へ置き換えていない。D10の通り追加差分はcrossと独立最終reviewへ引き継ぐ。

旧関数による実際の失敗末尾（全出力は[生ログ](evidence/t1-vertical-negative-old-ports-v1.log)）：
```text
running 1 test

thread 'view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells' (2421248) panicked at crates/tui/src/view/tab/graph.rs:914:25:
assertion `left == right` failed: edge crossed node at 19,4
  left: '-'
 right: ' '
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... FAILED

failures:

failures:
    view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 316 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```
