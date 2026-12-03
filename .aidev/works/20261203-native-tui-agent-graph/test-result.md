# 検証記録：通常TUIの連携グラフ

## 現在の状態

T1〜T4の実装・関連試験とcross R2が完了した。D13の遅延返信activation修正を含む通常配布pairを、コミット9c623ccfの外部worktreeから正式スモークv3で実行し、一連の全5スクリプトが通過した。独立最終レビューとstrict/台帳受入/main統合はこれから行う。

Rustの重複除外成功は900件（domain93・protocol170・TUI318・server319）。範囲拡張診断で見つかった既存remote-preview失敗1件と環境locator不足のignored8件はD9の通り分離し、900/900の単一スイート通過や全サーバー通過とは扱わない。testメトリクスには診断の失敗も含めpassed=900/failed=1として残す。今回のgraph受入に関わる未解決失敗はなく、既存previewの独立対応をこのグラフ経路の受入へ混ぜない。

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

## T4 通常ペアと統合検証の初回

全作者停止後の `t4-ordinary-candidate-v1`（1855 inputs、SHA `dc9175178c59ae06858d1a41e638e328cb5a9935e87dae46a59b37e651d09743`）を固定。Python構文検査、fmt check通過。通常 `soda`/`sodactl` のrelease buildは246.605秒、exit0。[build](evidence/t4-normal-build-v1.json)・[固定ペア](evidence/candidate-t4-normal-v1.json)。以後のscript修正だけで再buildしない。各実行後にsource hash/mode不変を確認した。

- 旧通常ペアのidentity負対照は3.607秒で実際の別workspace pane IDのassertionに失敗。通常画面の描画と実入力を確認し、新しいgraph APIをsetupに使用していない。[生出力](evidence/t4-ordinary-old-identity-v1.log)。ただし次項の修正版失敗があるため、この準備版だけで負対照を受入済みとしない。最終scriptで旧通常と同じ保存済み修正ペアを再照合する。
- 修正通常ペアの初回positiveは1.711秒、exit1。同じidentity assertionで失敗した。実セルはAgent graph/Current/2ノードの枠を示すが、内部文字・footerがなく、描画完了前の観測の可能性を含め原因未確定。生出力保存と完了観測を足してfixture/製品を切り分ける。[初回出力](evidence/t4-ordinary-positive-v1.log)。この失敗を製品の退行や負対照とは扱わない。
- 配布Vueの関連6件は72.441秒ですべて通過。実際の線描画/設定、同名ペイン識別、独立編集競合、同改訂での実上限、2画面の共有更新をVue自身のDOMと送受信WSで観測。private HOME/XDG/資格なし、PID/net/mount namespaceの環境で固定通常pairを使用した。[出力](evidence/t4-vue-selected-v1.log)。他の全Vue試験を実施したという扱いではない。

T4は継続中。engine追加・部分成功・元タブ消失・clipboard/画像・古いframe入力などはまだ未実施であり、全ACを受け入れていない。

### T4 fixtureの描画完了照合

- v2のfixed positiveは1.414秒、identity assertionで再失敗した。保存したraw TTY SHA `4984b016b85927db59e167d7f23fba04608433c38a2c2f120c625e783227d200` をrootで解析。Currentはoffset6045、完了footer10622の後に次のgraph描画10740が始まり、raw末尾14179はcanvas途中だった。fixtureが完了位置を待ちながら受信buffer全体を解析し、次の途中描画でセルを消していた。完了位置までsliceする試験側の修正とし、製品sourceは不変。[v2](evidence/t4-ordinary-positive-v2.json)
- v3では実pane identityを通過。9.489秒でpause/resume後のEsc待ちが失敗した。raw SHA `a41900e04bd872f10604a09c2c68e0740ebf88bfb2a6c23bb95e2a035e202bb4` の最終セルはCurrent active/Confirm pause allのform。独立WSの保存確認をTTY入力準備完了の代わりに使っていた可能性を調べ、UI自身の完了を待つ同期へ修正中。まだ製品のEsc不具合と断定していない。[v3](evidence/t4-ordinary-positive-v3.json)
- 既存graph CLIの実PTYとstrict wire試験は6.680秒で通過。2つの実PTY、配送とEnter、上限イベント、table/JSON、停止ペイン、削除とlogout、および不正返信・ID・上限の検証を使用。[CLI](evidence/t4-cli-strict-v1.log)

