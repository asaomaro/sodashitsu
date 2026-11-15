# 要件: native拡張要求・応答・controller

## 背景 / 課題
利用者の互換性不要方針に従い、親T2の拡張RPCを標準Valueへ切り替える。先行native-json-valuesで有界coreを独立検証済み。現在のrequest/replyとcontrollerにはUTF16/RawJson/ECMA NormalizedJsonが結合している。charterなし。

## 目的 / ゴール
Node/Rustの拡張が標準JSONの要求・応答と通知を利用でき、scope変更・停止・取消でも権限外のデータや受理済処理の所有が失われない状態。

## ユーザーストーリー
- US1: 拡張作者として通常のJSON値を送り返したい。整数/Unicodeを旧JS表現へ正規化する必要がないから。（AC1, AC2）
- US2: 利用者として承認・pane scopeの範囲内だけで拡張を使いたい。通信の型変更で権限や失効の境界を壊したくないから。（AC2, AC3）

## スコープ
### 対象
extension-host request/reply、controllerのhandler/feature/owned event/pane snapshot/pumpの型consumer、全試験/例/fixture peerをnative Value/Stringへ直接更新。旧専用比較テストをnative正負・scope/所有試験へ置換。production RPC smokeと資料/親進捗。
### 対象外
config/approval/state/launch旧登録readerは次leaf。protocolの旧json_values/raw_json moduleと共通旧fixturesは全consumer切替後の整理leafで削除する。現leafで旧moduleを除去済みとしない。実server/Vueとサービス実装全体、正式性能は親の後続。

## 機能要件
- F1: requestのmethod/id/paramsは標準UTF8/JSON値。整数は標準整数型のまま保持し、重複/不正Unicode/非有限/深さ・node・byte超過を有界coreで拒否する。UTF16/孤立surrogate/JS丸めを再現せず、旧型aliasを作らない。
- F2: reply/error/feature/hello/panes/owned eventは標準Valueとserializer。NDJSON出力とqueue上限を守り、通知にid付き結果を出さず、業務エラーと連続不正の区別を保つ。
- F3: bad-line reset/20回sticky stop、handler障害、process packetとworker permitの所有、受理済処理・取消・回収は維持する。payloadや資格情報をDebug/errorへ出さない。
- F4: authority/epoch/pane/revisionのfenceと転送前再確認を維持し、scope変更後のreply/eventとpane一覧を安全に処理する。所有外のclosed通知は公開identityだけとし、余分なデータを転送しない。
- F5: 承認・起動・filesystem境界の既存通常機能を保持し、RPC型consumerは同時更新。Rust/Nodeの隔離peerとnative試験を使い、旧oracle一致を合格条件にしない。

## 非機能要件 / 制約
root実装/一次確認、full/autonomous aidev、重要taskcheck/cross/fresh final、task別local commit、pushは最後。数十file以下のRPC leafに限定し、旧共通moduleの物理削除と設定readerは別workへ分割。元repo/実state/稼働環境不変更。

## 完了条件 (受け入れ基準)
- [ ] AC1: native要求・id/params・応答/errorの正負試験で標準値を保持し、UTF16/ECMA/RawJsonのRPC依存がない。
- [ ] AC2: 不正入力/未知操作/handler失敗/notification/queue上限/連続不正の各分類と停止がnative試験で通る。
- [ ] AC3: controllerの承認/scope/epoch/revision/転送前fenceとpacket/worker所有、取消/停止の必要な試験が通り、全consumerが整合する。
- [ ] AC4: production RPC例/隔離Rust・Node peer、scoped/static/committed外部smoke/cross/fresh final/local着地を通し、次config等へ継続する。

## 未確定事項 / 調査
request envelope/id/header制約、Valueの所有・reply/feature/snapshotサイズ、全consumerとfeature flag、scope転送と旧duplicate-key書換えの置換を調査で確定する。
