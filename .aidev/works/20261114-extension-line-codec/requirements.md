# 要件: 拡張 NDJSON の行読み取り互換

## 背景 / 課題

利用者のRust移行/autonomous指示に従い、全体W2aの最初の独立部分を実装する。
Node拡張は維持し、Rust拡張も同じ通信を使うため、行境界/不正入力の扱いを一致させたい。
入力は全体designの拡張ランタイム、現行LineReader、完了済みbinary-frame-compat。

## 目的 / ゴール

現行と同じ分割・行制限・UTF8の判定を返すRustライブラリと、実binaryで確認できる診断入口がある状態。

## ユーザーストーリー

- US1: 移植担当者として、断片化や不正出力で既存拡張の動作を変えずに移植したい。（AC1,AC2）
- US2: 検証担当者として、Nodeを起動せず実binaryへデータを渡して確認したい。（AC3,AC4）

## スコープ

対象: stdin/stdoutのbyte列から行を切り出すcodec、現行oracle、診断CLIとsmoke。
対象外: 拡張process起動/承認/scope/流量/逆圧/再起動、JSONメソッドvalidation、package配布、実環境停止。
ここを通過しても拡張hostの移行完了とはしない。

## 機能要件

- LF/CRLF、分割UTF8、blank、fatal UTF8/BOM、行上限と超過後の復帰を再現する。
- 未完成行と読出待ち行を区別し、push/nextの順序とheldBytesの観測を比較する。
- 既存binary診断入口を保ちながら行診断を追加する。

## 非機能要件 / 制約

- Rust1.100.0固定、ライブラリは副作用なし。Nodeはoracle採取だけに必要。
- 既定上限4MiB。未完成tailは超過時に破棄する。完成済み入力のキュー全体制限は将来hostの責任で、codecだけで有界hostを達成したと主張しない。
- 参照元/稼働stateを変更しない。formal性能目標は全体designに従い、この部分で達成と主張しない。

## 完了条件 (受け入れ基準)

- [ ] AC1: 出所/hash付き現行oracleの分割/読み順/heldBytesと、RustのLine/TooLong/BadUtf8/Noneが一致する。
- [ ] AC2: CRLF、分割UTF8/BOM/invalid、blank、limit境界/超過/破棄からの復帰、断片化、未完了EOFを比較し、既定4MiBも境界確認する。
- [ ] AC3: 実CLIのfile/hex行診断がイベントごとのJSONを返し、既存frame診断の結果/エラーと入力上限を保つ。Node/serverを実行しない。
- [ ] AC4: fmt/clippy/workspace tests/release build、隔離smoke、独立reviewを通過し、未実装のhost領域を文書に残す。

## 調査不足の自己評価

LineReaderの断片化とbytes観測を追加実行するためresearchを挟む。新しいGUI操作はない。
EOF時の上位hostの停止処理は本workで実装しない。
EOFを渡すAPIは追加せず、nextが未完成tailを返さないことを観測する。
