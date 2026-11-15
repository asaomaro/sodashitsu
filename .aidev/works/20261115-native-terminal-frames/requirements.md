# 要件: native端末フレーム

## 背景 / 課題
利用者は互換性処理をすべて不要と指定した。native親T2のうち独立した端末binary frameを先に整理する。現在のcodecはNode TextDecoderのBOM除去/不正UTF8置換と任意文字列pane IDを再現している。charterなし。

## 目的 / ゴール
Rust版の端末入出力が明確な単一形式で流れ、raw PTY bytesを壊さず、誤ったIDや文字列を黙って別の値へ変えずに拒否できる状態。

## ユーザーストーリー
- US1: 新規利用者として端末の入出力・再接続snapshotを正しいpaneで扱いたい。壊れたIDや文字列が別の対象へ変わることを防げるから。（AC1, AC2）
- US2: 開発者として本番形式を診断CLIで確認したい。旧Nodeとの比較基盤を持たずに不正なframeを切り分けられるから。（AC2, AC3）

## スコープ
### 対象
protocol binary frame codecと全Rust consumer/試験・release smoke。単一current version、UUID、snapshotの厳格UTF8/寸法、raw input/output、有界入出力。開発診断のcompatという名前をdebugへ直接変更、共有line診断の呼出し名も同期。資料のbinary節・親進捗。
### 対象外
JSON/UTF16/ECMAScript・拡張config/approval/controller等（親T2の次leaf）、terminal/xterm quirks・共通旧oracle索引/未使用fixture群の一括撤去（親T3）、実WebSocket/Vue/PTY結線・完全なsodactl（親T4以降）。

## 機能要件
- F1: 単一の明示current versionとUUID pane ID。旧frame形式の検出/受理/alias・任意文字列ID・JS復号再現を含まない。
- F2: raw input/output bytesをそのまま借用し、snapshot textは通常UTF8として正確に扱う。BOMも文字列の一部として保持し、不正UTF8を置換しない。
- F3: nil ID/不正version/type/切れたheader/不正snapshot寸法・文字列/上限超過を明示拒否する。エラーに入力内容を含めない。
- F4: API変更は全consumerと同時更新。開発診断CLIとsmokeをnative正負試験に置換し、旧コマンドaliasを残さない。

## 非機能要件 / 制約
root実装/一次調査、full/autonomous aidev、重要taskcheck/cross/fresh final、task別local commit、pushは最後。稼働環境・元repo・実state不変更。十数fileのleafで処理、全機能/性能完了は親の受入まで未完了。

## 完了条件 (受け入れ基準)
- [x] AC1: native input/output/snapshotのencode/decodeでUUID・byte列・Unicode/BOM・寸法を正確に保持し、有効値を借用する。
- [x] AC2: current version/ID/header/type/寸法/UTF8/容量の境界正負試験が通り、Node TextDecoder再現・旧frame分岐を含まない。
- [x] AC3: CLIのnative frame file/hex診断と不正/IO/引数エラー、line診断名の変更が通り、旧比較テストを実行しない。
- [x] AC4: scoped/static/release、committed外部auth+domain+frame smoke、cross/fresh final/local着地を通し、残るJSON/extension cleanupへ継続する。

## 未確定事項 / 調査
current wire header/version/上限、UUID型/APIとconsumer、診断入力上限と共有line導線、旧fixture共通索引の扱いを調査で確定する。
