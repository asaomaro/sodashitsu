# 検証 — 操作元の担当から接続先の本文を読む

## Bの専用通信

旧11件を含む専用通信の15件が通過した。読取りID、run、依頼、相対位置の共通相関、閉じた文書、64KiBのエスケープ本文とパスの限界を確認した。要求・応答のDebugで本文、引受と運用内部runを伏せる。

開発用出力が通常のrun UUIDを含む修正前は追加の回帰試験が失敗した。

```text
running 1 test
test machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim ... FAILED

failures:

---- machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim stdout ----

thread 'machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim' (1792510) panicked at crates/tasks/src/machine_operator/project_read.rs:204:9:
assertion failed: !format!("{decoded:?}").contains(&request.query.run_id.to_string())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## Bの現行プロジェクト

Bの対象3件と追加指示回帰15件が通過した。別Actor・別run・別claim、越境リンクと上限超過を拒否した。取得後に物理PJを置き換えると本文を捨て、同じ場所に元のPJを戻しても古い権限を採用しなかった。最終の物理照合だけを外すと、置換後にも本文を含む応答を返して失敗した。

```text
running 1 test
test runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project stdout ----

thread 'runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project' (1831792) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2183:23:
called `Result::unwrap_err()` on an `Ok` value: ProjectRead(Reply { query: Query { workspace_id: Id(726b4cc4-75fb-4e37-a44b-c399b4347bf0), request_id: Id(6735f690-a14b-4f5d-9854-a03d589e6d1e), run_id: PromptRunId([redacted]), read_id: Id(c92f494d-bba0-4962-bbcc-0562475a6b34), path: Path(RelativePath { bytes: 8, .. }) }, text_bytes: 16 })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 790 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## Aの対象実行と枠の回収

Aの対象9件は成功した。Bで本文取得後に呼出元を取り消した場合と、Aの応答送信後でRelayのチャネル回収を止めた場合を別々に観測した。Relayの通信タスクが枠を保持しない時は、Bの処理中にも本来は拒否する3件目を受け付けた。

```text
running 1 test

thread 'runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty' (1892676) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:186:5:
assertion failed: matches!(broker.project_access(target), Err(Error::Busy))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (1892683) panicked at crates/server/src/runtime/tasks/tests.rs:26:59:
called `Result::unwrap()` on an `Err` value: Disconnected
test runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 790 filtered out; finished in 0.22s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 実行内ソケットとCLI

最終の接続先本文コーデック2件、B側本文経路3件、AとBの起動・現行runの対象9件が成功した。実ソケットで現行の担当から本文を受け、通常pane、形式不正な本文、二件目の要求を拒否した。最大本文はローカルのJSON往復でも確認。受付時刻から8秒の期限をAのソケット・RelayとCLIで適用する。

## 隔離した実OpenSSHと同梱CLIの事前検証

開発用の実A/B・実OpenSSH・実PTYとRust CLIで、RustとNode.jsの各拡張から二つずつ起動した。Aの作業ディレクトリにも同名の別内容を置き、4つのPTYでBの64KiBテキストだけを返した。run・capability違い、通常環境、相対パスと上限違反、追加行、停止、元拡張ペイン終了、物理PJ置換と復元、管理操作による回線停止を拒否した。

```json
{"actual_open_ssh_project_read": true, "sdk_runs": ["rust", "node", "rust", "node"], "utf8_bytes": 65536, "stopped_pane_denied": true, "closed_app_denied": true, "physical_replacement_denied": true, "disconnected_denied": true}
```

## 隔離した配布用ビルド

コミット `5f9d2e0` を切り離した作業ツリーと専用HOMEで起動した。aidev smokeのRust 68件に加え、同じコミットの `json` 機能で実行内通信のRust 8件を確認した。Node.js SDK 14件、実プロセスの結合4種が通過した。既存の連続追加指示、起動承認、SSHブリッジを再確認した。 [起動確認](external-machine-operator-project-read-r1.log) [証跡](external-machine-operator-project-read-r1.json) [実行内通信](external-pane-invocation-protocol-r1.log)

- AC1 現行runからのみ本文を受け、通常ペイン・不正なcapability・別run・停止を拒否した。承認画面を閉じた後も元のログインを更新せず使用し、物理接続の停止で利用できなくなった。
- AC2 Bの同じActor・引受・実行・元アプリを確認し、プロジェクトの差し替え中と復元後に本文を返さない。取得後の物理照合を省くと追加の回帰試験が失敗した。
- AC3 日本語の相対パス、エスケープが必要な64 KiB、上限超過、越境、追加行、待ちの期限、取消中・回収中の同時処理枠を確認した。
- AC4 同梱Rust CLIは実行内ソケットを使い、Bの専用Operator経路で本文を取得する。通常HTTPとterminal-client bridgeには受け口が無いことを確認した。
- AC5 実A/B・システムOpenSSH・PTYと両SDKで4ペインを検証し、AとBに同名の別内容がある場合にもBだけを返した。ペイン・アプリ・物理PJ・回線の失効を確認した。

```text
smoke: pass (exit 0)
```

## レビュー後の回帰確認

Aの現行runを送信直前に停止し、Bに要求が届かないことを確認した。Bの読み取りと最終照合の各処理を止めて、合わせて2秒の期限で応答を破棄した。起動確定応答を保留した状態で初回CLIと同じソケット要求を開始し、確定後に同じ要求で成功した。修正を個別に外すと、それぞれ対応する試験が次の理由で失敗した。

```text
thread 'runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty' (1995567) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:367:32:
B read was started after A's run stopped
```

```text
thread 'runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project' (1995617) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2189:14:
B exceeds the shared two second project IO limit: Elapsed(())
```

```text
thread 'runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty' (1999034) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:173:5:
the first CLI request must wait for the original finish acknowledgement
```

## 配布用再検証の失敗の証跡

修正後のRust 76件とNode.js 14件、新規の実OpenSSH本文読み取り、既存の連続追加指示は通過した。以前からある起動承認スモークでは、Aを再起動して6本目のSSH接続を確認するところで試験用リレーがエラーを報告した。

```text
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_machine_operator.py", line 554, in <module>
    main()
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_machine_operator.py", line 527, in main
    assert not peer.errors
           ^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1)