scriptのみの変更をmanifestで照合し、通常pairは同じ保存fileのSHA/modeを検証して再利用した。T4は引き続き未完了。

T4 v4: 1.654秒、exit1。実pane identityは通過したが、resume後の独立WS観測が非text frameで失敗した。`native_ws.py::event` のopcode==1 assertionが発生。これを描画完了のみの問題と推測して変更を重ねず、aidev debug coding R1を開始し、試行履歴なしのfresh Terraへ原因調査だけを委譲。[生出力](evidence/t4-ordinary-positive-v4.log)。source `t4-observe-candidate-v4`（1855 inputs / SHA `c7d22fe365870e9c9f75d11ab91143dc64694da7d099739b77e4646fc5bc86eb`）は実行後不変。全source作者とruntimeは停止。

T4 debug R1（fresh Terra、原因のみ）をrootで一次確認。raw v4に `Current: paused`（offset26010）、`Confirm resume all`（26033）、`Graph is stale; refresh before confirming`（26180）が存在する。フォームの設定readbackだけではgraph channelの同改訂・鮮度を証明せず、次のEnterは正しく未適用として拒否されていた。`forms.rs` のfresh検査、`graph.rs` のchannel鮮度とsettings改訂照合をrootが直読し確認。WSの非text frameについてはclose code未観測で、10ms照会と管理20件/秒上限による切断は有力だが未確定。debug reportはtest_defect/retry/highとしてCLI記録済み。新しいTerra実装contextへUI自身の改訂同期と照会頻度制限の修正を委譲した。製品の安全なstale拒否を緩めない。

T4 v5: 同じ保存済みpairで9.764秒、exit1。TUI自身の完成graph frameで `Current paused` と `Current active` を観測し、停止・再開の問題は解消した。trigger追加は独立WSから保存済み一件を確認したが、TUIの設定再読込み前後に管理接続が閉鎖し、link IDの表示待ちに失敗。raw SHA `b49d366c79c87955cb448f847c506f6dc77a30bc6cb603694df7a8526540723d` の最終画面は `management connection closed or unavailable` / `VIEWER_STATUS_1`。source `t4-sync-candidate-v5`（1855 inputs、SHA `530fd09acff04f474c7649c2961e8a9dea56591df19aa12d85b90fe4a04ca26d`）は実行後不変。[v5](evidence/t4-ordinary-positive-v5.log)。

fresh調査は、現行public設定shapeとform decoderの一致、およびdecode拒否表示がないことを確認。親物理WSのclose codeと要求頻度は未観測なので原因を断定せず、同じpairの診断用透過traceを準備する。通常入口の受入は透過traceなしの実行を別途必須とし、診断を通常入口の合格で代用しない。

T4 trace v6（診断専用、通常入口の合格には数えない）: 同じpairで10.196秒、exit1。全56records、欠落0。TUI親peer2が0.55秒以内に23要求を送り、別枠のpane_ack/pane_inputを除く管理要求が21件。更新id21はrevision3で成功し、その後のgraph_links_get id22に対し実際にclose code1008 / reason closed、EOFを観測。管理20件/秒の既存制限との一致をrootがsource照合した。[監査](evidence/t4-parent-wire-trace-v6-audit.json)・[本文/資格なしのframe記録](evidence/t4-parent-wire-trace-v6-frames.json)。fixtureの自動キー操作に明示的な頻度budgetを設ける。これは入力準備完了の証拠には使わず、引き続き実際の完了セルを確認する。制限緩和や製品の変更は行わない。

T4 v7（proxyなしの通常起動）: 10.483秒、exit1。実pane識別、全体pause/resume、trigger追加・limit2へ編集・削除、shell追加と監督線の保存確認まで進んだ。次のノード選択試験で失敗。rootはraw SHA `d27639b61f7d73e2494a35fb6548f449388ec1ffa9cc3c495ccfa86dc77421fa` の最後の**完成frame**で目的ノードGRAPH_BETAに選択印があることを確認した。fixture chooseが最初の新frame（前操作の描画のことがある）をすぐ次操作の結果と扱い、最後に受けた完成frameを再評価せず失敗していた。またタグ強調の選択印とノード選択を分ける必要がある。実行後source `t4-paced-candidate-v7` SHA `0b0bea6312d666887a97aa8f179b63128056d15eed70f2621d917124e60139e8` /1856 inputsは不変。選択変化を実完成セルから待つfixture修正へ進む。[出力](evidence/t4-ordinary-positive-v7.log)。通過途中の観測をT4全受入とは数えない。

