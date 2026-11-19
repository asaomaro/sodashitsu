# 検証記録 — Vueのペイン内質問

## T1 型と発信元の上限

Vue側の型検査とVitest4件、Rust側の対象12件が成功。発信元のIDを保ったままラベルだけを短くし、長い名前が付いた本物の8ペインから同時に質問が出ても、通常WebSocketが一覧を返すことを確認した。回答は未知フィールド、違うrun、重複、UTF-8のサイズ、任意単一選択、特殊なキーなどを検証した。

発信元ラベルの短縮だけを製品 `7766110` の隔離環境で外した。実WebSocketが最大8件の一覧をテキストJSONとして返せず、該当試験が失敗した。変更を復元して追跡差分なしを確認した。[生出力](negative-question-label-budget.log) [検証情報](negative-question-label-budget.json)

## T2 接続と画面状態

既存のClientを含むVueの関連3ファイル、Vitest81件と型検査が成功。接続の登録途中の更新、同時通知、一覧失敗中の次の通知、古い選択の本文、切断と再接続、応答の二重送信防止、他画面で終わった質問の除去を検証した。試験でのみ使う二番目のUUIDがfixtureから公開されていると仮定していたため、公開されている固定UUIDに置き換えた。

## T3 ダイアログ

Vueの型検査・アセット生成、および同じ生成物を埋め込んだデバッグsodaと実sodactlを使ったChromium3件が成功。任意単一選択の省略と必須の複数選択、テキストとIME、HTMLを文字で表示、ペインへの入力に混ざらないこと、元のフォーカス、操作中のダイアログの維持、閉じると明示取消、他タブでの解決、再接続したフォームの描画と回答非再送を観測した。

## T4 ブラウザーの統合検証

デバッグの実soda・sodactlとChromiumで5件が成功。T3の3件に、期限と呼出元終了による撤回、登録していないブラウザーからの実CLI起動を加えた。期限・画面なしの結果を実CLIの標準出力で確認した。全Vitest35ファイル520件、Vueの型検査と生成も成功。恒久の `--pane-questions-web` を追加した。

製品 `fc2fe2f` の独立worktree・専用HOMEで、正式 `aidev smoke 20261119-native-pane-questions-web` がRust17件・Vue520件・Chromium5件で成功した。実バイナリ2本、配信アセットが固定製品のJS・CSSと同じこと、追跡差分なし、恒久smoke設定47本の元のバイト列を確認した。[生出力](external-pane-questions-web.log) [検証情報](external-pane-questions-web.json)

## T5 任意テキストの消去

修正前に空欄へ戻した場合の新しい単体試験が、`memo` キーを観測して失敗した。修正後の全Vue521件と、同じ生成物を埋め込んだ実soda・sodactlによるChromium5件が成功し、CLIの標準出力でも消去した欄が省略された。[修正前の出力](negative-cleared-optional-text.log)

修正を含む製品 `09f6129` の隔離worktreeで、正式起動検証がRust17件、Vue521件、Chromium5件で通過した。実soda・sodactl、配信アセットの一致、設定47本の元のバイト列と追跡差分なしを確認した。[生出力](external-pane-questions-web-r2.log) [検証情報](external-pane-questions-web-r2.json)
