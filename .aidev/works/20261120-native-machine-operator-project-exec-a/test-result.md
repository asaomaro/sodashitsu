# 検証 — 担当ペインからの非対話コマンド

配布用の `0a6442850efbf85a4917b8203e58b58bfbce430c` を別worktreeでcheckoutし、私用HOMEとTMPDIRでreleaseの実行物をビルドした。Rust延べ283件、Node.js SDK 14件、実プロセス結合5種が通過した。依存の取得はオフラインで、外部worktreeの追跡ファイルはクリーン。既存のsmoke設定52件とそのSHA-256を実行後に照合した。 [生ログ](external-machine-operator-project-exec-a-r1.log) [数値とコミットの照合](external-machine-operator-project-exec-a-r1.json)

| 受け入れ条件 | 結果 |
| --- | --- |
| AC1 | Rust・Node.js両SDKの計4実PTYで、Aと同じ相対位置にあるBのディレクトリで起動した。両出力、終了値、期限による回収、Ctrl+Cと明示停止を確認した。空の標準入力、存在しない作業位置、相対位置を偽るシンボリックリンクも検証した。 |
| AC2 | 操作とUUIDが異なる応答を拒否した。開始だけが失われた状態から同じIDで照会し、両SDKとも副作用が一回であった。別のコマンドに同じIDを指定した場合、今回の結果として以前の出力を扱わず、以前の実行を停止できない。 |
| AC3 | 保持ログインの失効、回線の失効と期限、一般ペインと別担当を確認した。Aの通信枠は実SSHチャネルの回収まで保ち、Bの2プロセスが実行中でも別のペインから照会できた。 |
| AC4 | 両SDKの実OpenSSHで応答だけの喪失と回線切断を分けた。切断直前の2つの子の生存を検証し、コマンド自身の期限前に回収した。切断後は新規開始と照会がともに拒否された。 |

ファイルの読み取り・編集と4種類のGit操作、通常HTTPのファイル処理、ブリッジの起動も同じ配布用ビルドで確認した。AとBの新しい起動確認を既存の `scripts/smoke --machine-operator` に登録した。

## 失敗の証跡

開発中の負の対照は [タスク点検の記録](review.md) に記載した。横断再点検後は、実SSH送信直前の固定回線期限の確認を一時的に除き、同じmux試験を再ビルドした。次の失敗を確認し、復元したソースが元ファイルと一致することを `cmp` で確認した。配布用の実装では同じテストが通過した。

```text
running 1 test

thread 'runtime::bridge::mux::tests::physical_poll_checks_deadline_after_acquiring_authority' (1645278) panicked at crates/server/src/runtime/bridge/mux/tests.rs:1058:5:
purged data never reached the physical send boundary
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::mux::tests::physical_poll_checks_deadline_after_acquiring_authority ... FAILED

failures:

failures:
    runtime::bridge::mux::tests::physical_poll_checks_deadline_after_acquiring_authority

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 837 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 起動確認

```text
smoke: pass (exit 0)
```

## 検証範囲

担当ペインの経路と同梱CLIをLinuxで検証した。専用MCPへの公開と実クライアントへの登録は続く作業で扱う。

## 最終レビュー後の負の対照

一時的な未送信を再試行する修正を取り除いてCLIを再ビルドした。二回目の停止を期待した時点で照会が発行され、次の試験が失敗した。

```text
running 1 test

thread 'project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel' (1685377) panicked at crates/sodactl/src/project_exec/linux/tests.rs:145:13:
assertion `left == right` failed
  left: Status
 right: Cancel
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel ... FAILED

failures:

failures:
    project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 30 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

Bの停止時だけ入力照合の拒否を取り除き、Bの実行物を再ビルドした。変更された入力での停止がHTTP 200を返し、実OpenSSH試験が失敗した。双方のソースの復元と一致を `cmp` で確認した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec.py", line 268, in <module>
    main()
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec.py", line 235, in main
    running = process_jobs(bridge, realm, scopes, project)
              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec.py", line 183, in process_jobs
    call(bridge, realm, "cancel", guard, 409)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec.py", line 25, in call
    assert divider and headers.split(b" ", 2)[1] == str(expected).encode(), headers
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: b'HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncache-control: no-store\r\nconnection: close\r\ncontent-length: 235\r\ndate: Fri, 20 Nov 2026 05:32:43 GMT'
```

## 最終レビュー後の再検証

配布用の `af6a8d4821b999e53a23ee494e98379b27585955` で、CLIの実行テスト6件と、A/B両方の実OpenSSH試験が通過した。Aでは両SDKからのCtrl+C、Bでは実行中の子にコマンド・作業位置・期限の不一致を指定した照会と停止12件の拒否を確認した。入力が一致する停止では両方の子を回収した。新しい差分はCLIの停止処理、文書と試験のため、R1のサーバー・SDK・ファイル操作の検証を併用した。 [生ログ](external-machine-operator-project-exec-a-r2.log) [証跡](external-machine-operator-project-exec-a-r2.json)

```text
smoke: pass (exit 0)
```