T4 v8: 19.865秒、exit1。通常起動の既存フォームに加え、ノード選択・矢印移動・背景ドラッグ、ライブ窓へのUTF-8/括弧付きpaste/SGRマウス入力、対象の同PID/run保持、窓リサイズ後の最初のgraph frameの寸法と実ボタンhitまで進んだ。最後のボタンから開いたpause formで、見出しだけを待ってEscを送り、入力fenceにより取消が受け付けられなかった。root raw SHA `e74e6fd847eebc352f7784ee02354e29766ff18ae6618d926a24d1788979fb2f` の100×24最終セルはCurrent settingsを表示するpause form。そこでの完成frame待ちを修正する。source `t4-select-candidate-v8` SHA `f8316557e4ea16a6a560301551aae25edea947070da920ce1e85cb3457f00e2b` は実行後不変。[出力](evidence/t4-ordinary-positive-v8.log)。両通常入口の全経路完走はまだ未通過。

### T4 通常2入口の一連の経路を通過

v9は同じ保存済み通常pairで23.713秒、exit0。引数なしの既定private stateと、絶対state-dirの両方で、他workspaceの実pane識別、pause/resume、trigger追加/編集/削除、同じ既存タブへの名前付きshell追加とchild→監督役の線、tag/選択/矢印/背景drag、ライブ窓のUTF-8/paste/SGR入力と同PID/run、window resize後の最初のgraph frame寸法とボタンhitを通過。再表示した窓で実PTYへのW受領を確認した後、Ctrl+B Enterで**通常タブの対象input見出し**とマーカーを確認し、実T受領・同runとTTY復元まで通過した。[実出力](evidence/t4-ordinary-positive-v9.log)。

全source作者停止、候補1856inputs SHA `ccd34ae0b51fcc0bb5b3bb5afbd92ca4e3be8319097b82d3f638607fddca5827` の実行後不変と、保存pairのSHA/mode不変を確認した。scriptのみを修正して同じ配布バイナリを再利用し、再buildしていない。

T4は部分検証のcheckpointであり未完了のまま。engine追加、approval/supervise編集、元タブ消失、接続失効/古い入力、private clipboard/画像、部分成功継続/unknown等の追加検証、最終scriptでの旧通常負対照と同じfixed pair再実行、正式外部worktree、cross/独立最終reviewは残る。全体進捗の受入は増やしていない。

### T4 通常旧版と同一保存済み修正pairの識別回帰

identity-only候補v10（1856 inputs / SHA `0b8723bb6b0bf4bfb752f74017321c12e89b1383a27663bb7162ecdd3282c305`）を固定。同じ試験分岐で旧通常pairは3.176秒で実際の別workspace pane ID assertionに失敗した。通常起動・実入力完了後の識別であり、新graph RPCや旧版にない見出しの待機では失敗させていない。完成graph frameがあればその完了位置までを任意で解析し、旧版に無ければ受信済みの通常画面から実IDを判定する。[旧出力](evidence/t4-ordinary-old-identity-v10.log)。

続けて**同じ保存済み修正通常pair**を同じidentity-only分岐で再実行し、両入口の実IDを確認、5.423秒で通過した。[同じfixed再通過](evidence/t4-same-fixed-identity-v10.log)。両pairのfile SHA/modeを前後検証しsource不変を確認。通常の全操作はv9で別途23.713秒通過している。T4の残る経路は引き続き未受入。

旧通常の実失敗の生出力：
```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/t4-ordinary-v2-artifacts/graph-default-6xon2wfc.tty sha256=e9bb77e89568c14ff42f7ef2b2ca940f40b143175d403474333cef8bd23603e2
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py", line 497, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py", line 489, in main
    run_case(soda, root / 'default', False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py", line 384, in run_case
    graph_start, lines = identity(terminal, (first, second))
                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py", line 314, in identity
    assert any(pane[:8] in line for line in lines), ('graph pane identity', pane)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: ('graph pane identity', '83f75898-6de4-4fac-9c7d-f3520c5b8a41')
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py", line 499, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_graph.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-notification-list-primary/candidate-t2-normal-v2/soda', '--isolated']' returned non-zero exit status 1.
```

