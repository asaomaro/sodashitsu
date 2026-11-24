# 試験結果 · TUIの会話分岐

固定 `38a44b64` の配布版で、外側実PTYから確認とEscを使うと端末が増えず、モーダル中の文字と貼り付けが元の端末に届かなかった。閉じた直後の再確認が画面に出ない初回試験があった。既存のLinux端末の表示復帰は新しい描画と操作許可を完了してからキーを受けるため、試験で元の端末へ通常入力できることを実際に確認してから次へ進む。事前確認の明示容量エラーは同じ接続・範囲で最大2回再照会し、開始は再送しない。

```text
ok TUI fork: preview and Escape create no terminal and keep overlay input local
AssertionError: outer PTY did not display b'Fork Claude d0dec16a from 1cc55579'
smoke: fail (exit 1)
```

生ログは `/tmp/soda-tui-fork-acceptance.jy2QWz/exact.log`。旧配布版で同じ操作に達した負の対照は最初の「Fork Claude」が未表示（`negative-before-tui.log`）。

固定 `fdaf5f1c` は取消後の親への通常入力、再確認、子生成と通常の内側入力まで成立した。最初の試験では外側子プロセスが設定する48列の初期サイズとフィクスチャの拡大が競合し、見出しの後半が切れた。外側の起動後に拡大し、描画・入力許可の間にケースをまたがないよう子の入力受領を観測すると、2項目が通過した（`child-input-r2.log`）。報告世代を確認する最終版に同一PTYの会話交代例も追加する。

固定配布 `13d6fb70` の対象スモークは5件が通過した。48列の外側端末に利用できない理由と準備完了を表示した。Escの取消ではペインを作らず、通常入力と貼り付けは親PTYへ漏れなかった。同じ実行が別の会話を報告すると旧確認での開始を拒み、新しい確認は子を一つだけ作り、実PTYで子の入力と準備を確認した。開始後に隔離プロセスを停止して両接続を切ると、結果不明を出し、外側端末の状態を復元した。

`2283927a` までのRust試験はTUI94件・共有クライアント11件が通過。起動・取消・結果不明の表示前に正常終了、異常終了した場合の処理を、このうち決定論的な単体試験で確認した。受領後かつ描画前に終了する順序は、追加の実PTY試行で固定できなかった。親子のrunを同時に失うケースも実PTYでは未検証。

生ログは `/tmp/soda-fork-final-revalidation.pMKery/tui-smoke.log` と `/tmp/soda-tui-fork-outcome-final-units.log`。旧候補では分岐の入口がない例、古い確認を拒否しない例、48列の理由が出ない例を確認した（`/tmp/soda-tui-fork-acceptance.jy2QWz/{negative-before-tui,negative-stale-tui}.log`、`/tmp/soda-fork-navigation-r2.c4XjGt/tui-narrow-negative.log`）。
