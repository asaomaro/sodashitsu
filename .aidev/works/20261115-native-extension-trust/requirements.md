# 要件: native拡張承認model

## 背景 / 課題
利用者は互換性/初回移行処理不要と指定。native登録core/JSON/RPC/disabled stateを検証済みだが、旧承認modelはUTF16の時刻・旧snapshot/hash・同時approved/deniedを持つ。次のStore/controller直接切替を小さくするため、恒久的native承認coreを独立検証する。charterなし、親native-sodashitsu T2継続。

## 目的 / ゴール
新しい登録内容とrootに対する承認・拒否・取消を、単一current decisionと標準値で表し、変更後の内容へ以前の承認が流用されない状態。

## ユーザーストーリー
- US1: 利用者として見て承認した登録内容だけを有効にしたい。実行先・引数・許可・表示等の変更を再確認できるから。（AC1, AC2）
- US2: 利用者として拒否と取消を明確に反映したい。古い承認との優先順位や時刻文字列の扱いで権限が復活しないから。（AC1, AC2）

## 対象範囲
native registrationを使う恒久的trust core、標準SHA256フィンガープリント/instance key、単一decision/数値時刻/有界current保存model、pure変更計画/lookup、手製試験/production smoke/資料。旧config/approval/launch/Store/controllerの直接切替とraw_json撤去は次work。新旧変換・旧hash/日付のreader・alias・bridgeなし。IO/承認画面/実行は本leaf対象外。

## 機能 / 非機能要件
- F1: native登録全体・scope・rootを含む単一fingerprintで現在の承認を判定する。明示拒否は同内容の以前の承認に勝つ。承認成功時は現在内容へ置き換える。
- F2: current schemaのみを読み、時刻はu64 epoch ms。承認と拒否を同時に有効にしない。変更前の登録内容を比較表示できるprevious情報は許可と分離して保持する。
- F3: revoke/revoke-approved-only、missing向け空model、有界なrecords/bytes/depth/nodesを提供し、上限時に他の承認を黙って削除しない。旧形式/未知shape/重複/不正digest/snapshotを固定errorで拒否。
- F4: immutable値とpure変更計画で、失敗時は元状態を保つ。parse成功はファイル信頼/承認操作の権限/起動許可と区別する。Debug/errorへ自由入力を出さない。
- F5: full/autonomous aidev、root実装、重要taskcheck/cross/fresh final/外部committed smoke、task別local commit、途中pushなし、実state/稼働環境不変更。

## 完了条件
- [x] AC1: scope/root/登録全fieldのfingerprintとnative instance keyを検証し、変更後内容が承認済みと判定されず、旧型/hash/date依存がない。
- [x] AC2: native current保存の正負、approve/deny/revoke/revoke-approved-only/previous/数値時刻/重複/予算/immutable/元値保全が試験で通る。
- [x] AC3: production trust core・全consumer compiler/static・外部native smoke・独立review/local着地を通し、旧利用側の未接続を明記して直接切替へ継続する。

## 調査事項
旧lookup/変更計画の通常用途と欠点、新registrationのprivate型/全fieldのcanonical値、Store/controller切替のconsumer、所有・上限・権限との境界をroot確認する。UI変更なし。
