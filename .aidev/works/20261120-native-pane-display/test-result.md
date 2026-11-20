# 検証結果

## T1 · 端末runの表示作者

`cargo test --offline --locked -p sodashitsu-display`、`cargo check --offline --locked -p sodashitsu-server --tests`、Vueの表示・配信・アプリ表示の4ファイル95件と型検査が成功した。端末runに一つのペインを結び付け、別ペイン・同じペインの別作者名・現在版・終了時の回収をModelで照合した。既定では端末のスクリプト表示を拒否し、明示設定の変更で現在のスクリプト面を閉じる際も静的面と既存拡張の規約を維持した。

Vueの変更前では現在の端末run作者DTOを拒否した。

```text
 FAIL  tests/displays.test.ts > current display wire > identifies a pane run author without accepting extension fields or privileges
Error: invalid current protocol
 ❯ object src/protocol.ts:60:96
      Tests  1 failed | 49 skipped (50)
```
