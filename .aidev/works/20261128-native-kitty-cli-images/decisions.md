# 決定記録

## D1: 実Kitty画像CLIの利用をローカル/SSH通常Webと固定run専用窓の一つのworkで受け入れる

- 背景: 全Rust移行の継続指示、細かく分けず利用者の一連操作を単位にする既存方針に従う。既存PNG配信と描画を再利用する表示先を別workへ切らない。
- 決定: full/autonomousで約3task。実Chafaで必要な直接転送/表示を原典と照合し、上流Sol medium、実装/検証と内部点検Terra medium、rootが一次照合・承認/状態記録を担当する。
- 理由: APC・分割入力・画像資源と既存VT、Web/専用窓の受入に状態と公開挙動の変更がありlightではない。全Kitty/他方式/他OSを推測で支持範囲へ入れない。
- 影響: 前workの固定iTerm2 PNGは通常機能として維持、no migration/compat。各task local commit、全移行完了までpushせず、leaf deliver後も続ける。

## D2: 未完画像の期限と同期描画の不確定を分離する

- 背景: design開始時のroot追加読解で、ownerのnext_deadline判定が単なるwaitでなくgraph/入力/画面判定に使われると分かった（research追記）。
- 決定: 既存syncの意味を維持し、画像保留の回収は別の期限/cleanupとして同じowner待機で駆動する。観測clientの切断と、Bの有効なPTY runが所有する転送を混同しない。
- 理由: 通常端末の操作と有効なrunを画像の未完だけで止めず、画像無しでは新しいtimer/pollを作らないため。
- 影響: designとarchitectureでVTE/Term/LiveSession/ownerの期限・EOFの責務を明示する。researchの当初索引を設計時に補足し、既存codeの意味を優先する。

## D3: design単独で画像転送の所有対象を定義する

- 背景: design独立doccheck R1でBが未定義のままPTY所有・現行セルを記していたと1件指摘。
- 決定: 冒頭にA/Bの呼び名と、画像を出力した現在pane/runのPTYが所有する共通規則を定義する。
- 影響: ローカル・SSH・専用窓の所有は変えず、別文書を読まないdesign単独でも対象を特定できるようにする。

- D3再点検補足: design R2では一般的な再購読表の参照元にもBを使っていたと1件指摘。rootは「そのrunを所有する端末の現行画像セル」と「画像を出力したpane/runのPTY」へ該当2箇所を直接訂正した。doccheck R1/R2は各1件で記録を維持し、規定2roundの上限に従いR3を増やさない。残す仕様の疑問はないが、この文言修正の内部整合はarchitectureと最後のreviewでも確認する。
