# 検証 · Linuxのネイティブ接続先設定

実GTK 3のアクセシビリティとX11のウィンドウを観測した。表示、D-Bus、マウント、ネットワーク、PID、設定のディレクトリを隔離し、二つの独立したRustサーバーを別ポートで起動した。

- AC1。数値のIPv4とIPv6を保存して開き直した。末尾スラッシュを落とした接続先が表示され、ファイルはスキーマ1、URL一項目、権限0600だった。ホスト名は拒否され、設定窓は認証値を渡さずに開き、管理WebSocketも子プロセスも開始しなかった。
- AC2。URLを省略した通知と会話が、各起動時に保存された別の実サーバーへ接続した。既存通知窓は最初のサーバーへの接続を保った。明示URLで保存先と異なるサーバーを開き、設定が不正な場合にも明示URLを使用できた。不正な明示URLでの起動は接続前に拒否した。
- AC3。先に開いた別窓の古い設定を使った保存を拒否し、再読込みで最新値が表示された。ロックで保存を遅らせ、窓が消えた時点で古いファイルと生存中のプロセスを確認した。ロックを解放すると保存が終わり、再起動で新しい値を表示した。ロックを保持して期限を超えると旧ファイルは変わらず、同じ窓から再試行できた。未対応のスキーマは壊さずに読込みエラーを表示した。試験用セッション値は設定ファイルに無かった。

## 失敗対照

- 実際の置換後に作業ディレクトリの削除を失敗させた。置換済みを保存成功に分類する条件だけを外すと、同じ試験が `Err(Unavailable)` で失敗した。条件を戻すとファイルの新しい内容を照合できた。
- 固定候補 `eede798b` の別作業ツリーで `Cancellation::settled` の待機だけを外し、実際に止めたI/Oワーカーを使う同じ試験を実行した。期限直後に `the settings exited while its I/O worker was still in flight` で失敗した。待機を戻すとワーカーを解放した後でだけ期限切れが確定した。

```text
$ cargo test --locked -p sodashitsu-desktop-assistant --features native-ui --lib preferences::tests::reports_a_real_committed_write_even_if_staging_cleanup_fails -- --exact
test preferences::tests::reports_a_real_committed_write_even_if_staging_cleanup_fails ... FAILED
called `Result::unwrap()` on an `Err` value: Unavailable

$ cargo test --locked --quiet -p sodashitsu-desktop-assistant --features native-ui --lib preferences::tests::timed_out_settings_wait_for_the_owned_worker_to_finish -- --exact
preferences::tests::timed_out_settings_wait_for_the_owned_worker_to_finish --- FAILED
the settings exited while its I/O worker was still in flight
```

ロックを持ったままGTKの設定窓を閉じる試験を追加した。終了処理の変更前の固定候補 `eede798b` の両バイナリを同じ試験に渡すと、アプリから失敗を受け取れず、終了コード・標準出力・標準エラーの照合に失敗した。

```text
$ /usr/bin/python3 scripts/smoke_desktop_connection_settings.py target/release/soda target/release/soda-desktop-assistant
  File ".../scripts/smoke_desktop_connection_settings.py", line 206, in failed_save_after_close
    assert child.returncode == 1 and not stdout and stderr.decode().strip() == WRITE_FAILED, (
AssertionError: (0, b'', b'')
```

## 外部起動確認

固定候補 `eede798b` のクリーンな別作業ツリーでリリース用バイナリを起動し、以下の4コマンドが通った。Rustのデスクトップ11件、会話プロトコル3件、実GTKの設定4シナリオ、会話4シナリオ、通知から専用窓を開く3シナリオを確認した。GTKの起動試験はLinux X11で行った。IPv6は保存と再表示を確認し、実サーバーへの接続はIPv4で照合した。

```text
$ ./scripts/smoke --desktop-connection-settings
$ ./scripts/smoke --desktop-conversation
$ ./scripts/smoke --desktop-notice-open
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```

## 最終レビュー指摘の再検証

修正後の固定候補 `4cbc2b5a` で同じ4コマンドをクリーンな別作業ツリーから再実行した。設定5シナリオが合格した。窓が先に消え、現行ファイルが維持され、保存失敗が標準エラーと終了コード1で返ることを確認した。

```text
ok a save that failed after closing GTK reported the error and kept the old document
smoke: pass (exit 0, 4 本)
```
