# 検証記録 — 別マシンの拡張起動依頼の受け渡し

## 開発中の確認

実OpenSSHと両SDKで5件を4件と1件に分け、受付時の64 KiBの指示、別Actorからの拒否、同じrealmへの再接続後の拒否、物理プロジェクトの置換を確認した。開発時の負対照では、物理Actor比較を取り除いた場合に別Actorへの拒否試験が失敗した。[負対照の実出力](negative-claim-actor.log)

最初のタスク試験では、同じインスタンスの抽象Unixアドレスに二重bindしてフィクスチャが停止した。同じlistenerに独立した実socketを接続し、Rust38件とNode12件が通った。[開発時の実出力](coding-test-r1.log)

## 失敗の証跡

新しい専用経路の試験は通過した。既存のSSH経由の通常ワークスペース作成は開発ビルドで2回失敗した。同じフィクスチャに診断を足した2回目は `machine_unavailable` が返った。変更前の79d144fでは同じ診断付きフィクスチャが最後まで通過したので、配布受入を差し戻す。

```text
$ PYTHONPATH=/workspaces/sodashiitsu-rust/scripts PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-native-current-ssh-diagnostic.py target/debug/soda
Traceback (most recent call last):
  File "/tmp/soda-native-current-ssh-diagnostic.py", line 731, in <module>
    check_http_proxy(aurl, first_cookie, second_cookie, scope, connection, burl, cookie, root, pane)
  File "/tmp/soda-native-current-ssh-diagnostic.py", line 202, in check_http_proxy
    assert code == 201 and created['pane_id'], (code, created.get('error'))
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: (503, {'code': 'machine_unavailable'})
```

実SSHの診断では、通常GETの200後に操作元が次のOpenの応答を受け取れず、Bの多重化側が終了済みチャネルへの追加Closeを拒否して物理接続を閉じた。診断ビルドの一時差分は復元した。

```text
A soda-probe: mux final reason=Unavailable reader=Some(Ok(Err(Unavailable))) writer=None
B soda-probe: close rejected Changed
B soda-probe: mux final reason=InvalidInput reader=Some(Ok(Err(InvalidInput))) writer=None
```

## 終了競合の修正

相手のCloseだけで終了が始まったチャネルは、Closedを一度返し、実際のストリーム所有が終わるまで待つ。修正を含まない同一テストは、通常の待機を選ぶassertionで失敗した。負対照のソースと、修正後から終了ガードの差分だけを外したソースのSHA-256が一致した。修正後はブリッジ63件、通常のSSH経路の大きい状態取得とワークスペースの作成、WebSocket、旧ハンドルの拒否と再起動が通過した。[負対照の実出力](negative-peer-close.log)
