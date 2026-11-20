# 検証 — 担当ペインのMCP実行

配布用 `bdcb53298fd00f12ca9647ea29675668a3a08ed6` を外部worktreeの私用HOMEとTMPDIRでreleaseビルドした。sodactlのRust82件、共通JSONのRust9件、Node.js SDK14件、MCP・既存CLI・B単独の実OpenSSH3種が通過した。両ログの証跡と、復元後のsmoke設定52件のSHA-256を照合した。 [実行ログ](external-machine-operator-project-exec-mcp-r1.log) [実行証跡](external-machine-operator-project-exec-mcp-r1.json) [JSONテストのログ](external-machine-operator-project-exec-mcp-r1-json.log) [JSONテストの証跡](external-machine-operator-project-exec-mcp-r1-json.json)

| 条件 | 結果 |
| --- | --- |
| AC1 | stdinの初期化、応答ID、通知、重複キー、入力の深さ・ノード・サイズ、最大出力のフレームを検証した。 |
| AC2 | 同じ実行IDを使い、開始・照会・停止の結果を、別々のJSON-RPCリクエストIDと対応づけた。 |
| AC3 | 通常の実PTYの開始と、別担当による元のIDの照会・停止を拒否した。取消通知とstdioの終了後もBの子は生存し、元の担当が明示停止して回収できた。 |
| AC4 | 両SDKの4実PTYで検証した。応答を失った後も同じ回線で開始済みを確認し、副作用一回と正常終了を確認した。SSH切断は別の生存中の子で起こし、期限前の回収と、初期化できる旧PTYからの新規開始拒否を確認した。 |

既存の `scripts/smoke --machine-operator` にMCPの実OpenSSHシナリオを登録した。従来のCLIとBの試験も同じコミットで再実行した。

## 失敗の証跡

初回の証跡集計で、共通JSONの試験をライブラリ内部のフィルターに指定して0件となり、集計スクリプトの検査が失敗した。sodactl、Node.js SDK、実OpenSSHの実行は通過した。共通JSONは同じ配布用コミットで統合テスト `--test native_json` の9件を追加で実行した。

```text
Traceback (most recent call last):
  File "/tmp/soda-native-machine-operator-project-exec-mcp-external.py", line 80, in <module>
    assert len(tests) == 9 and sum(tests[:8]) >= 82 and tests[8] > 0 and proof['node'] == 14
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

## 起動確認

```text
smoke: pass (exit 0)
smoke: pass (exit 0)
```

## 検証範囲

Linuxの担当ペインで起動する同梱stdio MCPの実行操作を検証した。ファイル・Git・スキル・メモの公開とエンジン起動時の自動登録は個別に扱う。

## 最終レビュー後の負の対照

封筒が不正な場合に常にIDをnullにする形へ一時的に戻し、該当テストを再ビルドした。読み取れるIDが失われて失敗した。復元したコードが退避前と一致することを `cmp` で確認した。

```text
running 1 test

thread 'work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch' (1752894) panicked at crates/sodactl/src/work_mcp/tests.rs:290:9:
assertion `left == right` failed
  left: Null
 right: String("bad-method")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch ... FAILED

failures:

failures:
    work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 36 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

## 最終レビュー後の再検証

配布用の `773ab94a5445d1591b783c22f832f5c43037ea3d` でMCPのRust6件と、両SDKの4実PTYを使用する実OpenSSH試験が通過した。不正封筒でも読み取れたIDを保持し、コマンドの中継を行わないことを検証した。サーバー、SDK、既存CLIの経路はR1の検証を併用した。 [生ログ](external-machine-operator-project-exec-mcp-r2.log) [証跡](external-machine-operator-project-exec-mcp-r2.json)

```text
smoke: pass (exit 0)
```
