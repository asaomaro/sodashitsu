# テスト結果 · 開発Webアプリのプレビュー候補

## 実行結果

- 隔離worktreeの確定済みコミット `4e6197ee` をLinuxで検証した。実OpenSSHにはプライベートの設定・鍵とループバックを使った。
- プロトコル78、サーバー単体999、引数1、ペイン6、ランタイム7、連続端末9。計1100成功・失敗0。単体試験のignoreは14件。このうちプレビュー用のBの起動fixtureは配布版smokeから明示実行し、残りは他機能の外部fixtureである。
- `cargo fmt -- --check` と終了後の隔離worktreeの差分検査が成功した。

## 受け入れ

- AC1: pass。配布CLIを実PTYで使い、登録・一覧・同名拒否・明示置換・停止・削除の値と世代を確認した。名前・入力型・ポート境界と実サーバーの管理ポート拒否をプロトコルと実ソケットで確認した。登録・置換・停止の期間を通じ、監視した4つの実ループバック待ち受けの接続受付は0件。
- AC2: pass。同じ実行のソケット・通常WebSocketで一致する一覧を取得した。別ペイン、旧runと旧世代では結果を拒否した。4つの実runの計32件を埋めて別の実runで登録を拒否し、既存run停止後に空いた枠で登録した。再起動で元のペインIDを保持し、旧runと候補を拒否、新runの空一覧と新規登録を確認した。
- AC3: pass。A/Bで同名・別ポートを登録し、選択したBだけを操作した。確定前と確定後・公開前の2つの実OpenSSH切断で、元WSには対応する結果が届かず、再接続時の一覧には前者の変更がなく後者の変更が1件あった。最新Bスコープから既存IDを置換すると世代が進み、BのCLIで同じ内容、Aでは元の候補を読めた。質問・表示・端末の既存経路を再確認した。

## 対照試験

実BのWebSocketでバッファから失効済み応答が漏れる修正前の出力。

```text
assertion `left != right` failed: queued preview reached its revoked B socket
  left: Number(1)
 right: 1
```

Bの物理IOのポーリングまで認証ロックを保持した版では、正常なBの多重化WebSocketの試験を外部制限8秒で止めた。

```text
running 1 test
pre-fix test exit 124
```

両方の修正を含む版は、失効した元WSに応答を送らず、同じ接続先と機器realmの新WSから確定した一覧を読めた。

## 起動確認

```text
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native pane display smoke passed: real CLI/PTys, two owners, renderer metadata, body admission, stale run and lost receipt
smoke: pass (exit 0, 7 本)
```

## 確認範囲

2台の隔離Linuxサーバー間の候補管理を受け入れる。画面からの表示許可、ヘルパーと実アプリのHTTP・WebSocket転送、ブラウザー表示は後続工程。

## 最終レビューR1の対照試験

Bのmuxが応答を取り出した後、物理DATAを書く前に別の通常ログインの操作でrunを止めた。物理書込みの権限照合を外すと元WSへ届き、元に戻すと元WSには届かず、同じ機器realmの別WSで旧runへの照会が拒否された。

```text
assertion `left != right` failed: retired run reply reached the physical B stream
  left: Number(7)
 right: 7
```

## 物理送信修正後の配布版

確定コミット `33194b08` を同じ隔離worktreeで再検証した。プロトコル78、サーバー単体1001、引数1、ペイン6、ランタイム7、連続端末9。計1102成功、失敗0、サーバー単体のignore14件。実OpenSSHの候補操作、再起動、質問・表示・端末・ブリッジを再実行した。隔離worktreeは終了時に差分がなかった。

```text
ok preview OpenSSH: separate A/B candidates, no app connection, both physical cut phases
ok preview restart: previous run and candidate refused, fresh registration accepted
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native pane display smoke passed: real CLI/PTys, two owners, renderer metadata, body admission, stale run and lost receipt
smoke: pass (exit 0, 7 本)
```