## T4 追加経路の実行v11

1859inputs SHA `d660abf54f26c11e2bd50adae6a753a6d31b2a3ae3b1b92ff4b8759c2e224f2b` を固定し、全作者STOP、Python ASTとshell構文を確認後、独立したprivate namespaceで3系統を同時実行。全て終了後source不変を確認した。通常配布pairは再buildせず再利用。

- transportは15.341秒で通過。物理peer/要求IDで保留した設定更新がunknownとなり自動再送されず改訂一回だけであること、window確認前入力と同read開閉tail/分割paste/旧SGR解放の遮断、実child接続の切断後も独立sessionの入力が同じrunへ届くこと、実親session logout/TTY復元/no pane_stop/独立入力継続を確認。[出力](evidence/t4-transport-positive-v11.log)。確認ゲートだけでpost-confirm/pre-paint ACKの証明とはせず、画像経路で別に検証する。
- stateは2.163秒で対象tab表示のassertionに失敗。fixtureは切替後のgenericな選択案内だけを待ち、目的tabが描画された完成frameを待っていなかった。目的tab IDと案内が同一完成frameに出る待機へ修正する。[出力](evidence/t4-state-positive-v11.log)。
- mediaは8.300秒で取消済みclipboard HTTPのsent flag待ちに失敗。実画像frameを停止TTYへ送った間のACKなし、描画・cursor後のmatching peer ACKまでは進んだ。window取消によるHTTP呼出元closeは正常になり得るので、同じclipboard POSTのpeerを識別し「実応答送信」または「該当caller transport終了」を観測する。遅延pathの入力なしと両PTYのbyte照合は維持する。[出力](evidence/t4-media-positive-v11.log)。

### T4 追加経路v12/v13

v12は1859inputs SHA `3aae5bb36bdaa1fcfdac0387d89325e2975bb1eb50500df040fa392be9f23237` を固定し実行後不変。stateの前半は隔離engineの実PTYで作成後開始失敗→同じpaneの明示Continue、第二既存tab・一意UUID・cwd/run/PID/TTY、監督線、supervise上限編集、approval notify→delegate/上限編集/削除、node dragとpanの共有状態不変、実クリック窓入力、小画面復帰と古い解放、元tab閉鎖後の継続を通過した。その後、使用回数caseの開始待機が34.744秒時点で失敗した。実promptはviewport最下行の `›` で、待っていたhelpは表示範囲外だった。[state v12](evidence/t4-state-positive-v12.log)。

media v12は画像write→matching ACK、私有PNGの保留upload呼出元終了と遅延入力なしを通過したが、11.145秒でTTY復元列の固定期待に失敗。root rawの実出力は1049l/25hとVIEWER_STATUS_0。fixtureがcursor visibleを応答し、outerの実hiddenと矛盾していた。専用のquery replyを実hiddenへ修正し、厳密なrestore検査は維持した。[media v12](evidence/t4-media-positive-v12.log)。

v13は1859inputs SHA `026c583b3eff5d21cf8aa462e6630642191f39721c9b9147097478a31a81877d` を固定し、影響caseだけ再実行。usage-onlyは8.851秒で通過。実Codex画面fixtureのworking→idle、別の実PTYへのpaste/CR配送、TUIの0/2→1/2、graph screenと設定改訂の不変を確認。[usage](evidence/t4-usage-positive-v13.log)。mediaは4.311秒で通過し、画像生成・停止TTYでのACKなし・実writeとcursor後ACK、正確なclipboard caller socket終了・両PTYと送信要求の遅延pathなし、同runと厳密なTTY復元を確認した。[media](evidence/t4-media-positive-v13.log)。sourceの実行後不変を確認。前半stateや不変なtransportを重複実行していない。

未完了: forkの実表示/設定候補除外、SSH/fixed入口のgraph拒否、成功するclipboard画像paste、実修飾windowキー、実際の未確定draft取消と同時改訂拒否の追加確認、正式smoke/cross/最終review。T4の全ACをまだ受け入れていない。

### T4 残る入口・成功経路・競合

