# レビューガイド: 拡張の行codec

## 変更概要 / 目的

現行Node拡張のNDJSONをRust hostへ移す最初の部分。process/承認/逆圧/再起動はまだ未実装。

## 重要ポイント

- crates/extension-host/src/lines.rs: LF/CRLF、tail超過時の破棄、strict UTF8/BOM。held_bytesは未消費bytesで割当量ではない。
- fixtures/extension-lines.json: 主担当が既存sourceを直接実行した148ケース/2199step。capture scriptはsource hash変更を拒否する。
- crates/sodactl/src/main.rs: 新しいline-inspectは異常行も結果としてexit0。引数/IOエラーは既存のshared parserへ。
- scripts/smoke --lines: release実binaryにfile/hexと4MiB境界を渡す。既存frame smokeも維持する。

## リスク / 確認したい点

完成行のqueue全体は上位hostで制限する。Windows/macOS実機は未検証。
初回切替は利用者承認の計画停止を全体D9へ反映したが、稼働環境には未適用。
