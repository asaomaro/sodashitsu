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

## 受け入れ基準ごとの判定

- AC1 pass — 選択したScopeと物理接続でBを操作元から一覧でき、5件を4件と1件に分けた。別セッションと別接続を拒否し、公開一覧の欄と資格情報の分離を確認した。
- AC2 pass — 同時に同じ依頼を引き受けた接続は一件だけ成功し、受理した64 KiBの原文と引受値を当該Actorへ一回だけ返した。Aのサーバー内クライアントには同じ実WebSocketが必要で、公開一覧から引受できない。
- AC3 pass — Bの現行資格、準備時の物理PJ、同じ物理Actor、期限、別の接続と同じrealmの再接続を確認した。通常HTTP、一般の中継、監視Roleでは専用操作を拒否した。
- AC4 pass — 操作別の型とストリームの応答上限、開始前の失敗・Bの確定拒否・送信後の不明を区別した。初回の切断試験で、Bが一覧の本文を受け取った後の確認不能を検証した。引受確定後の応答喪失と再送の計数は下記の再検証で確認した。
- AC5 pass — 実OpenSSH、実Rust・Node SDK、実Aの公開一覧と試験ドライバーでの実Bの引受・照合を結合した。通常のSSH HTTP/WSとstdioブリッジも配布ビルドで確認した。

## 起動確認

製品 `3b6ea6a` の外部worktreeを、専用の出力先とHOMEで配布用として検証した。Rust851件、Node12件、実起動確認3本が通過した。Rustのignoredの2件は既存の個別SDKフィクスチャであり、今回の実OpenSSHの確認で同じRust・Nodeの作者例を別プロセスとして起動した。恒久smoke51件の設定を同じバイト列に復元し、隔離worktreeに追跡差分がないことを確認した。[全出力](external-machine-operator.log) [検証情報](external-machine-operator.json)

```text
smoke: 20261119-native-machine-operator-relay
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-operator
smoke: pass (exit 0)
```

## 未検証の範囲

Aの公開承認、Aの実担当起動、追加指示、作業ツール、画面とCLIは後続で検証する。実SSHのBは同じLinux利用者で隔離した子プロセス。他OSと別OSアカウントはこの工程では扱っていない。

## 引受確定後の応答喪失の再検証

最終レビューの指摘を受けて、Aの実WebSocketに結び付いた内部クライアントがBの現行拡張の依頼を引き受ける試験を追加した。一件目は確定時の指示と引受値をAで受け、Bに照合した。二件目はBの状態が `claimed` となり準備済み本文を保持していないことを確認し、返答前に回線を閉じた。Aは `Unconfirmed` を返した。同じrealmを新しい物理接続で開き直して一覧が取得できた時点でも、Bが実際に受信した二件目への引受は1回だった。

試験追加コミット `288e700` の隔離配布用で、元のA/Bと追加した応答喪失の2件が通過した。本番動作を変更していないので、実OpenSSHと両SDKを含む全体の根拠は前節の配布ビルドを使う。設定51件は同一バイトで復元し、隔離worktreeに追跡差分なし。[再検証の実出力](external-machine-operator-r2.log) [検証情報](external-machine-operator-r2.json)

```text
smoke: 20261119-native-machine-operator-relay
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && cargo test --release --locked --quiet -p sodashitsu-server --lib actual_operator_relay
smoke: pass (exit 0)
```