v14（1860inputs / SHA `a5e902ab5596106ab7641c2101e3a89f94feb7b4ca40045ada4f2225ffd915d5`）: transportは15.941秒通過。未確定pause確認の取消で保存と入力が不変、実親の更新要求を保留中に別sessionで改訂を進め、旧base要求を解放して明示revision_conflictと現在paused/Resume表示、一度だけのUI要求・自動再送なしを観測。その後は既存のunknown/接続cut/logout経路も通過。[transport](evidence/t4-transport-positive-v14.log)。このpause確認を、編集可能テキストdraftの保持を実TTYで検証したという説明にはしない。テキストdraftはTUIの実Form.key単体とVueの実編集競合で確認している。

mediaは3.870秒通過。私有wl-paste PNGから実raw PTYへ届いた正確な保存path・private clipboard-images内のPNG bytes・他PTY不変、CSI-uのAlt+EscとCtrl+Enter、通常タブの対象input見出し/同run、画像write→ACK、clipboard取消とTTY復元を確認。[media](evidence/t4-media-positive-v14.log)。

entry v14はcontrolled forkの実originと編集対象外まで通ったが、13.648秒、終了前に単独Escの処理を待たずQuitを送りform内に残り失敗。完了graph frameを待ってから一度だけ終了するfixture修正とした。[失敗](evidence/t4-entry-positive-v14.log)。v15（1860inputs / SHA `14f2cbad97354d240265dc1ccc619407f6ed021820c72d1a4a80ede5665ba830`）は24.832秒通過。既存のcontrolled Codex fixtureを実PTYと公開preview/start/readinessで起こし、fork originの実線と空の編集可能list、固定pane入口の継続入力/実管理WSのgraph要求0件、private OpenSSH Bへの機器選択とBの実入力/A不変、機器scopeのgraph要求拒否とTTY復元を確認。[entry](evidence/t4-entry-positive-v15.log)。SSHについてTUI自身のWSのgraph要求0件を直接記録したわけではなく、実画面/実入力/同じscopeの拒否/既存source guardを組み合わせる。

各run後source不変、保存ordinary pairのSHA/mode不変を確認。v10の識別比較に用いたbasic scriptはv15までhash/modeが同一であり、旧通常の実assert失敗と同一保存fixed pair再通過は現行の識別入口の証拠として維持する。

## 受け入れ基準の対応（coding終了時、正式smokeとreviewは未実施）

| 基準 | 観測と既存結果 |
|---|---|
| AC1 | basic v9両入口/実ID、state v12の小画面・engine、usage v13の実配送/同改訂、entry v15 fork。64/512/nullable/known-zeroはT1/T3のprotocol/serverと最終セル試験を再利用。 |
| AC2 | basic v9 tag/矢印/背景、state v12 node drag/実click/旧resize解放、共有settings/arrangement不変。 |
| AC3 | basic v9同PID/UTF8/paste/SGR/通常復帰、transport v14 child cut/独立入力/logout、media v14 PNG画像paste。 |
| AC4 | basic trigger CRUD/pause、state v12 supervise/approval CRUD、entry v15 fork除外、transport v14同時改訂拒否/unknown/非再送、Vue6とCLI strict。 |
| AC5 | basic shell+監督、state v12第二既存tab/隔離engine開始部分成功/明示Continue/一意paneとrun、T3 serverのsocket-close所有・重複Add・supervision retryを再利用。 |
| AC6 | transport v14の親/子の別physical peer、切断/資格失効/独立正常client/古いtailなし、T2/T3のscope/run/epoch/期限状態試験。 |
| AC7 | Vue6自身DOM/WSとCLI strict、entry v15固定入口とprivate OpenSSH/同scope拒否。 |
| AC-I1 | basic prefix/段階復帰/legacy代替、media v14実Alt+Esc/Ctrl+Enter、state v12元tabなしの理由。 |
| AC-I2 | transport v14未確定取消/確定後unknownと非再送、state v12部分成功と明示Continue。 |
| AC-I3 | basic keyboard選択/フォーム、state v12未選択keyboard pan/段階Esc、legacy窓キー。 |
| AC-I4 | transport v14 confirm要求保留中の両PTY入力なし、media v14実画像frame/停止TTY/実writeとcursor後の同peer ACK、basic通常復帰の入力。 |
| AC-I5 | transport v14同read開閉tail/分割paste/旧SGR/cut、media v14遅延clipboard破棄と現在窓の正常path、単体split-paste/世代試験。 |