```

同じ配布用コミット `4d7ba7f` と修正前の開発用バイナリで、試験用リレーのエラーを表示できる状態にして起動承認スモークをそれぞれ単独実行した。どちらも再起動後の6本目のSSH接続まで通過し、リレーのエラー表示はなかった。最初の失敗の原因は特定できていない。製品コードに変更を加えず、同じ配布用コミットで起動確認全体をやり直す。

## 修正を含む配布用ビルドの合格

隔離したコミット `4d7ba7f` の再実行でRust 76件、Node.js SDK 14件と実プロセス結合4種が通過した。4つの担当で初回CLIを再試行せずに成功し、2秒の期限・停止後の未送信・起動確定の待機を確認するRust回帰を通過した。既存の起動承認では同じ再起動と6本目のSSH接続まで通過し、試験リレーのエラー表示はなかった。 [最初の再検証](external-machine-operator-project-read-r2.log) [合格ログ](external-machine-operator-project-read-r3.log) [合格証跡](external-machine-operator-project-read-r3.json)

```text
smoke: pass (exit 0)
```

## 取り付け前の受付・物理送信・公開期限の回帰

実PTYの起動直後と、Bが起動を確定する前を個別に止め、最初の要求が同じrunで待機し、そのまま本文を受け取ることを確認した。muxの試験では認可が成功した直後にrunを閉じ、最初の物理書き込みを呼ばず、別チャネルは継続した。Bは処理完了済みでも絶対期限を過ぎた結果を拒否する。対応する修正を外した3試験はいずれも次の出力で失敗した。

```text
thread 'runtime::bridge::mux::tests::run_revocation_between_authorization_and_physical_poll_discards_the_unsent_frame' (2090887) panicked at crates/server/src/runtime/bridge/mux/tests.rs:1028:5:
purged data never reached the physical send boundary
```

```text
assertion `left == right` failed
  left: Ok("late")
```

```text
thread 'runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty' (2090928) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:172:5:
the first CLI request must wait for the reserved PTY to attach
```

## 物理送信と起動境界を含む最終配布用ビルド

隔離したコミット `6e18de3` でRust 94件、Node.js SDK 14件、実プロセス結合4種が通過した。Rustの件数にはSSHのmux 15件とWebSocket中継2件を含む。実OpenSSHではRust・Node.jsの拡張から起動した4ペインが、起動直後に一度だけ同梱CLIを呼んでBの64 KiBを取得した。失効後の拒否、既存の連続追加指示・起動・再起動・ブリッジも通過した。 [生ログ](external-machine-operator-project-read-r4.log) [証跡](external-machine-operator-project-read-r4.json)

```text
smoke: pass (exit 0)
```

## 自然終了時の回収とゲート

実PTYを自然終了させ、制御受信機の予約を保持して回収処理を止めた。制御チャネルが閉じて所有タスクが回収中のままでも、実行と送信ゲートは失効した。所有者の通常のチャネル閉鎖だけからゲートの閉鎖を外し、最後のDropでは閉じるようにすると、回収中にゲートが開いた状態を観測して失敗した。

```text
test runtime::panes::owner::tests::natural_pane_eof_closes_the_send_gate_before_draining_controls ... FAILED
natural EOF left the physical send gate open during drain
```

隔離したコミット `b45cba1` の配布用ビルドでRust 105件、Node.js SDK 14件、実プロセス結合4種が通過した。自然終了と中断を含むPTY所有タスクの11件を追加し、起動直後の読み取り、元の接続先の失効、既存の追加指示とブリッジをもう一度確認した。 [生ログ](external-machine-operator-project-read-r5.log) [証跡](external-machine-operator-project-read-r5.json)

```text
smoke: pass (exit 0)
```
