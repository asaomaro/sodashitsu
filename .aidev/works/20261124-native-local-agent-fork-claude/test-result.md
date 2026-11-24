# 試験結果 · Claude Code の同じ場所への分岐

## 読取り専用の可否確認

実際の通常管理WebSocketとPTYで、現行の所属、未報告、不正なUUID、余計な要求項目と誤ったrunを確認した。同じ端末、同じ前面プロセスグループで、最初の実プロセスが報告したあと終了し、次のClaudeが報告を送らない状態を作った。可否確認は最初の実行のUUIDを返さず、現在の報告元が違う状態を返した。応答は短いUUIDだけを含み、可否確認はセッションの構成を書き換えなかった。

既存の会話の読取り、履歴からの再開、通常報告、子の自動連携も含めて8件が通過した。生ログは `/tmp/soda-fork-preview-actor.log` と `/tmp/soda-fork-preview-adjacent.log`。

```text
test runtime::panes::hub::topology::tests::reports::fork_ws::fork_preview_reads_only_the_current_local_run_and_report ... ok
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1320 filtered out; finished in 4.49s
```

## 報告したプロセスの実際の作業場所

通常管理WebSocketから可否を取得した。元のシェルが存在するまま、Claudeの実プロセスだけが入ったディレクトリを消すと、可否が `working_directory_unavailable` に変わった。別の場所やシェルの作業場所へ暗黙に落ちない。続けて同じグループに未報告の別プロセスを立ち上げる対照も通過した。生ログは `/tmp/soda-fork-preview-directory.log`。

## 子の作業場所とシェルの準備

実サーバーで管理WebSocketの資格を使い、報告を送ったプロセスが入っているディレクトリへ子PTYを作った。元のrunと異なる子のrunを受け取り、同じ場所でシェルが前面に静止したことを確認した。元のrunは続き、通常の自動連携線は増えず、同じ元を二重に予約すると拒否した。ログは `/tmp/soda-fork-child-exact.log`。