未完了の工程: cross、committed external worktreeでの正式aidev smoke、fresh全体reviewと必要な修正再review、strict、台帳受入/merge。Linux以外、公式vendor CLI自体の新動作、性能をこのworkの新受入とはしない。旧previewの範囲外失敗1件とignored8件はD9の通り別記を維持。

## 正式起動確認 v1（未通過）

コミット07d57588の外部worktree `/tmp/sodashitsu-graph-smoke-07d57588` で正式 `aidev smoke` を実行した。1860source inputsと505runtime inputs、root/WT HEAD、同一保存配布pairのhash/modeが前後不変、configの完全復元を確認。正式入口はbasic両起動とstate前半を通過したが、usageの状態待ち中に外側PTYを読まずbufferが詰まり、実TUIが `outer terminal I/O failed` / VIEWER_STATUS_1で終了した。aidev exit4、66.449秒（runner全体70.689秒）。[正式出力](evidence/formal-smoke-v1.log)・[全入力/復元監査](evidence/formal-smoke-v1.json)。正式入口のpassとは扱わずtest→codingへ戻す。

rootはraw `graph-usage-yhx4khac.tty` SHA `db115597023416543f131de1c42af213a536e9ed3d15b8cfaf847d48c2e388f7` の最終画面・実write失敗を確認した。usage fixtureの3.2秒/1.2秒sleepとdelivery predicate待ちの間も唯一のouter readerを回す必要がある。製品のwrite期限を緩めたり待機上限だけを延ばしたりしない。

正式smokeの生出力：
```text
smoke: 20261203-native-tui-agent-graph
$ cd /tmp/sodashitsu-graph-smoke-07d57588 && ./scripts/smoke --tui-agent-graph
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok isolated engine in real PTY: failed start then continue same pane, run and supervisor
ok TUI graph caught up: Supervise, 0/3
ok supervise edit and fresh graph limit
ok TUI graph caught up: 2 links
ok TUI graph caught up: Approval, 0/2
ok TUI graph caught up: 1 links
ok approval create, edit mode and limit, delete through TUI forms
ok node drag and unselected pan keep shared settings and arrangement
ok click opens the selected live PTY; drag only moves the node
ok small graph recovery, stale release and closed origin stay in graph
ok actual graph pane identity
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/formal-smoke-v1/artifacts/graph-usage-yhx4khac.tty sha256=db115597023416543f131de1c42af213a536e9ed3d15b8cfaf847d48c2e388f7
Traceback (most recent call last):
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py", line 390, in <module>
    main(binary, usage_only)
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py", line 380, in main
    usage(soda, Path(directory) / 'case')
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py", line 363, in usage
    lines = completed_graph(terminal, after,
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py", line 40, in completed_graph
    end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter window Tab select'
Traceback (most recent call last):
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py", line 392, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/candidate-t4-normal-v1/soda', '--isolated']' returned non-zero exit status 1.
smoke: fail (exit 1)
```

D12修正後のusage-only v16は7.919秒、exit0。実0/2→1/2/同改訂/実paste-CRと既存待ち上限を維持し、サンプリング中も単一readerでouter TTYを読み続けた。[再通過](evidence/t4-usage-positive-v16.log)。1860 inputs SHA `75834989ee2de2ae366f63122ab3e4016b60a3ee05e1a99d75dd19bca8f46fa5` の実行後不変を確認。source変更はこのfixtureのみで、通常配布pairを再buildしていない。正式smoke v2はこれから行う。

## 正式起動確認 v2（未通過）

修正コミットdeb0464fを同じdetached外部WTへ反映し正式smokeを再実行。1860 source/505 runtime/HEAD/binary不変とconfig完全復元を確認。basic両入口、state全経路とusage同改訂配送まで通過したが、transportの保留した旧update応答の解放直後にEscでgraphへ戻る箇所で失敗した。aidev exit4、80.570秒（runner81.536秒）。[全入力/復元監査](evidence/formal-smoke-v2.json)・[正式出力](evidence/formal-smoke-v2.log)。

