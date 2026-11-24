# 試験結果 · 分岐先の起動状況

状態判定2件が通った。期待する同一のClaudeを800ms以上空けて再確認し、確認入力待ちと観測欠落で安定判定をやり直す。30秒と2分の期限、別種類・別instance・前面からの消失を区別した。全体15件のログは `/tmp/soda-fork-retirement-and-readiness.log`。

実PTYで起動コマンドの書込みが確定したときだけ、同じ操作UUIDと子runを持つ確認を登録した。書込みは実際に行われても受領を取り去った場合は登録しない。起動、開始、監視登録、周辺の会話と連携線の全15件が通った。独立点検は指摘0件。ログは `/tmp/soda-fork-readiness-registration-fixed.log`。

通常管理WebSocketの照会を別の接続から実行し、既知の操作・子を正確に返した。余分な会話ID、別run、結果不明の操作を拒んだ。現行runへの応答を止め、その子を別の管理接続から停止したとき、古い準備結果は公開されず、次の照会で子の終了が返った。対象・周辺15件が通過。独立点検は指摘0件。ログは `/tmp/soda-fork-readiness-management.log`。

## 配布版の負の対照

起動のみを持つ固定 `43784253` では、実フックによる元の確認と起動を通過した。子の状態を新しい管理WebSocketで読もうとすると接続が閉じた。ログは `/tmp/soda-fork-readiness-old-negative.log`。

```text
ok agent fork: real hook and strict management preview
AssertionError: ('agent_fork_status', 'WebSocket closed', 8)
```

## 配布版の起動状況

固定 `87f528ac` で隔離した配布版の6項目とRustの対象・周辺15件を通過した。実PTYで開始応答後に元の管理接続を閉じ、別の通常接続に切り替えた。子に確認入力待ちが出た段階で `awaiting_input`。通常のPTYキーを送った後、800ms以上空けて同じ実体のidleが確認されると `ready`。元の入力、子のシェル復帰、起動再送がないことを確認した。固定CLIフィクスチャの検知・画面であり、実Claude Codeで起動した実績はこの確認に含まれない。

Rustでは、照会応答を止めて資格を失効させると準備結果を受け取れず、別の管理接続が残った。実PTYから得たrunの識別を使い、同時4件・記録64件・終了後5分で期限を確認した。

```text
ok agent fork readiness: a new management socket observes blocked and stable idle after real PTY input
test result: ok. 15 passed; 0 failed
smoke: pass (exit 0)
```

外部worktreeの生ログは `/tmp/soda-fork-readiness-acceptance.VGmpl2/exact.log`。このビルドに出ていたテストのみが使うgetterを削除し、テストは同じ状態のフィールドを直接確認する。
