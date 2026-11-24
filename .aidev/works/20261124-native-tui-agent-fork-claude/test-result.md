# 試験結果 · TUIの会話分岐

固定 `38a44b64` の配布版で、外側実PTYから確認とEscを使うと端末が増えず、モーダル中の文字と貼り付けが元の端末に届かなかった。閉じた直後の再確認が画面に出ない初回試験があった。既存のLinux端末の表示復帰は新しい描画と操作許可を完了してからキーを受けるため、試験で元の端末へ通常入力できることを実際に確認してから次へ進む。事前確認の明示容量エラーは同じ接続・範囲で最大2回再照会し、開始は再送しない。

```text
ok TUI fork: preview and Escape create no terminal and keep overlay input local
AssertionError: outer PTY did not display b'Fork Claude d0dec16a from 1cc55579'
smoke: fail (exit 1)
```

生ログは `/tmp/soda-tui-fork-acceptance.jy2QWz/exact.log`。旧配布版で同じ操作に達した負の対照は最初の「Fork Claude」が未表示（`negative-before-tui.log`）。

固定 `fdaf5f1c` は取消後の親への通常入力、再確認、子生成と通常の内側入力まで成立した。最初の試験では外側子プロセスが設定する48列の初期サイズとフィクスチャの拡大が競合し、見出しの後半が切れた。外側の起動後に拡大し、描画・入力許可の間にケースをまたがないよう子の入力受領を観測すると、2項目が通過した（`child-input-r2.log`）。報告世代を確認する最終版に同一PTYの会話交代例も追加する。