rootのraw SHA `8d1fe3a4a96690e540ef4d680c6eac66f72ec64e9c615d476135278e76011a07` の最終セルはsettings/Pause/outcome_unknown/Current paused/Confirm resume all。rootはshow_graphのreplyループが、Form.replyがid違いで無視した返信でもfirst=trueにし、write_overlayによる入力フェンス再設定を行い得ることを一次sourceで確認。試験順序で回避せず、期限切れ旧返信の副作用の有無をfresh contextで原因調査してから修正する。

正式smokeの生出力：
```text
smoke: 20261203-native-tui-agent-graph
$ cd /tmp/sodashitsu-graph-smoke-07d57588 && ./scripts/smoke --tui-agent-graph
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok isolated engine in real PTY: failed start then continue same pane, run and supervisor
ok TUI graph caught up: Supervise, 0/3
ok supervise edit and fresh graph limit
ok TUI graph caught up: 2 links
ok TUI graph caught up: Approval, 0/2
ok TUI graph caught up: 1 links
ok approval create, edit mode and limit, delete through TUI forms
ok node drag and unselected pan keep shared settings and arrangement
ok click opens the selected live PTY; drag only moves the node
ok small graph recovery, stale release and closed origin stay in graph
ok actual graph pane identity
ok real delivery changes graph 0/2 to 1/2 without settings revision
ok actual graph pane identity
ok TUI graph caught up: Current active
ok TUI graph caught up: Current active
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/formal-smoke-v2/artifacts/graph-transport-_i8hzxu5.tty sha256=8d1fe3a4a96690e540ef4d680c6eac66f72ec64e9c615d476135278e76011a07
Traceback (most recent call last):
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_transport.py", line 263, in <module>
    main(binary)
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_transport.py", line 169, in main
    lines = close_to_current_graph(terminal, 'Current paused')
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph.py", line 194, in close_to_current_graph
    return current_graph(terminal, after, *expected)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph.py", line 184, in current_graph
    end = terminal.until(GRAPH_HELP, cursor, timeout=remaining)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter window Tab select'
Traceback (most recent call last):
  File "/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_transport.py", line 265, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/tmp/sodashitsu-graph-smoke-07d57588/scripts/smoke_terminal_agent_graph_transport.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/candidate-t4-normal-v1/soda', '--isolated']' returned non-zero exit status 1.
smoke: fail (exit 1)
```

## T3 旧返信の不要なactivationを修正（v17）

全作者STOP後root整形6.322秒、fmt check5.144秒通過。1860inputs SHA `3e73c26bae644351387e0ec761c83bfa643690bd4b890cfdef278ded5e3bf362` を固定。関連TUI graph45件は59.512秒で通過し、TUI unique318、qualified Rust unique成功900件となった。既存preview失敗1件・ignored8件は分離を維持。

旧呼出元の無条件activation policyをproduction helperへ一時復元し、新しいstateful Form回帰の実assert失敗（exit101、42.329秒）を確認。[実出力](evidence/t3-late-negative-old-policy-v17.log)・[復元監査](evidence/t3-late-negative-old-policy-v17-audit.json)。コンパイル/setup失敗ではない。helper自体は今回の抽出であり、旧helperをそのまま戻したとは主張しない。

source bytes/modeを完全復元しfull manifest照合後、**同じ保存済み修正test binary** SHA `c32e97ddc84d20d5608e76410466496eed14133e9f03107a376a83daf46fc452` /0755で対象1件0.003秒、関連45件0.184秒を再通過。前後のbinary hash/mode不変を確認。[対象](evidence/t3-late-fixed-replay-exact-v17.json)・[関連](evidence/t3-late-fixed-replay-graph-v17.json)。この単体は実Formとcallerのactivation判断を通るが、実input decoder/write_overlayそのものは通らない。通常配布pair再buildと実TTYで別に検証する。

