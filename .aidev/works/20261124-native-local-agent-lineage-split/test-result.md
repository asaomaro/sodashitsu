# 試験結果 · 実行中のペインから分割して起動した子の連携線

## 実PTYの待機経路

最初に、親子の保存中でも端末の入力とACKが進むことを調べた。内部へ直接保存を置いた候補は通常操作を別の待ちへ流す予約を取っていなかった。修正前の出力。

```text
thread 'runtime::ws::graph::tests::lineage_tests::auto_lineage_first_report_publishes_one_revision_without_stopping_live_input' (1382936) panicked at crates/server/src/runtime/ws/graph/tests/arrangement_tests.rs:57:6:
ordinary PTY input and its display must complete while arrangement is held: Elapsed(())
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1323 filtered out; finished in 2.66s
```

既存の発行予約で先に通常入力の経路を切替え、連携線の3件と既存のGit worktreeの8件を実PTYと物理WSで確認した。

## 同じ配布CLIでの対照

実端末で実行資格を変えたときに新しい端末は作られなかった。通常管理で分割した別のペインは、最初のhookを送っても親子の線を作らなかった。連携記録を使わない旧固定版に同じスクリプトを使うと、子のhook後の確定改訂を受信できず失敗した。

```text
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 113, in <module>
    exercise(Path(directory), shlex.quote(str(Path(sys.argv[2]).resolve(strict=True))))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 97, in exercise
    while (packet := observer.event()).get("event") != "graph_settings_changed":
                     ^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 75, in event
    opcode,data=self.frame();assert opcode==1
                ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 68, in frame
    header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
           ^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 53, in exact
    part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
TimeoutError: timed out
```

現在の配布候補では同じ3経路が通過した。

```text
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
ok graph lineage: same-run CLI split and child hook published one confirmed revision
```

## 固定版の起動と受け入れ基準

固定候補 `a6fedbedfda3fb67b3d420545df738e218362267` のRust92件、配布CLIと実PTYの3経路を確認した。配布バイナリを作った候補と固定候補の製品ソース、マニフェストとVueの資産は差分なし。隔離作業ツリーで aidev smoke を通した。

- AC1。現行runの個別資格と通常管理セッションを照合した。選択中のペインと分割元を分け、管理側の通常分割は親子の線を作らないことを確認した。
- AC2。子が自身の実PTYの資格で最初のエージェント開始を報告するまで線を追加しない。親の実行が替わった場合は追加しない。
- AC3。既定の監督と承認通知を一つの確定改訂で返した。既存の親や逆の線、上限、利用者の線削除、保存結果不明の読戻しを検証した。
- AC4。配布CLI、普通の管理WebSocket、実PTYで固定版を試した。保存中の端末入力とACKを進め、同じ配布CLIで旧固定版の結果が来ないことも確認した。

```text
test result: ok. 69 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 1.24s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 129 filtered out; finished in 0.01s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 68 filtered out; finished in 0.03s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1325 filtered out; finished in 0.25s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1323 filtered out; finished in 1.19s
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
ok graph lineage: same-run CLI split and child hook published one confirmed revision
1c31406507968a68a94cb8fc5c0589ea23f26594a776103f817006a81f091645  /tmp/soda-vue-revision-refresh-acceptance.rCKrJd/soda-fixed
0fbaf29bcde8aad273f112f50c6355385126aae7951ccd5c993f0f7945a3714a  /tmp/soda-vue-revision-refresh-acceptance.rCKrJd/sodactl-fixed
smoke: pass (exit 0)
```

## 保存と初回報告の負の対照

- 固定候補 `a6fedbed` に停止を挟む試験だけを適用した。保存開始後に現行の親の停止を受理してから保存を再開すると、設定改訂が0から1へ進み、空であるべき設定を変更した。ログは `/tmp/soda-split-lineage-acceptance.T96j8Po0/stale-save-negative.log`。
- 同じ固定候補の隔離作業ツリーで、報告を待たず分割直後に自動追加するよう一時変更した。実PTYをまだ報告していない子に監督線と通知線が現れ、空の配列を確認する試験が失敗した。ログは `/tmp/soda-split-lineage-acceptance.T96j8Po0/early-link-negative.log`。二つの変更は元に戻した。

初回報告の再結線と置換時の失効を含む実PTY4件は通過した。実行の一覧と確定は固定候補で再検証する。

## 置換時の認可と通常報告を含む固定版

固定候補 `9edef83e` の対象試験はRust97件と配布CLI・実PTYの3経路、計100件が通過した。先に受理した通常報告に自動線の候補があるときだけ同じ処理のまま端末用の別経路を開く。保存操作を再度キューに積まない。書き換えの瞬間に親または子が無効なら一件も追加しない。通常報告、Copilotの報告、待機枠と現行報告の交代も確認した。

```text
test result: ok. 69 passed; 0 failed
test result: ok. 13 passed; 0 failed
test result: ok. 6 passed; 0 failed
test result: ok. 1 passed; 0 failed
test result: ok. 4 passed; 0 failed
ok graph lineage: a management split and its first hook report did not add lines
ok graph lineage: an expired or foreign run claim did not create another terminal
ok graph lineage: same-run CLI split and child hook published one confirmed revision
smoke: pass (exit 0)
```

周辺のペインサーバー試験を広く実行すると187件通過、7件除外、リモートプレビュー2件が失敗した。失敗は `pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper` と `pane_preview_open_timeout_waits_for_an_admitted_acceptance`。候補で各2回、置換変更前の固定候補 `da968f61` で各2回、同じ待機用の `Timeout` と `SendError` で失敗した。該当のプレビュー試験と実装に候補間の差分はない。対象試験と広域試験の記録を区別した。生ログは `/tmp/soda-split-lineage-acceptance.T96j8Po0/` の `t5-broad-smoke.log`、`t5-exact-smoke.log`、`preview-neighbor-{candidate,baseline,baseline-r2}.log` にある。

```text
called `Result::unwrap()` on an `Err` value: Timeout
called `Result::unwrap()` on an `Err` value: SendError { .. }
test result: FAILED. 187 passed; 2 failed; 7 ignored
```

レビューで、無作為に生成したrun UUIDを送る対照の成功表示を `a non-current run claim did not create another terminal` に揃えた。固定候補の同じバイナリで実PTY3経路を再実行し、すべて通過した。
