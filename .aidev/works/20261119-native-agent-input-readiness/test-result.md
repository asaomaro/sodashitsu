# 検証 — Aの入力待機の報告

- プロトコルのJSON機能付き43件で、新しい報告の閉じた値、期限境界、開始の更新・終了と既存の子一覧を検証した。
- sodactlの対象2件で、Claude Codeの待機と両エンジンの撤回、非対応の通知、本文とパスが通信にないことを検証した。文書の設定例2件をJSONとして解析した。
- 実サーバー・実PTYの対象2件で現行のローカル報告、期限、別会話と認証、通常入力の空と過大の拒否、受理時の失効、会話の更新とrunの切替を確認した。子報告の明示停止後の回収1件も通過した。

## 配布用R1の検証と差し戻し

製品 `40f75cc` でRust97件は通過。実CLIへの公式形式を検証するfixtureが、CLIの認証が受け付けないソケット名を指定したため、透過中継への接続がなくタイムアウトした。[R1の生ログ](external-agent-input-readiness-r1.log) と [集計](external-agent-input-readiness-r1.json) を保存した。

中継を既存の `sodashitsu-pane-` とUUIDの形式に合わせた。既にビルドした同じRustサーバーとsodactlを使い、修正後の実PTYスモークで待機と両エンジンの撤回、通信に本文がないこと、古いrunの拒否を確認した。

```text
Traceback (most recent call last):
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 677, in <module>
    run(Path(temporary), verify_reports, verify_children, verify_binding, verify_memory, verify_usage)
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 362, in run
    activity_hook(ws, a, arun, dirs[0], a_scope, 'claude', {
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 232, in activity_hook
    response = observed.result(timeout=5)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/concurrent/futures/_base.py", line 456, in result
    return self.__get_result()
           ^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/concurrent/futures/_base.py", line 401, in __get_result
    raise self._exception
  File "/usr/lib/python3.12/concurrent/futures/thread.py", line 58, in run
    result = self.fn(*self.args, **self.kwargs)
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/tmp/soda-native-live-external-omw5fkrr/worktree/scripts/smoke_pane_invocation.py", line 206, in exchange
    client, _ = listen.accept()
                ^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/socket.py", line 295, in accept
    fd, addr = self._accept()
               ^^^^^^^^^^^^^^
TimeoutError: timed out
smoke: fail (exit 1)
```

## 配布用R2の再検証

製品 `825463df6341440e590413d5d6260ce6b9c91596` のRust97件、実PTYから実sodactlとサーバーへの報告、通常ブリッジの拒否を確認した。実CLIにClaude CodeとCodexの公式形式を供給した。エンジン自身からのフック発火、実入力、遠隔の指示の送信は後続で確認する。隔離worktreeは変更されずsmoke設定52入口を復元した。

[再検証ログ](external-agent-input-readiness-r2.log) [集計](external-agent-input-readiness-r2.json)