旧policyによる実失敗の生出力：
```text
running 1 test

thread 'view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input' (2463730) panicked at crates/tui/src/view/tab/graph/forms.rs:1419:9:
an ignored old reply must not activate the overlay
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... FAILED

failures:

failures:
    view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 317 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T4 遅延返信修正後の通常配布ペア（v18）

D13製品修正後に通常配布pairを224.299秒で再build。soda SHA `3a2b002b27cdf7b885539637e9c719160e7082dcdabf7e2f020db31b95dfc642`、sodactl SHA `389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96`、両方0755。作者STOP、1860 source inputs SHA `e5c423bf853212b36db20788a84d074afeb673fb135dac2e630b7cb6eaeef54a` の前後一致、pairの実bytes/mode一致を確認。

実TTYの遅延・競合・確認前入力・接続切断・資格失効経路は17.019秒で通過。unknown後の正当なsettings読戻しについて、Current pausedとConfirm resume allを含む完成frameを確認してから、保持した旧Update返信を解放する。旧返信解放後にEscを送り、グラフへの復帰を実際に観測する。通常起動と明示state-dir起動の一連のグラフ操作も23.649秒で通過。これは固定修正pairの実TTY正例であり、旧pairを用いた決定的負対照とは呼ばない。

[build](evidence/t4-normal-build-v18.json)・[pair](evidence/candidate-t4-normal-v18.json)・[実TTY通信](evidence/t4-transport-positive-v18.json)・[通常入口](evidence/t4-ordinary-positive-v18.json)。正式外部worktreeスモークはこのpairで別途実行する。

t4-transport-positive-v18 の実出力：
```text
ok actual graph pane identity
ok TUI graph caught up: Current active
ok TUI graph caught up: Current active
ok TUI graph caught up: Current paused
ok graph window confirmation and transition input boundaries
```

t4-ordinary-positive-v18 の実出力：
```text
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
```

## 正式起動確認 v3（通過）

コミット `9c623ccf507c96d3d4d25cbe04e7f76facec30e8` の別worktreeから正式 `./scripts/aidev smoke` を実行。通常入口両方、state/usage、transport、media、entryの全5スクリプトが通過した（runner103.610秒、起動wrapper113.519秒）。1860 source inputs、505 runtime inputs、両HEADとv18通常配布pairのbytes/modeが前後一致し、root設定も完全復元した。[正式出力](evidence/formal-smoke-v3.log)・[固定と復元の監査](evidence/formal-smoke-v3.json)。

上記AC対応表のbasic/state/transport/media/entryはこの最新pairでも一続きに再通過。Vue6とCLI strictは無変更のserver/protocolを検証した既存結果を再利用する。独立最終レビューは別contextで行う。Linux以外・性能・公式vendor CLI新動作をこのworkで受け入れない。D9の旧preview失敗とignored8は引き続き既知の範囲外として残す。

```text
smoke: 20261203-native-tui-agent-graph
$ cd /tmp/sodashitsu-graph-smoke-07d57588 && ./scripts/smoke --tui-agent-graph
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok isolated engine in real PTY: failed start then continue same pane, run and supervisor
ok TUI graph caught up: Supervise, 0/3
ok supervise edit and fresh graph limit
ok TUI graph caught up: 2 links
ok TUI graph caught up: Approval, 0/2
ok TUI graph caught up: 1 links
ok approval create, edit mode and limit, delete through TUI forms
ok node drag and unselected pan keep shared settings and arrangement
ok click opens the selected live PTY; drag only moves the node
ok small graph recovery, stale release and closed origin stay in graph
ok actual graph pane identity
ok real delivery changes graph 0/2 to 1/2 without settings revision
ok actual graph pane identity
ok TUI graph caught up: Current active
ok TUI graph caught up: Current active
ok TUI graph caught up: Current paused
ok graph window confirmation and transition input boundaries
ok actual graph pane identity
ok actual graph pane identity
clipboard: cancelled caller transport closed
ok graph-window image write before ACK and delayed clipboard cancellation
ok actual graph pane identity
ok TUI graph caught up: 2 nodes 0 links / fork 1
ok controlled fork fixture: real origin drawn, excluded from editable links
ok fixed-pane entry keeps real input and does not open graph
ok private OpenSSH remote entry denies graph and keeps input on B
smoke: pass (exit 0)
```

## 着地判定

正式v3・独立最終指摘0・strict OKを確認し、AC12件を受入済みにした。固定基準・重み・元noteを変更せずT8.18.graph-tui一件だけを受入へ変更し、台帳checkと前回比較（kind=progress）が通過。重み率82.32683982683983%、139/225、完全受入45/67。Linux以外・遠隔graph・性能は据置。利用者の継続指示によりPR不要、task履歴を保持したno-ff main統合とpushを行い、次の未受入利用経路へ継続する。
