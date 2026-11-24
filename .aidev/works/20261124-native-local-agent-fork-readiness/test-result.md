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

getter除去後の再試験では準備完了、端末入力、ログアウトの回収まで通った。回収が画面に反映された直後に次を送るフィクスチャが、前操作の後始末の予約解放より先に着く場合があった。

```text
ok agent fork: logout during shell preparation prevents launch and reclaims the unused child
AssertionError: terminal fixture did not publish child-shell-held
smoke: fail (exit 1)
```

次の開始の応答を先に読み、サーバーが `capacity` と明示した場合だけ短時間試験側で待つ。開始の不明結果は再送しない。

続く試験では共用の簡易クライアントがテキスト以外のフレームで終了した。分岐の待機試験は、開始応答を待つ間にpingを処理できる読取りを使う。

```text
opcode,data=self.frame();assert opcode==1
AssertionError
```

外部worktreeからの再実行で、回収中に状態を20回/秒以上で読むフィクスチャが通常管理接続の上限に達し得ることを確認した。製品のレート制限は維持し、試験の管理要求を250ms間隔にした。

```text
AssertionError: ('agent_fork_start', 'unexpected WebSocket frame', 8, b'\x03\xf0closed')
smoke: fail (exit 1)
```

通信の間隔を変えた固定試験で、起動直後に子の観測が一時的に無効になり、子のrunが生きているのに終了として扱う問題が出た。通常の観測の取得時に暫定的な `stale` が起こる。子の終了・交換は実runの証明で判定し、観測中の一時的不一致は再観測する。

```text
AssertionError: {'child': {...}, 'operation_id': '...', 'reason': 'child_changed', 'status': 'failed'}
smoke: fail (exit 1)
```

## 確定対象

外部作業ツリーの固定 `c817b983` で、配布版の実PTY起動・準備状態を3回確認し、3回とも6項目が通過した。Rustの対象・周辺16件も通過した。現在のrunが生きているときの観測の一時失効を再確認にし、同じ観測結果でも実行終了後は子の変更とする回帰を含む。生ログと配布物のSHA256は `/tmp/soda-fork-readiness-acceptance.VGmpl2/exact-r5.log`。旧配布対照では確認要求がWebSocketのclose code 1008で終了した（`/tmp/soda-fork-readiness-final-negative.log`）。

## 独立レビュー後の再検証

固定 `5c577892` の配布物では準備確認つきの実PTYを2回確認した。CLI経由も含む計16項目と、Rustの対象・周辺19件、CLI78件、管理クライアント10件が通過した。通常の観測処理でPTY出力の更新によるstaleを発生させたあと、同一の前面プロセスの準備確認用IDが変わらず、監視の前後で認証の最終利用時刻も同じだった。生ログと配布物のSHA256は `/tmp/soda-fork-review-acceptance.10bO6L/exact.log`。

同じ固定コードから、実PTYの観測を操作専用の識別に採用する箇所だけを戻した負の対照の生出力。

```text
assertion `left == right` failed: the same foreground process changed readiness identity
  left: bb123d89-e132-4300-be5d-e33a64c571be
 right: d026c46a-2137-4e26-a913-af7b284522dc
```

生ログは `/tmp/soda-fork-review-acceptance.10bO6L/control-readiness.log`。
