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
