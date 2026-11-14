# 要件: 契約・機能・性能条件の台帳

## 背景 / 目的
全体W0/T1の契約/機能台帳は未作成のまま、独立可能なbinary/extensionの先行sliceを実装した。以後の移植でWeb/Vue/CLI/TUI/保存/権限の領域を漏らさないため、出所と検証状態を持つ追跡可能な台帳を用意する。
利用者指示: 全タスクaidev、task単位local commit、途中push/履歴書換なし、判断不要ならwork完了後も継続。

## スコープ
原典からのWS method/schema inventory、合成入力のparams validation golden、HTTP/CLI/保存/利用者機能の入口台帳、既存binary/extension fixtureへの対応付け、性能シナリオ/採取手順と既存予備baselineの明示。
対象外: 各serviceのRust移植、全メソッドのresponse/error/event/auth意味の完成、実環境変更、formal性能の合格判定。未取得項目はunmapped/nullとして残し、schemaからservice契約を推測しない。

## 完了条件 (受け入れ基準)
- [ ] AC1: 固定HEAD/hashのMETHOD_SCHEMASを原典TSから隔離変換・実行し、全runtime method keyを欠落なく記録する。paramsのnull/配列/空object/合成ID入力を元schemaで検証し、schemaVersion/sourceCommit/sourceFileSha256/oracleRuntime/caseId/request/expected/normalization/limitationsを保持する。
- [ ] AC2: HTTP/CLI/保存形式/機能入口をsource anchorとともに台帳化し、未検証のauth/response/events/OSは未取得と明示する。規定の台帳列id/transport/method_or_path/source/request_fixture/response_fixture/error_fixtures/events/auth_scope/owner/os/stage/statusを持つ。生成の対象範囲と検出できない入口を記録する。
- [ ] AC3: binary/line/process/launch/flowの既存検証証跡を台帳から辿れる。formal性能の固定条件と予備計測3回を区別し、入力corpus/実行manifest/30回latency・起動/p95の再利用可能な採取手順を整える。予備値をformal合格や新旧比較として扱わない。
- [ ] AC4: 再生成の決定性・schema/列/参照整合・fixture入力の機密不使用を検証し、fmt/clippy/tests/build/smokeと独立レビューを通す。W0の準備完了と全体ACの実証未完了を区別して受入台帳を同期する。

## 制約 / 未確定
原本repo/稼働系/state/pane不変更。出力に実際の利用者環境/会話/tokenは使わない。unknownやblockedを成功扱いにしない。
researchでmethod tableのspread/import追跡、CLI入口、保存型、予備baselineの条件を確認する。GUIなし。
