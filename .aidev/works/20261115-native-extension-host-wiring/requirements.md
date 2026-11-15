# 要件: native拡張Store/controller直接接続

## 背景 / 課題
利用者は移行・互換処理を全面不要と指定。native registration/trust/disabled state/JSON/RPCは独立検証済み。現Store/controllerが旧config/approval/日付/Legacy shellへ繋がるため、これを新coreへ直接切替する。charterなし、native親T2継続。

## 目的 / ゴール
新規current設定と承認記録からNode/native拡張が起動し、変更・拒否・無効化・停止・取消・保存不明の際に権限や所有を失わず、旧登録/保存形式を実行経路が読まない状態。

## ユーザーストーリー
- US1: 新規利用者としてcurrent設定でNode/native拡張を使いたい。旧command登録や自動変換を本体に持ちたくないから。（AC1, AC2）
- US2: 利用者として承認後の設定変更・拒否・無効化・停止を確実に反映したい。受理済み保存や子処理が取消で取り残されたり、権限が復活したりするのを避けたいから。（AC2, AC3）

## 対象範囲
Store config/approvalとroot検証、controller全consumer/launch selection、native登録/承認/状態の実IO/実子結合、全試験consumer/production導線、旧公開module/feature/RawJson APIの実行経路解除。root一覧は標準UTF8順、Git metadataの旧JS whitespace/first-wins/malformed-heading再現を通常の有界Git解釈へ整理。

旧config/approval等の未使用実装file・shared oracle/生成toolの物理削除は接続完了後の独立cleanup leaf（残存を明記、親T2は削除完了まで閉じない）。従来のpure modelは別leafに分け済みで、一時変換/型alias/旧feature aliasは作らない。実server/Vue/package/services/他OS/正式性能は親後続。

## 機能 / 非機能要件
- F1: current登録/承認schemaを直接読み、旧shape/BOM/未知版/不正値は拒否。missingだけ通常の空初期化。corrupt/未知shapeの承認記録は変更操作で上書きせず保持する。
- F2: runtime選択はnative program/argvとNode script/args/nodeを明示し、implicit shell/旧Legacy resolverを削除。main_view/views/allow/cwd等の正常登録値を消さず、新core hashで変更を再確認。
- F3: 有限read/private owner/mode/symlink/ancestor/canonical root・承認/disabled再read、single writer/lease/atomic/取消/timeout/commit不明/settlementとaccepted actor/worker/packet所有、scope/epoch/pane/revision/送信前fenceを維持する。
- F4: 管理はscreenだけ、無効化/拒否/取消時の失効と実子終了、旧runの処理不適用を検証。未使用の旧API/featureを実行経路から外し、残る物理cleanupを明記。
- F5: full/autonomous aidev、root実装、重要taskcheck/cross/fresh final/外部committed smoke、task別local commit、途中pushなし、実repo/state/稼働環境不変更。

## 完了条件
- [x] AC1: Store/controllerの設定/承認/launchがnative coreへ直接接続し、旧reader/日時/Legacy resolver/型bridgeへの実行依存がない。
- [x] AC2: isolated stateでnative/Nodeの明示設定から実子起動・hello/panes/要求/応答・再起動・無効化・終了と、承認/設定変更時の再確認が通る。
- [x] AC3: strict IO正負/不正非上書き/有限root/permissions/保存・失効・取消の必要試験と負対照を通し、旧変換・互換oracleを受入に使わない。
- [x] AC4: 全consumer compiler/static、実IO/実子production導線、外部smoke、独立review/local着地を通し、未使用旧artifactの物理削除へ継続する。

## 調査事項
全producer/consumer型、保存lease/actorと失効の順、current root/Git metadata実装、旧oracle試験の通常機能の置換、source差分の不可分範囲をroot確認し、design/architectureで境界を確定する。
