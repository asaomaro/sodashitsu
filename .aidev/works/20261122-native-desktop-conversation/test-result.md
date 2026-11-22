# 検証 · Linuxのネイティブ会話ウィンドウ

固定候補 `7c0fdd44` の配布用バイナリをクリーンな別作業ツリーで起動した。表示サーバー、マウント、ネットワーク、PID、D-Busのユーザー設定を隔離した。実Sodashitsuのペイン内から実CLIで会話の出所を報告した。GTKのアクセシビリティと実管理WebSocketで表示と通信を確認した。

- AC1。Claude Code形式の実ファイルに102件を用意し、ネイティブGTKで最新100件を時系列に表示した。両方の役割、日本語、HTMLの形をした文字列がそのまま表示された。端末の描画子プロセスは起動しなかった。
- AC2。二つの応答のカーソルを比較し、追記後にGTKの「更新」で増分だけを読み込んだ。ペイン名を変えた実構造イベントが同じWSに届いても会話の接続とカーソルが継続した。実会話を交代させて古いページの応答を保留し、いったん本文が空になり、遅着しても新しい会話に旧本文が混ざらないことを確認した。
- AC3。実WSの切断で本文が消え、同じrunへ認証済みの接続を更新すると新しい会話を読めた。ログアウトは認証が必要と表示し本文を消した。応答保留中にGTKを閉じると、その窓のWSだけが終了した。同じPTYへ実入力し、ファイルを作成できることを再確認した。終了済みrunを指定すると本文は出ず、別のrunへ切り替わらなかった。

## 失敗対照

通常管理WSの構造変更を別処理する条件だけを外し、同じRust単体試験を再ビルドして実行した。ソースを戻した後に `cmp` で照合した。試験は会話上限を超える有効な構造通知を含む。

```text
$ cargo test --offline --locked -p sodashitsu-desktop-assistant --lib skips_topology_broadcasts_without_raising_the_conversation_page_limit
assertion \`left == right\` failed
  left: Err(Protocol)
 right: Ok(None)
```

## 外部起動確認

```text
$ ./scripts/smoke --desktop-conversation
ok real GTK paged an isolated conversation, showed roles and literal text, and refreshed through a topology broadcast
ok a held page from the previous conversation never reappeared after the current source changed
ok reconnect requalified the exact run, and logout cleared the GTK conversation
ok close released a held read and kept the same PTY alive; an older run opened with no conversation
$ ./scripts/smoke --desktop-notice-open
ok GTK opened waiting and deferred rows on demand with exact IDs and an independent login; either window closed without the other
ok late confirmation started no WebView after resolution, PTY input, a new run, a replaced socket or GTK closure
ok a revoked session started no WebView, and GTK reported a missing or unsuccessfully exited companion
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 3 本)
```

Rustの単体7件、会話プロトコル3件、実GTKの会話4シナリオ、関連する通知起動の3シナリオを確認した。Linux X11とClaude Code形式を実環境で確認した。Codex形式の取得は現行の管理WSと読み取り部品を共用する。

## R1指摘の再検証

固定候補 `5f4b19e1` を外部のクリーンな作業ツリーから起動し、3コマンドとも通過した。新旧のページを別々に保留し、旧応答の解放後も新応答を解放するまで実GTKの本文が空であることを確認した。本文を表示したままで実行を終了すると本文が消え、新しい実行へ報告して実入力もできたが、古い会話窓は空のままだった。

```text
ok a held page from the previous conversation never reappeared after the current source changed
ok close released a held read and kept the same PTY alive; a painted conversation cleared on run replacement
smoke: pass (exit 0, 3 本)
```

前の再実行では、関連する待機通知試験が、実PTYのシェルがファイルを作成して本文を書き終えるまでの間に読み取って失敗した。会話・待機通知の両試験でファイルの存在と完成した本文を同時に観測するように直した。
