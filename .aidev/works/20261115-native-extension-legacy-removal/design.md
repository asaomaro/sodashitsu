# 設計: 旧拡張artifact撤去

## 方針 / 根拠
research A1–A5のroot参照照合に基づき、未使用旧source6fileと旧fixture6file・generatorを削除する。元Node schemaを標準JSONへ変換する処理や代替aliasを作らない。コンバーターも本workでは作らない。Sourceの通常動作は不変更、責務間の新しいデータ/所有/IO連携はないためarchitectureは不要。

## 変更
- A1/A2を物理削除する。空のconfig directoryに別実装を置かずregistration/trustへ直接接続したまま。
- A3の旧oracle関数だけ削除し、手製native試験へ。TokenBucketは初期burst/減算/不足時非消費/refill/上限付きrefund、DebtBucketは既受信量と待機時間/refill/時計逆行を検証。Outboxは通常FIFO/peek不変/送信成功後ack/coalesce/drop/限界/sticky停止の既存試験を維持。Environmentはcap除去とcurrent context明示、通常変数保持、project PATHのabsolute要素選択と安全な既定、user PATH/raw OS値保持、URL明示時だけ設定/元map不変を確認。
- persist lockはcommentのみ現行native leaseの説明に変更。leaseの実装や古い正常native lockの回収機能は変えない。
- A4の--contracts case/helpを削除、docsを旧台帳/未使用toolの実行非推奨かつ親T3削除予定と明記する。新しい互換検証入口なし。
- A5のcurrent資料/親進捗を同期。親T2は本leafのfresh final/外部smoke後に完了、T3へ続行。過去work/履歴は保持。

## 構造 / 公開API / エラー
公開API/featureは既に解除済み。新型・API・保存形式・queue/worker・認証/承認・エラーfallbackを追加しない。smoke --contractsは廃止しunknown optionの既存exit2になる。現在のnative13入口は不変更。

## 検証 / AC対応
- AC1: deleted file一覧と全current crates/scripts参照audit、旧contracts case不在、残るtools参照はT3として明記。旧data/oracleを実行しない。
- AC2: native flow/envとregistration/trust/config/approval/controller smoke/通常試験、all-feature all-target compiler/host clippy -D warnings/fmt、T1重要taskcheck/cross/fresh final、committed外部13smoke、task別local commit。通常production behavior変更がないため追加負対照を要求しない。
